//! Synchronous Plaud account operations for devices you own or manage.

mod reply;

use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::{header, HeaderValue, Method, Request};
use url::Url;
use zeroize::{Zeroize, Zeroizing};

use reply::{decode_base64, open_reply, response_cipher, KeyPair, Reply, Version};

const DEFAULT_API: &str = "https://api.plaud.ai";
const SIGN_IN_PATH: &str = "/user-app/no-auth/auth/access-token";
const DEVICE_PATH: &str = "/device-app/device";
const REGIONAL_STATUS: i32 = -302;
const RESPONSE_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("The response key must be a base64url-encoded 32-byte key")]
    InvalidResponseKey,
    #[error("The API address is outside the permitted Plaud HTTPS origins")]
    InvalidApiOrigin,
    #[error("Plaud requested a second regional redirect")]
    RepeatedRegionalRedirect,
    #[error("Could not send the request or read the Plaud response")]
    Transport,
    #[error("Plaud returned HTTP status {status}")]
    Http { status: u16 },
    #[error("Plaud refused the request with status {status}")]
    Refused { status: i32 },
    #[error("Plaud returned an invalid {0}")]
    InvalidReply(&'static str),
    #[error("Could not authenticate and decrypt the Plaud response")]
    EncryptedReply,
    #[error("Plaud returned an invalid RSA key pair")]
    InvalidKeyPair,
    #[error("The device model must be a nonempty path segment")]
    InvalidModel,
}

/// An account and its cloud session. Store its serialized form in secure storage.
#[derive(Serialize, Deserialize)]
pub struct Account {
    pub account_id: String,
    /// RSA public key in SubjectPublicKeyInfo DER.
    pub public_key_der: Vec<u8>,
    /// RSA private key in PKCS#8 DER.
    pub private_key_der: Vec<u8>,
    session: Session,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Account").finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize)]
struct Session {
    api_origin: String,
    access_token: String,
    response_key: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.response_key.zeroize();
    }
}

impl Drop for Account {
    fn drop(&mut self) {
        self.private_key_der.zeroize();
    }
}

impl Account {
    /// Validate a stored session locally before exposing its recording library.
    pub fn validate_saved(&self) -> Result<(), Error> {
        use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};

