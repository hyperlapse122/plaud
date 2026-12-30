#![forbid(unsafe_code)]

mod device;
mod recordings;

use aws_lc_rs::{
    encoding::{AsDer, Pkcs8V1Der, PublicKeyX509Der},
    rsa::{KeyPair, KeySize},
    signature::KeyPair as _,
};
pub use device::DeviceStatus;
use device::Recorder;
use plaud_account::Account;
use plaud_library::RecordingLibrary;
use plaud_protocol::{self as wire, Credentials, Session, SessionOptions};
pub use recordings::{LiveAudio, Progress, Recording};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::Duration,
};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum PlaudError {
    #[error("Sign in to your Plaud account first.")]
    SignedOut,
    #[error("Connect the recorder and try again.")]
    Disconnected,
    #[error("Approve registration before connecting this recorder.")]
    RegistrationRequired,
    #[error("The device did not accept this account.")]
    AccountRejected,
    #[error("The transfer stopped. Download again to resume.")]
    Cancelled,
    #[error("{reason}")]
    InvalidInput { reason: String },
    #[error("{reason}")]
    Device { reason: String },
    #[error("{reason}")]
    Account { reason: String },
    #[error("{reason}")]
    Library { reason: String },
    #[error("Deleted recordings {deleted:?}. Could not confirm deletion of {failed}. {reason}")]
    PartialDeletion {
        deleted: Vec<u32>,
        failed: u32,
        reason: String,
    },
}

type Result<T> = std::result::Result<T, PlaudError>;

fn invalid(reason: &str) -> PlaudError {
    PlaudError::InvalidInput {
        reason: reason.into(),
    }
}

impl From<wire::Error> for PlaudError {
    fn from(error: wire::Error) -> Self {
        match error {
            wire::Error::AccountRejected => Self::AccountRejected,
            wire::Error::Disconnected(_) | wire::Error::Write(_) => Self::Disconnected,
            _ => Self::Device {
                reason: error.to_string(),
            },
        }
    }
}

impl From<plaud_account::Error> for PlaudError {
    fn from(error: plaud_account::Error) -> Self {
        Self::Account {
            reason: error.to_string(),
        }
    }
}

impl From<plaud_library::LibraryError> for PlaudError {
    fn from(error: plaud_library::LibraryError) -> Self {
        Self::Library {
            reason: error.to_string(),
        }
    }
}

#[derive(uniffi::Record)]
pub struct Advertisement {
    pub serial: String,
    pub project_code: u32,
    pub version_code: u32,
    pub bound: Option<bool>,
}

#[uniffi::export]
pub fn note_pro(manufacturer_data: Vec<u8>) -> Option<Advertisement> {
    wire::read_note_pro_advertisement(&manufacturer_data)
        .filter(|a| a.protocol_version == wire::PROTOCOL_VERSION)
        .map(|a| Advertisement {
            serial: a.serial,
            project_code: a.project_code.into(),
            version_code: a.version_code,
            bound: a.bound,
        })
}

/// Supply a subscribed connection. Receive returns None on timeout and empty bytes on link loss.
#[uniffi::export(callback_interface)]
pub trait Gatt: Send + Sync {
    fn write(&self, data: Vec<u8>) -> bool;
    fn receive(&self, timeout_ms: u32) -> Option<Vec<u8>>;
    /// Milliseconds on the steady clock that `receive` waits with, from any starting point.
    fn elapsed_ms(&self) -> u64;
    fn disconnect(&self);
}

struct Link(Option<Box<dyn Gatt>>);

impl Drop for Link {
    fn drop(&mut self) {
        if let Some(gatt) = self.0.take() {
            gatt.disconnect();
        }
    }
}

impl wire::Transport for Link {
    fn write(&mut self, _: &str, data: &[u8]) -> std::result::Result<(), String> {
        if self
            .0
            .as_ref()
            .is_some_and(|link| link.write(data.to_vec()))
        {
            Ok(())
        } else {
            Err("Bluetooth write failed.".into())
        }
    }

    fn read(&mut self, timeout_ms: u32) -> std::result::Result<Option<(String, Vec<u8>)>, String> {
        let link = self.0.as_ref().ok_or("Disconnected")?;
        match link.receive(timeout_ms) {
            None => Ok(None),
            Some(data) if data.is_empty() => Err("Disconnected".into()),
            Some(data) => Ok(Some((wire::GATT_NOTIFY_UUID.to_owned(), data))),
        }
    }

    fn elapsed(&self) -> Duration {
        Duration::from_millis(self.0.as_ref().map_or(0, |link| link.elapsed_ms()))
    }

