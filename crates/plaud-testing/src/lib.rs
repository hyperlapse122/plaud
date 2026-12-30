#![forbid(unsafe_code)]

mod bridge;
mod local;
mod remote;

use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

use reqwest::{header::HeaderValue, Url};
use serde_json::{json, Value};

pub use bridge::{Bridge, ScanObserver};

use local::LocalLink;
use remote::RemoteLink;

uniffi::setup_scaffolding!();

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_MTU: usize = 517;
const ATT_HEADER_BYTES: usize = 3;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum TestingError {
    #[error("{reason}")]
    Link { reason: String },
}

impl From<String> for TestingError {
    fn from(message: String) -> Self {
        Self::Link { reason: message }
    }
}

fn parse(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

fn json_result(result: Result<Value, String>) -> String {
    result
        .unwrap_or_else(|error| json!({ "error": error }))
        .to_string()
}

fn endpoint(url: &str) -> Result<Url, String> {
    let url = Url::parse(url).map_err(|_| "invalid emulator URL")?;
    if !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("invalid emulator URL".into());
    }
    Ok(url)
}

fn authorization(token: &str) -> Result<HeaderValue, String> {
    let invalid = || "invalid emulator token".to_owned();
    if token.is_empty() || token.trim() != token {
        return Err(invalid());
    }
    let mut header = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| invalid())?;
    header.to_str().map_err(|_| invalid())?;
    header.set_sensitive(true);
    Ok(header)
}

enum Link {
    Local(Box<LocalLink>),
    Remote(RemoteLink),
}

#[derive(uniffi::Object)]
pub struct TestLink(Link);

#[uniffi::export]
impl TestLink {
    #[uniffi::constructor]
    pub fn local(options: String) -> Result<Self, TestingError> {
        Ok(Self(Link::Local(Box::new(LocalLink::open(parse(
            &options,
        )?)?))))
    }

    #[uniffi::constructor]
    pub fn remote(url: String, token: String) -> Result<Self, TestingError> {
        Ok(Self(Link::Remote(RemoteLink::open(&url, &token)?)))
    }

    pub fn write(&self, data: Vec<u8>) -> bool {
        if data.len() > MAX_MTU - ATT_HEADER_BYTES {
            return false;
        }
        match &self.0 {
            Link::Local(link) => link.write(&data),
            Link::Remote(link) => link.write(data),
        }
    }

    pub fn receive(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        let timeout = Duration::from_millis(u64::from(timeout_ms));
        match &self.0 {
            Link::Local(link) => link.receive(timeout),
            Link::Remote(link) => link.receive(timeout),
        }
    }

    /// Milliseconds on the clock that `receive` waits with. The application of a recorder
    /// that runs in an emulator supplies its own time, which passes slower on a busy host.
    pub fn elapsed_ms(&self) -> u64 {
        static START: LazyLock<Instant> = LazyLock::new(Instant::now);
        let time = match &self.0 {
            Link::Local(_) => None,
            Link::Remote(link) => link.time(),
        };
        time.unwrap_or_else(|| START.elapsed()).as_millis() as u64
    }

    pub fn disconnect(&self) {
        match &self.0 {
            Link::Local(link) => link.disconnect(),
            Link::Remote(link) => link.disconnect(),
        }
    }

    pub fn command(&self, method: String, params: String) -> String {
        json_result(match &self.0 {
            Link::Local(link) => parse(&params).and_then(|params| link.command(&method, params)),
            Link::Remote(_) => Err("use Bridge to control a remote emulator".into()),
        })
    }
}

/// An Ogg Opus file with 20 ms packets. A recorder stores the packets without decoding them.
pub fn opus_file(packets: &[[u8; 80]]) -> Vec<u8> {
    let mut file = Vec::new();
    let headers = [&b"OpusHead\x01\x01"[..], b"OpusTags"];
    for packet in headers
        .into_iter()
        .chain(packets.iter().map(|packet| &packet[..]))
    {
        file.extend_from_slice(b"OggS\0");
        file.resize(file.len() + 21, 0);
        file.extend_from_slice(&[1, packet.len() as u8]);
        file.extend_from_slice(packet);
    }
    file
}