        api_origin(&self.session.api_origin)?;
        response_cipher(&self.session.response_key)?;
        if self.account_id.trim().is_empty()
            || self.session.access_token.is_empty()
            || !self
                .session
                .access_token
                .bytes()
                .all(|byte| byte.is_ascii_graphic())
        {
            return Err(Error::InvalidReply("stored session"));
        }
        let private = rsa::PrivateKey::from_pkcs8_der(&self.private_key_der)
            .map_err(|_| Error::InvalidKeyPair)?;
        let public = rsa::PublicKey::from_public_key_der(&self.public_key_der)
            .map_err(|_| Error::InvalidKeyPair)?;
        if public != rsa::PublicKey::from(&private) {
            return Err(Error::InvalidKeyPair);
        }
        Ok(())
    }

    /// Signs in and retrieves the RSA key pair. The password is used only here.
    pub fn sign_in(email: &str, password: &str, response_key: &str) -> Result<Self, Error> {
        Self::sign_in_with(email, password, response_key, &send_http)
    }

    /// Requests the server's serial signature. Save these bytes for offline reconnection.
    pub fn sign_serial(&self, serial: &str) -> Result<Vec<u8>, Error> {
        self.session.client(&send_http)?.sign_serial(serial)
    }

    pub fn is_registered(&self, serial: &str, model: &str) -> Result<bool, Error> {
        self.session
            .client(&send_http)?
            .is_registered(serial, model)
    }

    pub fn register_device(
        &self,
        serial: &str,
        name: &str,
        model: &str,
        version_code: u32,
    ) -> Result<(), Error> {
        self.session
            .client(&send_http)?
            .register_device(serial, name, model, version_code)
    }

    /// Call only after the owner approves registration of an unbound Note Pro.
    pub fn register_note_pro_if_needed(
        &self,
        serial: &str,
        version_code: u32,
    ) -> Result<(), Error> {
        self.session
            .client(&send_http)?
            .register_note_pro_if_needed(serial, version_code)
    }

    /// Returns the version label and numeric version code. No firmware is downloaded.
    pub fn firmware_version(&self, model: &str, current: &str) -> Result<(String, u32), Error> {
        self.session
            .client(&send_http)?
            .firmware_version(model, current)
    }

    fn sign_in_with(
        email: &str,
        password: &str,
        response_key: &str,
        send: &SendRequest<'_>,
    ) -> Result<Self, Error> {
        let cipher = response_cipher(response_key)?;
        let form = Zeroizing::new(
            url::form_urlencoded::Serializer::new(String::new())
                .append_pair("username", email)
                .append_pair("password", password)
                .append_pair("client_id", "android")
                .finish(),
        );
        let mut client = Client {
            origin: api_origin(DEFAULT_API)?,
            token: None,
            response_key,
            send,
        };
        let mut reply = client.sign_in(&form)?;
        if reply.status == REGIONAL_STATUS {
            client.origin = api_origin(&reply.regional_api()?)?;
            reply = client.sign_in(&form)?;
            if reply.status == REGIONAL_STATUS {
                return Err(Error::RepeatedRegionalRedirect);
            }
        }
        let reply::SignIn { uid, access_token } = reply.sign_in()?;
        client.token = Some(&access_token);
        let keys: KeyPair = client
            .post("/device-app/e2ee/gen_key", None, Some(&cipher))?
            .data("RSA key pair")?;
        let (public_key_der, private_key_der) = keys.into_der()?;
        Ok(Self {
            account_id: uid,
            public_key_der,
            private_key_der,
            session: Session {
                api_origin: client.origin.into(),
                access_token,
                response_key: response_key.to_owned(),
            },
        })
    }
}

impl Session {
    fn client<'a>(&'a self, send: &'a SendRequest<'a>) -> Result<Client<'a>, Error> {
        Ok(Client {
            origin: api_origin(&self.api_origin)?,
            token: Some(&self.access_token),
            response_key: &self.response_key,
            send,
        })
    }
}

type SendRequest<'a> = dyn Fn(Request<&[u8]>) -> Result<(u16, String), Error> + 'a;

struct Client<'a> {
    origin: Url,
    token: Option<&'a str>,
    response_key: &'a str,
    send: &'a SendRequest<'a>,
}