    fn disconnect(&mut self) {
        if let Some(gatt) = self.0.take() {
            gatt.disconnect();
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Binding {
    serial: String,
    signature: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct Owner {
    account: Account,
    device: Option<Binding>,
}

enum Identity {
    Owner(Owner),
    Test(Credentials),
}

struct Connected {
    connection: Arc<()>,
    session: Session,
    recorder: Recorder,
}

#[derive(Default)]
struct Client {
    identity: Option<Identity>,
    device: Option<Connected>,
}

impl Client {
    fn owner(&self) -> Result<&Owner> {
        match self.identity.as_ref() {
            Some(Identity::Owner(o)) => Ok(o),
            _ => Err(PlaudError::SignedOut),
        }
    }

    fn library(&self, directory: &std::path::Path) -> Result<RecordingLibrary> {
        let folder = match &self.identity {
            Some(Identity::Owner(o)) => plaud_library::sha256(o.account.account_id.as_bytes()),
            Some(Identity::Test(_)) => "simulation".to_owned(),
            None => return Err(PlaudError::SignedOut),
        };
        Ok(RecordingLibrary::open(directory.join(folder))?)
    }

    fn private_key(&self) -> Result<&[u8]> {
        match &self.identity {
            Some(Identity::Owner(o)) => Ok(&o.account.private_key_der),
            Some(Identity::Test(c)) => Ok(&c.private_key_der),
            None => Err(PlaudError::SignedOut),
        }
    }

    fn connected(&mut self) -> Result<&mut Connected> {
        self.device
            .as_mut()
            .filter(|d| !d.session.is_closed())
            .ok_or(PlaudError::Disconnected)
    }
}

fn open(link: Link, credentials: &Credentials) -> Result<(Connected, DeviceStatus)> {
    let timezone_minutes = (chrono::Local::now().offset().local_minus_utc() / 60) as i16;
    let session = Session::open_with_options(
        Box::new(link),
        credentials,
        SessionOptions { timezone_minutes },
    )?;
    if session.handshake().protocol_version != wire::PROTOCOL_VERSION {
        return Err(invalid("This recorder does not use Note Pro protocol v20."));
    }
    let mut device = Connected {
        connection: Arc::new(()),
        session,
        recorder: Recorder::Idle,
    };
    let status = device.refresh()?;
    Ok((device, status))
}

fn test_credentials() -> Result<Credentials> {
    let failure = |_| invalid("Could not create the temporary test identity.");
    let key = KeyPair::generate(KeySize::Rsa2048).map_err(failure)?;
    let private: Pkcs8V1Der = key.as_der().map_err(failure)?;
    let public: PublicKeyX509Der = key.public_key().as_der().map_err(failure)?;
    Ok(Credentials {
        account_id: "simulated-account".into(),
        signature: b"simulation".to_vec(),
        private_key_der: private.as_ref().to_vec(),
        public_key_der: public.as_ref().to_vec(),
    })
}

/// Call blocking operations on a worker thread. Poll progress and cancel from another thread.
#[derive(uniffi::Object)]
pub struct PlaudClient {
    directory: PathBuf,
    client: Mutex<Client>,
    generation: AtomicU64,
    transfer: Mutex<Option<Progress>>,
}

impl PlaudClient {
    fn lock(&self) -> MutexGuard<'_, Client> {
        self.client.lock().unwrap_or_else(|mut poisoned| {
            **poisoned.get_mut() = Client::default();
            self.client.clear_poison();
            poisoned.into_inner()
        })
    }
}

#[uniffi::export]
impl PlaudClient {
    #[uniffi::constructor]
    pub fn new(directory: String) -> Arc<Self> {
        Arc::new(Self {
            directory: directory.into(),
            client: Mutex::default(),
            generation: AtomicU64::new(0),
            transfer: Mutex::default(),
        })
    }

    pub fn sign_in(&self, email: String, password: String, response_key: String) -> Result<()> {
        let mut c = self.lock();
        let account = Account::sign_in(&email, &password, &response_key)?;
        let device = match c.identity.take() {
            Some(Identity::Owner(old)) if old.account.account_id == account.account_id => {
                old.device
            }
            _ => None,
        };
        c.device = None;
        c.identity = Some(Identity::Owner(Owner { account, device }));
        Ok(())
    }

    pub fn saved_serial(&self) -> Option<String> {
        self.lock()
            .owner()
            .ok()?
            .device
            .as_ref()
            .map(|d| d.serial.clone())
    }

    /// Store only in platform secure storage. No test credentials are exported.
    pub fn export_secrets(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self.lock().owner().ok()?).ok()
    }

    pub fn restore_secrets(&self, data: Vec<u8>) -> Result<()> {
        let owner: Owner = serde_json::from_slice(&data)
            .map_err(|_| invalid("The saved account is invalid. Sign in again."))?;
        if owner.account.validate_saved().is_err()
            || owner.device.as_ref().is_some_and(|d| {
                d.serial.len() != 16
                    || !d.serial.bytes().all(|b| b.is_ascii_hexdigit())
                    || d.signature.is_empty()
            })
        {
            return Err(invalid("The saved account is incomplete. Sign in again."));
        }
        *self.lock() = Client {
            identity: Some(Identity::Owner(owner)),
            device: None,
        };
        Ok(())
    }

    pub fn sign_out(&self) -> Result<()> {
        self.cancel();
        *self.lock() = Client::default();
        Ok(())
    }

    pub fn forget_device(&self) -> Result<()> {
        self.cancel();
        let mut c = self.lock();
        c.device = None;
        if let Some(Identity::Owner(o)) = &mut c.identity {
            o.device = None;
        }
        Ok(())
    }

    pub fn connect(
        &self,
        link: Box<dyn Gatt>,
        manufacturer_data: Vec<u8>,
        allow_registration: bool,
    ) -> Result<DeviceStatus> {
        let link = Link(Some(link));
        let ad = note_pro(manufacturer_data)
            .ok_or_else(|| invalid("Select a Note Pro running protocol v20."))?;
        let mut c = self.lock();
        c.device = None;
        let Some(Identity::Owner(owner)) = &mut c.identity else {
            return Err(PlaudError::SignedOut);
        };
        let account = &owner.account;
        let saved = owner.device.as_ref().filter(|d| d.serial == ad.serial);
        if ad.bound == Some(false) && !allow_registration {
            return Err(PlaudError::RegistrationRequired);
        }
        let signature = match saved {
            Some(d) => d.signature.clone(),
            None => account.sign_serial(&ad.serial)?,
        };
        if ad.bound == Some(false) {
            account.register_note_pro_if_needed(&ad.serial, ad.version_code)?;
        }
        let credentials = Credentials {
            account_id: account.account_id.clone(),
            signature: signature.clone(),
            public_key_der: account.public_key_der.clone(),
            private_key_der: account.private_key_der.clone(),
        };
        let (device, status) = open(link, &credentials)?;
        owner.device = Some(Binding {
            serial: ad.serial,
            signature,
        });
        c.device = Some(device);
        Ok(status)
    }

    pub fn connect_test(&self, link: Box<dyn Gatt>) -> Result<DeviceStatus> {
        let link = Link(Some(link));
        let mut c = self.lock();
        c.device = None;
        if !matches!(c.identity, Some(Identity::Test(_))) {
            c.identity = Some(Identity::Test(test_credentials()?));
        }
        let Some(Identity::Test(keys)) = &c.identity else {
            unreachable!()
        };
        let (device, status) = open(link, keys)?;
        c.device = Some(device);
        Ok(status)
    }

    pub fn disconnect(&self) {
        self.cancel();
        self.lock().device = None;
    }

    pub fn firmware_update(&self) -> Result<Option<String>> {
        let mut c = self.lock();
        let current = *c.connected()?.session.handshake();
        let owner = c.owner()?;
        let saved = owner.device.as_ref().ok_or(PlaudError::Disconnected)?;
        let available = owner
            .account
            .firmware_version(&saved.serial[..3], &current.version());
        newer_firmware(current.version_code, available)
    }

    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub fn progress(&self) -> Option<Progress> {
        *self.transfer.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn newer_firmware(
    current: u32,
    available: std::result::Result<(String, u32), plaud_account::Error>,
) -> Result<Option<String>> {
    use plaud_account::Error;
    let (version, code) = match available {
        Err(Error::Http { status: 401 } | Error::Refused { status: 401 }) => {
            return Err(PlaudError::SignedOut)
        }
        other => other?,
    };
    Ok((code > current).then_some(version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_check_reports_only_newer_versions_and_expired_sessions() {
        use plaud_account::Error;
        for code in [67328, 67585] {
            assert_eq!(
                newer_firmware(67585, Ok((format!("V{code}"), code))).unwrap(),
                None
            );
        }
        assert_eq!(
            newer_firmware(67585, Ok(("V67586".into(), 67586)))
                .unwrap()
                .as_deref(),
            Some("V67586")
        );
        for expired in [Error::Http { status: 401 }, Error::Refused { status: 401 }] {
            assert!(matches!(
                newer_firmware(67585, Err(expired)),
                Err(PlaudError::SignedOut)
            ));
        }
        for error in [Error::Transport, Error::Http { status: 500 }] {
            assert!(matches!(
                newer_firmware(67585, Err(error)),
                Err(PlaudError::Account { .. })
            ));
        }
    }
}
