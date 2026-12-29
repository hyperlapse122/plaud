use std::collections::HashMap;

use base64::{
    alphabet,
    engine::{
        general_purpose::{GeneralPurpose, GeneralPurposeConfig},
        DecodePaddingMode,
    },
    Engine,
};
use fernet::Fernet;
use rsa::{
    pkcs1::{DecodeRsaPrivateKey, DecodeRsaPublicKey},
    pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey},
    PrivateKey, PublicKey,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::Error;

const STANDARD: GeneralPurpose = base64_engine(&alphabet::STANDARD);
const URL_SAFE: GeneralPurpose = base64_engine(&alphabet::URL_SAFE);

const fn base64_engine(alphabet: &alphabet::Alphabet) -> GeneralPurpose {
    GeneralPurpose::new(
        alphabet,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    )
}

pub(crate) fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let clean: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    STANDARD
        .decode(&clean)
        .or_else(|_| URL_SAFE.decode(&clean))
        .ok()
}

pub(crate) fn response_cipher(key: &str) -> Result<Fernet, Error> {
    let key = Zeroizing::new(
        URL_SAFE
            .decode(key)
            .map_err(|_| Error::InvalidResponseKey)?,
    );
    let encoded = Zeroizing::new(URL_SAFE.encode(&*key));
    Fernet::new(&encoded).ok_or(Error::InvalidResponseKey)
}

pub(crate) fn open_reply(text: &str, cipher: Option<&Fernet>) -> Result<Reply, Error> {
    let text = text.trim();
    if let Some(cipher) = cipher.filter(|_| !text.starts_with('{')) {
        let token: String = if text.starts_with('"') {
            serde_json::from_str(text).map_err(|_| Error::EncryptedReply)?
        } else {
            text.to_owned()
        };
        let token = URL_SAFE.decode(token).map_err(|_| Error::EncryptedReply)?;
        let json = Zeroizing::new(
            cipher
                .decrypt(&URL_SAFE.encode(token))
                .map_err(|_| Error::EncryptedReply)?,
        );
        return serde_json::from_slice(&json).map_err(|_| Error::InvalidReply("JSON response"));
    }
    serde_json::from_str(text).map_err(|_| Error::InvalidReply("JSON response"))
}

#[derive(Deserialize)]
pub(crate) struct Reply {
    pub status: i32,
    #[serde(flatten)]
    fields: serde_json::Map<String, Value>,
}

impl Reply {
    pub fn check_status(self) -> Result<Self, Error> {
        if self.status == 0 {
            Ok(self)
        } else {
            Err(Error::Refused {
                status: self.status,
            })
        }
    }

    pub fn data<T: DeserializeOwned>(mut self, kind: &'static str) -> Result<T, Error> {
        let data = self
            .fields
            .remove("data")
            .ok_or(Error::InvalidReply(kind))?;
        serde_json::from_value(data).map_err(|_| Error::InvalidReply(kind))
    }

    pub fn regional_api(self) -> Result<String, Error> {
        #[derive(Deserialize)]
        struct Region {
            domains: Domains,
        }

        #[derive(Deserialize)]
        struct Domains {
            api: String,
        }

        Ok(self.data::<Region>("regional API address")?.domains.api)
    }

    pub fn sign_in(self) -> Result<SignIn, Error> {
        let reply = self.check_status()?;
        let credentials: SignIn = serde_json::from_value(Value::Object(reply.fields))
            .map_err(|_| Error::InvalidReply("sign-in response"))?;
        if credentials.uid.is_empty()
            || credentials.access_token.is_empty()
            || !credentials
                .access_token
                .bytes()
                .all(|byte| byte.is_ascii_graphic())
        {
            return Err(Error::InvalidReply("sign-in response"));
        }
        Ok(credentials)
    }

    pub fn version(mut self) -> Result<Version, Error> {
        let version = self
            .fields
            .remove("data_version")
            .filter(|value| !value.is_null());
        if let Some(version) = version {
            serde_json::from_value(version).map_err(|_| Error::InvalidReply("firmware version"))
        } else {
            self.data("firmware version")
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct SignIn {
    pub uid: String,
    pub access_token: String,
}

#[derive(Deserialize)]
pub(crate) struct Signatures {
    pub signature: HashMap<String, String>,
}

#[derive(Deserialize)]
pub(crate) struct KeyPair {
    public_key: Option<String>,
    public_key_base64: Option<String>,
    private_key: Option<String>,
    private_key_base64: Option<String>,
}

impl KeyPair {
    pub fn into_der(self) -> Result<(Vec<u8>, Vec<u8>), Error> {
        let public = key_pem(self.public_key, self.public_key_base64)?;
        let private = key_pem(self.private_key, self.private_key_base64)?;
        let public = PublicKey::from_public_key_pem(public.trim())
            .or_else(|_| PublicKey::from_pkcs1_pem(public.trim()))
            .map_err(|_| Error::InvalidKeyPair)?;
        let private = PrivateKey::from_pkcs8_pem(private.trim())
            .or_else(|_| PrivateKey::from_pkcs1_pem(private.trim()))
            .map_err(|_| Error::InvalidKeyPair)?;
        if public != PublicKey::from(&private) {
            return Err(Error::InvalidKeyPair);
        }

        Ok((
            public
                .to_public_key_der()
                .map_err(|_| Error::InvalidKeyPair)?
                .as_bytes()
                .to_vec(),
            private
                .to_pkcs8_der()
                .map_err(|_| Error::InvalidKeyPair)?
                .as_bytes()
                .to_vec(),
        ))
    }
}

fn key_pem(pem: Option<String>, encoded: Option<String>) -> Result<Zeroizing<String>, Error> {
    if let Some(pem) = pem {
        return Ok(Zeroizing::new(pem));
    }
    let encoded = Zeroizing::new(encoded.ok_or(Error::InvalidKeyPair)?);
    let bytes = decode_base64(&encoded).ok_or(Error::InvalidKeyPair)?;
    String::from_utf8(bytes)
        .map(Zeroizing::new)
        .map_err(|_| Error::InvalidKeyPair)
}

#[derive(Deserialize)]
pub(crate) struct Registration {
    #[serde(default)]
    pub is_bind: bool,
}

#[derive(Deserialize)]
pub(crate) struct Version {
    pub version_code: String,
    pub version_number: VersionNumber,
}

#[derive(Deserialize)]
#[serde(try_from = "VersionValue")]
pub(crate) struct VersionNumber(u32);

#[derive(Deserialize)]
#[serde(untagged)]
enum VersionValue {
    Number(u32),
    Text(String),
}

impl TryFrom<VersionValue> for VersionNumber {
    type Error = std::num::ParseIntError;

    fn try_from(value: VersionValue) -> Result<Self, Self::Error> {
        match value {
            VersionValue::Number(number) => Ok(Self(number)),
            VersionValue::Text(text) => text.parse().map(Self),
        }
    }
}

impl From<VersionNumber> for u32 {
    fn from(value: VersionNumber) -> Self {
        value.0
    }
}
