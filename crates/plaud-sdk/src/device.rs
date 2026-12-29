use super::{invalid, wire, Connected, PlaudClient, PlaudError, Result};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wire::commands::{self as cmd, setting};

#[derive(Clone, Debug, uniffi::Record)]
pub struct DeviceStatus {
    pub name: String,
    pub firmware: u32,
    pub battery: Option<u32>,
    pub charging: bool,
    pub free_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub battery_mode: Option<u32>,
    pub beacon: Option<bool>,
    pub find_my: Option<u32>,
    pub phase: String,
    pub session_id: u32,
    pub recorded_ms: u64,
}

pub(crate) enum Recorder {
    Idle,
    Running {
        id: u32,
        prior: Duration,
        since: Instant,
    },
    Paused {
        id: u32,
        elapsed: Duration,
    },
}

impl Recorder {
    pub(crate) fn id(&self) -> u32 {
        match self {
            Self::Idle => 0,
            Self::Running { id, .. } | Self::Paused { id, .. } => *id,
        }
    }
    fn elapsed(&self) -> Duration {
        match self {
            Self::Idle => Duration::ZERO,
            Self::Running { prior, since, .. } => *prior + since.elapsed(),
            Self::Paused { elapsed, .. } => *elapsed,
        }
    }
    fn follow(&mut self, id: u32) {
        if id == 0 {
            *self = Self::Idle;
        } else if self.id() != id {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            *self = Self::Running {
                id,
                prior: now.saturating_sub(Duration::from_secs(id.into())),
                since: Instant::now(),
            };
        }
    }
    pub(crate) fn require_idle(&self) -> Result<()> {
        if self.id() == 0 {
            Ok(())
        } else {
            Err(wire::Error::RecordingActive.into())
        }
    }
    fn transition(&mut self, command: u16, reply: wire::RecordingStatus) -> Result<()> {
        if reply.status != 0 {
            let reason = match reply.status {
                1 => "The recorder is full.",
                2 => "Disconnect the USB drive before recording.",
                3 => "The microphone is unavailable.",
                4 => "A recording is already active.",
                7 => "Charge the recorder.",
                8 => "Wait for the firmware update to finish.",
                _ => "The recorder rejected the command.",
            };
            return Err(PlaudError::Device {
                reason: reason.into(),
            });
        }
        let id = reply.session_id;
        *self = match command {
            20 => Self::Running {
                id,
                prior: Duration::ZERO,
                since: Instant::now(),
            },
            21 => Self::Paused {
                id,
                elapsed: self.elapsed(),
            },
            22 => Self::Running {
                id,
                prior: self.elapsed(),
                since: Instant::now(),
            },
            _ => return Err(invalid("Unknown recorder command.")),
        };
        Ok(())
    }
}

fn optional<T>(
    session: &wire::Session,
    result: std::result::Result<T, wire::Error>,
) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if session.is_closed() => Err(error.into()),
        Err(_) => Ok(None),
    }
}

impl Connected {
    fn read_setting(&mut self, id: u16) -> Result<Option<u32>> {
        let result = self.session.read_setting(id);
        Ok(optional(&self.session, result)?
            .filter(|s| s.setting == id && s.value != u32::MAX)
            .map(|s| s.value))
    }
    fn change_setting(&mut self, id: u16, value: u32) -> Result<DeviceStatus> {
        let applied = self.session.write_setting(id, value)?;
        if applied.setting != id || applied.value != value {
            return Err(invalid("The recorder did not apply this setting."));
        }
        self.refresh()
    }
    pub(crate) fn refresh(&mut self) -> Result<DeviceStatus> {
        let state = self.session.get_state()?;
        self.recorder.follow(state.session_id);
        let battery = self.session.get_battery();
        let battery = optional(&self.session, battery)?;
        let storage = self.session.get_storage();
        let storage = optional(&self.session, storage)?;
        let name = self.session.get_device_name();
        let name = optional(&self.session, name)?
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "Plaud Note Pro".into());
        let firmware = self.session.handshake().version_code;
        let battery_mode = if firmware >= 65792 {
            self.read_setting(setting::BATTERY_MODE)?
                .filter(|&v| v < 2 || v == 2 && firmware >= 66304)
        } else {
            None
        };
        let find_my = if state.find_my_token == 1 {
            self.read_setting(setting::FIND_MY)?.filter(|&v| v <= 3)
        } else {
            None
        };
        let beacon = self.read_setting(setting::BEACON)?.map(|v| v != 0);
        let phase = match self.recorder {
            Recorder::Idle => "idle",
            Recorder::Running { .. } => "recording",
            Recorder::Paused { .. } => "paused",
        };
        Ok(DeviceStatus {
            name,
            firmware,
            battery: battery.map(|v| v.level.into()),
            charging: battery.is_some_and(|v| v.charging),
            free_bytes: storage.map(|v| v.free_bytes),
            total_bytes: storage.map(|v| v.total_bytes),
            battery_mode,
            beacon,
            find_my,
            phase: phase.into(),
            session_id: self.recorder.id(),
            recorded_ms: self.recorder.elapsed().as_millis() as u64,
        })
    }
}

