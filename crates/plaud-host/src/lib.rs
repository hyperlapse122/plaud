#![forbid(unsafe_code)]

use plaud_emulator::Server;
use serde_json::Value;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum HostError {
    #[error("{reason}")]
    Emulator { reason: String },
}

impl From<String> for HostError {
    fn from(message: String) -> Self {
        Self::Emulator { reason: message }
    }
}

fn parse(text: &str) -> Result<Value, HostError> {
    serde_json::from_str(text).map_err(|error| error.to_string().into())
}

#[derive(uniffi::Object)]
pub struct Emulator {
    server: Server,
}

#[uniffi::export]
impl Emulator {
    #[uniffi::constructor]
    pub fn new(options: String) -> Result<Self, HostError> {
        Ok(Self {
            server: Server::start(parse(&options)?)?,
        })
    }

    pub fn url(&self) -> String {
        self.server.url()
    }

    pub fn token(&self) -> String {
        self.server.token()
    }

    pub fn status(&self) -> String {
        self.server.status().to_string()
    }

    pub fn events(&self, since: u64) -> String {
        Value::Array(self.server.events(since)).to_string()
    }

    pub fn command(&self, method: String, params: String) -> Result<String, HostError> {
        Ok(self.server.execute(&method, parse(&params)?)?.to_string())
    }

    pub fn shutdown(&self) {
        self.server.close();
    }
}
