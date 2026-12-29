use serde_json::{json, Map, Value};

use crate::{config::MAX_SECONDS, Device, Model};

#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Fault {
    StorageFull = 1,
    UsbDisk = 2,
    Microphone = 3,
    BatteryEmpty = 7,
    Updating = 8,
}

impl Fault {
    const ALL: [Self; 5] = [
        Self::StorageFull,
        Self::UsbDisk,
        Self::Microphone,
        Self::BatteryEmpty,
        Self::Updating,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::StorageFull => "storage_full",
            Self::UsbDisk => "usb_disk",
            Self::Microphone => "microphone",
            Self::BatteryEmpty => "battery_empty",
            Self::Updating => "updating",
        }
    }

    fn parse(value: Option<&Value>) -> Result<Option<Self>, String> {
        if value == Some(&Value::Null) {
            return Ok(None);
        }
        let fault = value.and_then(Value::as_str);
        Self::ALL
            .into_iter()
            .find(|known| Some(known.name()) == fault)
            .map(Some)
            .ok_or_else(|| {
                let names = Self::ALL.map(Self::name).join(", ");
                format!("fault must be null or one of {names}")
            })
    }
}

impl Model {
    /// Runs a control method and records it on success.
    pub fn execute(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let fields: &[_] = match method {
            "press_record" | "press_highlight" | "wake_display" | "pause" | "resume"
            | "drop_link" | "restart" | "reset" => &[],
            "set_battery" => &["level"],
            "set_charging" | "set_usb_disk" => &["on"],
            "set_fault" => &["fault"],
            "add_recording" => &["seconds", "startedAt"],
            "advance_time" => &["milliseconds"],
            _ => return Err("unknown method".into()),
        };
        let params = params.as_object().ok_or("params must be an object")?;
        if let Some(name) = params.keys().find(|name| !fields.contains(&name.as_str())) {
            return Err(format!("unknown parameter {name}"));
        }

        self.update_deadline();
        let mut result = Value::Null;
        match method {
            "press_record" => {
                self.device.hardware.wake(self.clock.now());
                if self.device.active.is_some() {
                    self.stop_recording(1)?;
                } else {
                    self.start_recording();
                }
            }
            "press_highlight" => {
                if !self
                    .device
                    .active
                    .as_ref()
                    .is_some_and(|active| active.running_since.is_some())
                {
                    return Err("no recording is running".into());
                }
                self.device.hardware.add_highlight(self.clock.now());
            }
            "wake_display" => self.device.hardware.wake(self.clock.now()),
            "pause" => {
                let active = self
                    .device
                    .active
                    .as_ref()
                    .filter(|active| active.running_since.is_some())
                    .ok_or("no recording is running")?;
                self.pause_recording(active.session_id);
            }
            "resume" => {
                let active = self
                    .device
                    .active
                    .as_ref()
                    .filter(|active| active.running_since.is_none())
                    .ok_or("no recording is paused")?;
                self.resume_recording(active.session_id);
            }
            "set_battery" => {
                let level = integer(params, "level", 0, 100)? as u8;
                if level != self.device.level {
                    self.device.level = level;
                    self.battery_changed();
                }
            }
            "set_charging" => {
                let charging = flag(params, "on")?;
                if charging != self.device.charging {
                    self.device.charging = charging;
                    self.device.hardware.wake(self.clock.now());
                    self.battery_changed();
                }
            }
            "set_usb_disk" => {
                let usb_disk = flag(params, "on")?;
                if usb_disk != self.device.usb_disk {
                    self.device.usb_disk = usb_disk;
                    self.device.hardware.wake(self.clock.now());
                }
            }
            "set_fault" => self.device.fault = Fault::parse(params.get("fault"))?,
            "drop_link" => self.drop_link(),
            "add_recording" => {
                let seconds = integer(params, "seconds", 1, u64::from(MAX_SECONDS))?;
                let started_at = if params.contains_key("startedAt") {
                    integer(params, "startedAt", 1, u64::from(u32::MAX))?
                } else {
                    (self.clock.now() / 1_000).saturating_sub(seconds)
                };
                let id = self.add_recording(seconds, started_at);
                result = json!({"sessionId": id});
            }
            "restart" => self.restart(),
            "reset" => {
                self.drop_link();
                self.device = Device::new(&self.options, self.clock.now());
            }
            "advance_time" => {
                let amount = integer(params, "milliseconds", 0, (1 << 53) - 1)?;
                self.clock.advance(amount);
                self.update_deadline();
            }
            _ => unreachable!("known control methods have an implementation"),
        };
        self.report(json!({"kind": "control", "method": method}));
        Ok(result)
    }
}

fn integer(params: &Map<String, Value>, name: &str, min: u64, max: u64) -> Result<u64, String> {
    params
        .get(name)
        .and_then(Value::as_f64)
        .filter(|value| value.fract() == 0.0 && *value >= min as f64 && *value <= max as f64)
        .map(|value| value as u64)
        .ok_or_else(|| format!("{name} must be an integer from {min} to {max}"))
}

fn flag(params: &Map<String, Value>, name: &str) -> Result<bool, String> {
    params
        .get(name)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{name} must be true or false"))
}
