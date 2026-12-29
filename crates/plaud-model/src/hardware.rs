use serde_json::{json, Value};

use crate::Device;

const DISPLAY_AWAKE_MS: u64 = 5_000;
const HIGHLIGHT_VISIBLE_MS: u64 = 1_000;

pub(crate) struct Hardware {
    last_wake_ms: u64,
    last_highlight_ms: Option<u64>,
    haptic_count: u64,
    highlights: u64,
}

impl Hardware {
    pub(crate) fn new(now: u64) -> Self {
        Self {
            last_wake_ms: now,
            last_highlight_ms: None,
            haptic_count: 0,
            highlights: 0,
        }
    }

    pub(crate) fn wake(&mut self, now: u64) {
        self.last_wake_ms = now;
    }

    pub(crate) fn recording_started(&mut self, now: u64) {
        self.highlights = 0;
        self.recording_changed(now, 1);
    }

    pub(crate) fn recording_changed(&mut self, now: u64, haptics: u64) {
        self.last_highlight_ms = None;
        self.haptic_count = self.haptic_count.saturating_add(haptics);
        self.wake(now);
    }

    pub(crate) fn add_highlight(&mut self, now: u64) {
        self.last_highlight_ms = Some(now);
        self.highlights = self.highlights.saturating_add(1);
        self.haptic_count = self.haptic_count.saturating_add(1);
        self.wake(now);
    }

    pub(crate) fn status(&self, device: &Device, now: u64) -> Value {
        let awake = now.saturating_sub(self.last_wake_ms) < DISPLAY_AWAKE_MS;
        let elapsed_ms = device
            .active
            .as_ref()
            .map_or(0, |active| active.duration_ms(now));
        let (mode, indicator) = match (&device.active, awake) {
            (Some(active), false) if active.running_since.is_some() => ("off", "whiteBlink"),
            (_, false) => ("off", "off"),
            (Some(active), true) if active.running_since.is_none() => ("paused", "orangePause"),
            (Some(_), true) => {
                let highlighted = self
                    .last_highlight_ms
                    .is_some_and(|at| now.saturating_sub(at) < HIGHLIGHT_VISIBLE_MS);
                (
                    "recording",
                    if highlighted {
                        "purpleMarker"
                    } else {
                        "waveform"
                    },
                )
            }
            (None, true) if device.usb_disk => ("usbDisk", "usbDisk"),
            (None, true) if device.account.is_none() => ("setup", "off"),
            (None, true) if device.charging => ("charging", "greenBolt"),
            (None, true) => ("idle", "off"),
        };
        json!({
            "display": { "awake": awake, "mode": mode, "elapsedMs": elapsed_ms },
            "indicator": indicator,
            "hapticCount": self.haptic_count,
            "highlights": self.highlights,
        })
    }
}