impl Client<'_> {
    fn sign_in(&self, form: &str) -> Result<Reply, Error> {
        let (url, request) = self.request(Method::POST, SIGN_IN_PATH);
        self.exchange(
            url,
            request.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded"),
            form.as_bytes(),
            None,
        )
    }

    fn sign_serial(&self, serial: &str) -> Result<Vec<u8>, Error> {
        let cipher = response_cipher(self.response_key)?;
        let data: reply::Signatures = self
            .post(
                &format!("{DEVICE_PATH}/sn-sign"),
                Some(serde_json::json!({ "sns": [serial] })),
                Some(&cipher),
            )?
            .data("serial signature")?;
        data.signature
            .get(serial)
            .and_then(|signature| decode_base64(signature))
            .filter(|signature| !signature.is_empty())
            .ok_or(Error::InvalidReply("serial signature"))
    }

    fn is_registered(&self, serial: &str, model: &str) -> Result<bool, Error> {
        let data: reply::Registration = self
            .post(
                &format!("{DEVICE_PATH}/check-sn-info"),
                Some(serde_json::json!({ "sn": serial, "model": model })),
                None,
            )?
            .data("device registration")?;
        Ok(data.is_bind)
    }

    fn register_note_pro_if_needed(&self, serial: &str, version_code: u32) -> Result<(), Error> {
        let model = serial.get(..3).ok_or(Error::InvalidModel)?;
        if !self.is_registered(serial, model)? {
            self.register_device(serial, "Plaud Note Pro", model, version_code)?;
        }
        Ok(())
    }

    fn register_device(
        &self,
        serial: &str,
        name: &str,
        model: &str,
        version_code: u32,
    ) -> Result<(), Error> {
        self.post(
            &format!("{DEVICE_PATH}/bind"),
            Some(serde_json::json!({
                "sn": serial, "name": name, "model": model, "version_number": version_code.to_string()
            })),
            None,
        )?;
        Ok(())
    }

    fn firmware_version(&self, model: &str, current: &str) -> Result<(String, u32), Error> {
        if matches!(model, "" | "." | "..") {
            return Err(Error::InvalidModel);
        }
        let (mut url, request) = self.request(Method::GET, &format!("{DEVICE_PATH}/version"));
        url.path_segments_mut()
            .map_err(|_| Error::InvalidApiOrigin)?
            .push(model);
        url.query_pairs_mut().append_pair("version_code", current);
        let version: Version = self
            .exchange(url, request.header("app-versionNumber", "4.8.0"), &[], None)?
            .check_status()?
            .version()?;
        Ok((version.version_code, version.version_number.into()))
    }

    fn post(
        &self,
        path: &str,
        json: Option<serde_json::Value>,
        cipher: Option<&fernet::Fernet>,
    ) -> Result<Reply, Error> {
        let (url, mut request) = self.request(Method::POST, path);
        if cipher.is_some() {
            request = request.header("X-Encrypt-Response", "1");
        }
        let body = match json {
            Some(json) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                json.to_string()
            }
            None => String::new(),
        };
        self.exchange(url, request, body.as_bytes(), cipher)?
            .check_status()
    }

    fn request(&self, method: Method, path: &str) -> (Url, ureq::http::request::Builder) {
        let mut url = self.origin.clone();
        url.set_path(path);
        let request = Request::builder()
            .method(method)
            .header(header::ACCEPT, "application/json")
            .header(header::USER_AGENT, "plaud-sdk");
        (url, request)
    }

    fn exchange(
        &self,
        url: Url,
        mut request: ureq::http::request::Builder,
        body: &[u8],
        cipher: Option<&fernet::Fernet>,
    ) -> Result<Reply, Error> {
        if let Some(token) = self.token {
            let mut auth = HeaderValue::from_str(&format!("Bearer {token}"))
                .map_err(|_| Error::InvalidReply("access token"))?;
            auth.set_sensitive(true);
            request = request.header(header::AUTHORIZATION, auth);
        }
        let request = request
            .uri(url.as_str())
            .body(body)
            .map_err(|_| Error::Transport)?;
        let (status, text) = (self.send)(request)?;
        if !(200..300).contains(&status) {
            return Err(Error::Http { status });
        }
        open_reply(&Zeroizing::new(text), cipher)
    }
}

fn api_origin(text: &str) -> Result<Url, Error> {
    let url = Url::parse(text).map_err(|_| Error::InvalidApiOrigin)?;
    if url.scheme() != "https"
        || !url
            .host_str()
            .is_some_and(|host| host.ends_with(".plaud.ai"))
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::InvalidApiOrigin);
    }
    Ok(url)
}

fn send_http(request: Request<&[u8]>) -> Result<(u16, String), Error> {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into()
    });
    let mut response = agent.run(request).map_err(|_| Error::Transport)?;
    let status = response.status().as_u16();
    let body = if response.status().is_success() {
        response
            .body_mut()
            .with_config()
            .limit(RESPONSE_LIMIT)
            .read_to_string()
            .map_err(|_| Error::Transport)?
    } else {
        String::new()
    };
    Ok((status, body))
}

#[cfg(test)]
mod tests;
