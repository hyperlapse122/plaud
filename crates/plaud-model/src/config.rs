use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

pub(crate) const MAX_SECONDS: u32 = 24 * 60 * 60;

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Options {
    pub(crate) account_id: String,
    pub(crate) bound: bool,
    pub(crate) serial: String,
    pub(crate) project_code: u16,
    pub(crate) known_public_key_pem: Option<String>,
    pub(crate) recording_seconds: Vec<f64>,
    pub(crate) firmware_version: u32,
    pub(crate) device_name: String,
    pub(crate) battery_level: u8,
    pub(crate) charging: bool,
    pub(crate) deadlines: Option<Deadlines>,
    #[serde(alias = "nowMs")]
    pub(crate) now: Option<u64>,
    pub(crate) repeat_list_packets: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            account_id: "simulated-account".into(),
            bound: true,
            serial: "8810000000000001".into(),
            project_code: 881,
            known_public_key_pem: None,
            recording_seconds: vec![12.0, 95.0, 34.0],
            firmware_version: 67_585,
            device_name: "Plaud Note Pro".into(),
            battery_level: 82,
            charging: false,
            deadlines: None,
            now: None,
            repeat_list_packets: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Deadlines {
    pub(crate) handshake_ms: Option<u64>,
    pub(crate) answer_ms: Option<u64>,
}

pub(crate) struct Clock {
    epoch_ms: u64,
    origin: Option<Instant>,
    offset_ms: u64,
}

impl Clock {
    pub(crate) fn new(now: Option<u64>) -> Self {
        let epoch_ms = now.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64
        });
        Self {
            epoch_ms,
            origin: now.is_none().then(Instant::now),
            offset_ms: 0,
        }
    }

    pub(crate) fn now(&self) -> u64 {
        let real_elapsed = self
            .origin
            .map_or(0, |origin| origin.elapsed().as_millis() as u64);
        self.epoch_ms
            .saturating_add(real_elapsed)
            .saturating_add(self.offset_ms)
    }

    pub(crate) fn advance(&mut self, milliseconds: u64) {
        self.offset_ms = self.offset_ms.saturating_add(milliseconds);
    }
}
