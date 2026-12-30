use std::sync::Arc;

use serde_json::json;

use crate::{
    control::Fault,
    gatt::{read_u16, read_u32},
    recording::{FinishedRecording, LiveFile, Recording, Transfer, TransferSource},
    Link, Model,
};

const SETTING_WRITE: u8 = 2;
const FIND_MY: u16 = 27;
const ENTRIES_PER_LIST_PACKET: usize = 7;
const START_RECORDING: u16 = 20;
const PAUSE_RECORDING: u16 = 21;
const RESUME_RECORDING: u16 = 22;
const STOP_RECORDING: u16 = 23;

impl Model {
    pub(crate) fn device_command(&mut self, command: u16, payload: &[u8]) -> Result<(), String> {
        match command {
            3 => {
                let active = &self.device.active;
                let state: u32 = if active.is_some() { 4099 } else { 1 };
                let mut reply = state.to_le_bytes().to_vec();
                reply.extend([1, 0, 0, 1]);
                reply.extend(
                    active
                        .as_ref()
                        .map_or(0, |active| active.session_id)
                        .to_le_bytes(),
                );
                reply.push(3);
                self.push(command, &reply);
            }
            4 => self.push(command, &payload[..payload.len().min(6)]),
            6 => {
                let mut reply = 62_000_000_000u64.to_le_bytes().to_vec();
                reply.extend(62_541_529_088u64.to_le_bytes());
                reply.extend(374_788_000u64.to_le_bytes());
                self.push(command, &reply);
            }
            8 => {
                let key = payload.get(1..).and_then(read_u16).unwrap_or_default();
                let setting = self.device.settings.get_mut(&key);
                let value = if let Some(value) = setting {
                    if payload.first() == Some(&SETTING_WRITE) {
                        *value = payload.get(3..).and_then(read_u32).unwrap_or_default();
                    }
                    *value
                } else {
                    u32::MAX
                };
                let mut reply = key.to_le_bytes().to_vec();
                reply.extend(value.to_le_bytes());
                self.push(command, &reply);
            }
            9 => self.push_battery(),
            START_RECORDING => self.start_recording(),
            PAUSE_RECORDING => self.pause_recording(read_u32(payload).unwrap_or_default()),
            RESUME_RECORDING => self.resume_recording(read_u32(payload).unwrap_or_default()),
            STOP_RECORDING => self.stop_recording(2)?,
            26 => self.send_list(payload)?,
            28 => self.start_transfer(payload)?,
            29 => {
                self.stop_file(true);
                self.push(30, &[]);
            }
            30 => {
                let id = read_u32(payload).unwrap_or_default();
                let active = self
                    .device
                    .active
                    .as_ref()
                    .is_some_and(|active| active.session_id == id);
                if !active {
                    self.device.recordings.remove(&id);
                }
                let mut reply = id.to_le_bytes().to_vec();
                reply.push(u8::from(active));
                self.push(31, &reply);
            }
            103 => self.push(command, &payload[..payload.len().min(1)]),
            107 | 108 => {
                if command == 107 && self.device.active.is_none() {
                    let end = payload
                        .iter()
                        .position(|&byte| byte == 0)
                        .unwrap_or(payload.len());
                    let name = String::from_utf8_lossy(&payload[..end]);
                    if name.len() <= 31 {
                        self.device.name = name.into_owned();
                    }
                }
                let mut reply = [0; 32];
                let name = self.device.name.as_bytes();
                reply[..name.len()].copy_from_slice(name);
                self.push(108, &reply);
            }
            128 => {
                self.device.settings.insert(FIND_MY, 0);
                self.restart();
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn battery_changed(&mut self) {
        self.report(json!({"kind": "battery", "level": self.device.level, "charging": self.device.charging}));
        self.push_battery();
    }

    fn push_battery(&mut self) {
        self.push(9, &[u8::from(self.device.charging), self.device.level]);
    }

    pub(crate) fn start_recording(&mut self) {
        let status = if self.device.usb_disk {
            Fault::UsbDisk as u8
        } else if self.device.active.is_some() {
            4
        } else {
            self.device.fault.map_or(0, |fault| fault as u8)
        };
        if status == 0 {
            let now = self.clock.now();
            let session_id = self.device.free_session_id(now / 1_000);
            self.device.active = Some(Recording {
                session_id,
                running_since: Some(now),
                recorded_ms: 0,
                live: None,
            });
            self.device.hardware.recording_started(now);
            self.recording_event("recording", session_id);
        }
        self.stop_file(true);
        self.push_recording(
            START_RECORDING,
            self.device
                .active
                .as_ref()
                .map_or(0, |active| active.session_id),
            0,
            status,
        );
    }

    pub(crate) fn pause_recording(&mut self, session_id: u32) {
        let now = self.clock.now();
        let (position, status) = match &mut self.device.active {
            None => (0, 3),
            Some(active) => {
                let status = if active.session_id != session_id {
                    2
                } else if active.running_since.is_none() {
                    1
                } else {
                    active.recorded_ms = active.duration_ms(now);
                    active.running_since = None;
                    0
                };
                (active.position(now), status)
            }
        };
        if status == 0 {
            self.device.hardware.recording_changed(now, 0);
            self.recording_event("paused", session_id);
            if self
                .link
                .as_ref()
                .and_then(|link| link.transfer.as_ref())
                .is_some_and(|transfer| {
                    matches!(transfer.source, TransferSource::Live) && transfer.end.is_none()
                })
            {
                self.stop_file(true);
            }
        }
        self.push_recording(PAUSE_RECORDING, session_id, position, status);
    }

    pub(crate) fn resume_recording(&mut self, session_id: u32) {
        let now = self.clock.now();
        let (position, status) = match &mut self.device.active {
            None => (0, 6),
            Some(active) => {
                let status = if active.session_id == session_id && active.running_since.is_none() {
                    self.device.fault.map_or(0, |fault| fault as u8)
                } else {
                    6
                };
                if status == 0 {
                    active.running_since = Some(now);
                }
                (active.position(now), status)
            }
        };
        if status == 0 {
            self.device.hardware.recording_changed(now, 0);
            self.recording_event("recording", session_id);
        }
        self.push_recording(RESUME_RECORDING, session_id, position, status);
    }

    fn push_recording(&mut self, command: u16, session_id: u32, size: u32, status: u8) {
        let mut reply = session_id.to_le_bytes().to_vec();
        reply.extend(size.to_le_bytes());
        reply.extend([status, 1]);
        self.push(command, &reply);
    }

    pub(crate) fn add_recording(&mut self, seconds: u64, started_at: u64) -> u32 {
        let id = self.device.free_session_id(started_at);
        self.device
            .recordings
            .insert(id, FinishedRecording::new(seconds * 1_000));
        id
    }

    pub(crate) fn finish_recording(&mut self, haptics: u64) -> Option<u32> {
        let active = self.device.active.take()?;
        let id = active.session_id;
        let now = self.clock.now();
        self.device.recordings.insert(id, active.finish(now));
        self.device.hardware.recording_changed(now, haptics);
        self.recording_event("stopped", id);
        Some(id)
    }

    pub(crate) fn stop_recording(&mut self, reason: u8) -> Result<(), String> {
        self.stop_file(true);
        let id = self.finish_recording(2);
        if self.link.as_ref().is_some_and(Link::open) {
            let size = if let Some(id) = id {
                self.finished_file(id)?.len() as u32
            } else {
                0
            };
            let mut reply = id.unwrap_or(0).to_le_bytes().to_vec();
            reply.extend([reason, u8::from(id.is_some())]);
            reply.extend(size.to_le_bytes());
            self.push(STOP_RECORDING, &reply);
        }
        Ok(())
    }

    pub(crate) fn restart(&mut self) {
        self.close_link("the device restarted");
        self.finish_recording(0);
        self.device.hardware.wake(self.clock.now());
    }

    fn recording_event(&mut self, state: &str, session_id: u32) {
        self.report(json!({"kind": "recording", "state": state, "sessionId": session_id}));
    }

    fn finished_file(&mut self, id: u32) -> Result<&Arc<[u8]>, String> {
        let account = self
            .device
            .account
            .as_deref()
            .ok_or("no accepted account")?;
        let key = self
            .device
            .recording_key
            .as_deref()
            .ok_or("no recording key")?;
        self.device
            .recordings
            .get_mut(&id)
            .ok_or("no recording")?
            .prepare(account, key)
    }

    fn send_list(&mut self, payload: &[u8]) -> Result<(), String> {
        if self.device.active.is_some() || self.device.usb_disk {
            return Ok(());
        }
        let request_id = read_u32(payload).unwrap_or_default();
        let since = payload.get(4..).and_then(read_u32).unwrap_or_default();
        let exact = payload.get(8) == Some(&1);
        let ids: Vec<_> = self
            .device
            .recordings
            .keys()
            .copied()
            .filter(|&id| if exact { id == since } else { id > since })
            .take(usize::from(u16::MAX))
            .collect();
        for index in (0..ids.len().max(1)).step_by(ENTRIES_PER_LIST_PACKET) {
            let mut reply = request_id.to_le_bytes().to_vec();
            reply.extend((ids.len() as u16).to_le_bytes());
            reply.extend((index as u16).to_le_bytes());
            for &id in &ids[index..(index + ENTRIES_PER_LIST_PACKET).min(ids.len())] {
                let size = self.finished_file(id)?.len() as u32;
                reply.extend(id.to_le_bytes());
                reply.extend(size.to_le_bytes());
                reply.extend([0, 1]);
            }
            self.push(26, &reply);
            if self.options.repeat_list_packets {
                self.push(26, &reply);
            }
        }
        Ok(())
    }

    fn start_transfer(&mut self, payload: &[u8]) -> Result<(), String> {
        let session_id = read_u32(payload).unwrap_or_default();
        let offset = payload.get(4..).and_then(read_u32).unwrap_or_default() as usize;
        let end = payload.get(8..).and_then(read_u32).unwrap_or_default() as usize;
        let known = self.device.recordings.contains_key(&session_id);
        let mut transfer = None;
        if let Some(active) = self
            .device
            .active
            .as_mut()
            .filter(|active| active.session_id == session_id)
        {
            if active.live.is_none() {
                let account = self
                    .device
                    .account
                    .as_deref()
                    .ok_or("no accepted account")?;
                let key = self
                    .device
                    .recording_key
                    .as_deref()
                    .ok_or("no recording key")?;
                active.live = Some(LiveFile::new(account, key)?);
            }
            transfer = Some(Transfer {
                session_id,
                offset,
                end: (end != 0).then_some(end),
                source: TransferSource::Live,
            });
        } else if known {
            let file = Arc::clone(self.finished_file(session_id)?);
            let end = if end == 0 {
                file.len()
            } else {
                end.min(file.len())
            };
            transfer = Some(Transfer {
                session_id,
                offset,
                end: Some(end),
                source: TransferSource::Finished(file),
            });
        }

        let mut reply = session_id.to_le_bytes().to_vec();
        reply.push(if transfer.is_some() { 0 } else { 2 });
        self.push(28, &reply);
        if let Some(transfer) = transfer {
            self.stop_file(false);
            self.link.as_mut().unwrap().transfer = Some(transfer);
            self.transfer_event("started", session_id);
        }
        Ok(())
    }
}