#[uniffi::export]
impl PlaudClient {
    pub fn refresh(&self) -> Result<DeviceStatus> {
        self.lock().connected()?.refresh()
    }
    pub fn poll(&self, timeout_ms: u32) -> Result<Option<DeviceStatus>> {
        let mut c = self.lock();
        let device = c.connected()?;
        let Some(frame) = device.session.poll_event(timeout_ms.min(1000))? else {
            return Ok(None);
        };
        match cmd::command_of(&frame) {
            Some(20) => device
                .recorder
                .transition(20, cmd::START_RECORDING.parse_reply(&frame)?)?,
            Some(21) => device
                .recorder
                .transition(21, cmd::PAUSE_RECORDING.parse_reply(&frame)?)?,
            Some(22) => device
                .recorder
                .transition(22, cmd::RESUME_RECORDING.parse_reply(&frame)?)?,
            Some(23) => device.recorder = Recorder::Idle,
            Some(3 | 9 | 19) => {}
            _ => return Ok(None),
        }
        Ok(Some(device.refresh()?))
    }

    pub fn start_recording(&self) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        d.recorder.require_idle()?;
        d.recorder.transition(20, d.session.start_recording()?)?;
        d.refresh()
    }
    pub fn pause_recording(&self) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        let Recorder::Running { id, .. } = d.recorder else {
            return Err(invalid("Start recording before pausing."));
        };
        d.recorder.transition(21, d.session.pause_recording(id)?)?;
        d.refresh()
    }
    pub fn resume_recording(&self) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        let Recorder::Paused { id, .. } = d.recorder else {
            return Err(invalid("Only a paused recording can resume."));
        };
        d.recorder.transition(22, d.session.resume_recording(id)?)?;
        d.refresh()
    }
    pub fn stop_recording(&self) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        if d.recorder.id() == 0 {
            return Err(invalid("There is no active recording."));
        }
        let saved = d.session.stop_recording()?;
        if saved.session_id != d.recorder.id() {
            return Err(invalid(
                "The recorder stopped a different session. Refresh the list.",
            ));
        }
        d.recorder = Recorder::Idle;
        d.refresh()
    }
    pub fn set_device_name(&self, name: String) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        d.recorder.require_idle()?;
        let name = name.trim();
        if name.is_empty() || name.contains('\0') || name.len() > cmd::MAX_DEVICE_NAME_BYTES {
            return Err(invalid("Enter a device name of 1 to 31 UTF-8 bytes."));
        }
        if d.session.set_device_name(name)? != name {
            return Err(invalid("The recorder did not save this name."));
        }
        d.refresh()
    }
    pub fn set_battery_mode(&self, mode: u32) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        d.recorder.require_idle()?;
        let version = d.session.handshake().version_code;
        if mode > 2 || version < 65792 || mode == 2 && version < 66304 {
            return Err(invalid(
                "This battery mode is unavailable on the installed firmware.",
            ));
        }
        d.change_setting(setting::BATTERY_MODE, mode)
    }
    pub fn set_beacon(&self, enabled: bool) -> Result<DeviceStatus> {
        self.lock()
            .connected()?
            .change_setting(setting::BEACON, enabled.into())
    }
    pub fn start_find_my(&self) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        d.recorder.require_idle()?;
        d.change_setting(setting::FIND_MY, 1)
    }
    pub fn reset_find_my(&self) -> Result<()> {
        let mut c = self.lock();
        let d = c.connected()?;
        d.recorder.require_idle()?;
        d.session.reset_find_my()?;
        c.device = None;
        Ok(())
    }
    pub fn set_usb_disk(&self, enabled: bool) -> Result<DeviceStatus> {
        let mut c = self.lock();
        let d = c.connected()?;
        if d.session.set_usb_disk(enabled)? != enabled {
            return Err(invalid("The recorder did not apply the USB setting."));
        }
        d.refresh()
    }
}
