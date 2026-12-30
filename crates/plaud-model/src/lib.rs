#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod config;
mod control;
mod device;
mod gatt;
mod hardware;
mod recording;

use std::collections::{BTreeMap, VecDeque};

use plaud_protocol::{
    commands::{
        command_of, encode_file_packet, encode_frame, handshake_payload, payload_of, FilePacket,
        FEATURES,
    },
    encode_note_pro_advertisement,
    key_exchange::{SessionCipher, KEYS, SIGNATURE, SIGNATURE_ACCEPTED},
    NoteProAdvertisement, RecordingChunk, PROTOCOL_VERSION,
};
use serde_json::{json, Value};

use config::{Clock, Options, MAX_SECONDS};
use gatt::{parse_public_key, KeyParts, WriteError};
use hardware::Hardware;
use recording::{FinishedRecording, Recording, Transfer, TransferSource};

const MAX_EVENTS: usize = 1_000;
const PACKETS_PER_DRAIN: usize = 16;

const HANDSHAKE_TIMEOUT: &str = "the phone named no accepted account in time";
const FEATURES_TIMEOUT: &str = "the phone did not answer the device";

/// In-memory Note Pro state, its control log, and at most one encrypted GATT connection.
pub struct Model {
    options: Options,
    advertisement: [u8; 25],
    known_key: Option<Vec<u8>>,
    clock: Clock,
    device: Device,
    link: Option<Link>,
    events: VecDeque<Value>,
    last_event: u64,
}

struct Device {
    account: Option<String>,
    recording_key: Option<Vec<u8>>,
    name: String,
    level: u8,
    charging: bool,
    usb_disk: bool,
    fault: Option<control::Fault>,
    settings: BTreeMap<u16, u32>,
    recordings: BTreeMap<u32, FinishedRecording>,
    active: Option<Recording>,
    hardware: Hardware,
}

struct Link {
    phase: Phase,
    deadline: Option<(u64, &'static str)>,
    notifications: Vec<Vec<u8>>,
    transfer: Option<Transfer>,
}

enum Phase {
    Signature(KeyParts),
    PublicKey {
        signature: KeyParts,
        public_key: KeyParts,
    },
    Encrypted {
        cipher: SessionCipher,
        public_key: Vec<u8>,
        accepted: bool,
    },
}

impl Link {
    fn open(&self) -> bool {
        matches!(self.phase, Phase::Encrypted { accepted: true, .. })
    }

    fn send(&mut self, frame: &[u8]) -> Result<(), plaud_protocol::Error> {
        if let Phase::Encrypted {
            cipher,
            accepted: true,
            ..
        } = &mut self.phase
        {
            self.notifications.push(cipher.seal(frame)?);
        }
        Ok(())
    }

    fn signature_accepted(&mut self) {
        let [low, high] = SIGNATURE_ACCEPTED.to_le_bytes();
        self.notifications.push(vec![low, high, 0]);
    }

    fn start_cipher(&mut self, public_key: Vec<u8>) -> Result<(), WriteError> {
        let (cipher, packets) = gatt::start(&public_key).map_err(WriteError::Internal)?;
        self.phase = Phase::Encrypted {
            cipher,
            public_key,
            accepted: false,
        };
        self.notifications.extend(packets);
        Ok(())
    }

    fn receive(
        &mut self,
        packet: &[u8],
        known_key: Option<&[u8]>,
    ) -> Result<Option<Vec<u8>>, WriteError> {
        match &mut self.phase {
            Phase::Signature(parts) => {
                if parts.receive(SIGNATURE, packet)?.is_some() {
                    if let Some(key) = known_key {
                        self.start_cipher(key.to_vec())?;
                    } else {
                        self.signature_accepted();
                        self.phase = Phase::PublicKey {
                            signature: KeyParts::default(),
                            public_key: KeyParts::default(),
                        };
                    }
                }
            }
            Phase::PublicKey {
                signature,
                public_key,
            } => {
                if gatt::read_u16(packet) == Some(SIGNATURE) {
                    if signature.receive(SIGNATURE, packet)?.is_some() {
                        self.signature_accepted();
                    }
                } else if let Some(bytes) = public_key.receive(KEYS, packet)? {
                    let pem = std::str::from_utf8(&bytes).map_err(|_| WriteError::Ignored)?;
                    let key = parse_public_key(pem).map_err(|_| WriteError::Ignored)?;
                    self.start_cipher(key)?;
                }
            }
            Phase::Encrypted { cipher, .. } => {
                return cipher
                    .open(packet.to_vec())
                    .map(Some)
                    .map_err(|_| WriteError::Ignored);
            }
        }
        Ok(None)
    }
}

impl Device {
    fn new(options: &Options, now: u64) -> Self {
        let mut device = Self {
            account: options.bound.then(|| {
                String::from_utf8(handshake_payload(&options.account_id)[3..].to_vec()).unwrap()
            }),
            recording_key: None,
            name: options.device_name.clone(),
            level: options.battery_level,
            charging: options.charging,
            usb_disk: false,
            fault: None,
            settings: BTreeMap::from([(27, 0), (32, 0), (49, 0)]),
            recordings: BTreeMap::new(),
            active: None,
            hardware: Hardware::new(now),
        };
        for (index, seconds) in options.recording_seconds.iter().enumerate() {
            let age = 3 + (options.recording_seconds.len() - 1 - index) as u64 * 26;
            let start = (now / 1_000).saturating_sub(age * 3_600);
            let session_id = device.free_session_id(start);
            device.recordings.insert(
                session_id,
                FinishedRecording::new((seconds * 1_000.0).round() as u64),
            );
        }
        device
    }

    fn free_session_id(&self, started_at: u64) -> u32 {
        let mut id = started_at.clamp(1, u64::from(u32::MAX)) as u32;
        while self.recordings.contains_key(&id)
            || self
                .active
                .as_ref()
                .is_some_and(|active| active.session_id == id)
        {
            id = id.checked_add(1).unwrap_or(1);
        }
        id
    }
}

impl Model {
    /// Creates a model from the emulator's camelCase configuration.
    pub fn new(options: Value) -> Result<Self, String> {
        let options: Options = if options.is_null() {
            Options::default()
        } else {
            if !options.is_object() {
                return Err("options must be an object".into());
            }
            serde_json::from_value(options).map_err(|error| error.to_string())?
        };
        if options.serial.len() != 16
            || !options
                .serial
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'A'..=b'F'))
        {
            return Err("a serial number has 16 hexadecimal digits".into());
        }
        if options.firmware_version > 0xff_ffff {
            return Err("firmwareVersion must fit in three bytes".into());
        }
        if options.battery_level > 100 {
            return Err("batteryLevel must be an integer from 0 to 100".into());
        }
        if options.device_name.len() > 31 {
            return Err("the name exceeds 31 bytes".into());
        }
        if options.recording_seconds.len() > usize::from(u16::MAX)
            || options
                .recording_seconds
                .iter()
                .any(|seconds| !(0.0..=f64::from(MAX_SECONDS)).contains(seconds))
        {
            return Err("invalid recordingSeconds".into());
        }

        let advertisement = encode_note_pro_advertisement(&NoteProAdvertisement {
            serial: options.serial.clone(),
            project_code: options.project_code,
            version_code: options.firmware_version,
            protocol_version: PROTOCOL_VERSION,
            bound: Some(options.bound),
        })
        .map_err(|error| error.to_string())?;

        let known_key = options
            .known_public_key_pem
            .as_deref()
            .map(parse_public_key)
            .transpose()?;
        let clock = Clock::new(options.now);
        let device = Device::new(&options, clock.now());
        Ok(Self {
            options,
            advertisement,
            known_key,
            clock,
            device,
            link: None,
            events: VecDeque::new(),
            last_event: 0,
        })
    }

    /// Returns the current JSON status without consuming events or notifications.
    pub fn status(&self) -> Value {
        let now = self.clock.now();
        let recording = self.device.active.as_ref().map(|active| {
            json!({
                "sessionId": active.session_id,
                "state": if active.running_since.is_some() { "recording" } else { "paused" },
                "seconds": active.duration_ms(now) as f64 / 1_000.0,
            })
        });
        let connection = match &self.link {
            None => "none",
            Some(link) if link.open() => "open",
            Some(_) => "connected",
        };
        json!({
            "name": self.device.name,
            "bound": self.device.account.is_some(),
            "connection": connection,
            "recording": recording,
            "battery": { "level": self.device.level, "charging": self.device.charging },
            "usbDisk": self.device.usb_disk,
            "hardware": self.device.hardware.status(&self.device, now),
            "fault": self.device.fault.map(control::Fault::name),
            "recordings": self.device.recordings.keys().collect::<Vec<_>>(),
            "lastEvent": self.last_event,
        })
    }

    /// Returns retained events with a sequence number greater than `since`.
    pub fn events(&self, since: u64) -> Vec<Value> {
        self.events
            .iter()
            .filter(|event| event["seq"].as_u64().unwrap() > since)
            .cloned()
            .collect()
    }

    /// Returns manufacturer data, or an empty vector while connected.
    pub fn advertisement(&self) -> Vec<u8> {
        if self.connected() {
            return Vec::new();
        }
        let mut bytes = self.advertisement;
        bytes[24] = u8::from(self.device.account.is_some());
        bytes.to_vec()
    }

    /// Connects one phone and starts the account deadline.
    pub fn connect(&mut self) -> Result<(), String> {
        self.update_deadline();
        if self.connected() {
            return Err("another phone is already connected".into());
        }
        let handshake_ms = self
            .options
            .deadlines
            .as_ref()
            .and_then(|deadlines| deadlines.handshake_ms);
        self.link = Some(Link {
            phase: Phase::Signature(KeyParts::default()),
            deadline: self.deadline(handshake_ms, HANDSHAKE_TIMEOUT),
            notifications: Vec::new(),
            transfer: None,
        });
        self.report(json!({"kind": "connected"}));
        Ok(())
    }

    /// Ends the link at the phone's request.
    pub fn disconnect(&mut self) {
        self.close_link("the phone disconnected");
    }

    /// Models a lost connection, including a socket that closed without disconnecting.
    pub fn drop_link(&mut self) {
        self.close_link("the device went out of range");
    }

    /// Reports whether a phone occupies the link, including during the handshake.
    pub fn connected(&self) -> bool {
        self.link.is_some()
    }

    /// Supplies one packet written to the GATT characteristic.
    pub fn write(&mut self, data: &[u8]) -> Result<(), String> {
        self.update_deadline();
        let link = self.link.as_mut().ok_or("the link is closed")?;
        match link.receive(data, self.known_key.as_deref()) {
            Ok(Some(frame)) => self.receive_frame(&frame),
            Ok(None) => Ok(()),
            Err(WriteError::Internal(error)) => Err(error),
            Err(WriteError::Ignored) => {
                self.report(json!({"kind": "write_ignored", "length": data.len()}));
                Ok(())
            }
        }
    }

    /// Advances timers, sends up to 16 file data packets, and returns all pending notifications.
    pub fn drain(&mut self) -> Vec<Vec<u8>> {
        self.update_deadline();
        self.send_file_packets();
        self.link
            .as_mut()
            .map_or_else(Vec::new, |link| std::mem::take(&mut link.notifications))
    }

    /// Records a notification shortened by the bridge to fit the negotiated MTU.
    pub fn notification_cut(&mut self, length: usize, sent: usize) {
        self.report(json!({"kind": "notification_cut", "length": length, "sent": sent}));
    }

    fn deadline(&self, delay: Option<u64>, reason: &'static str) -> Option<(u64, &'static str)> {
        delay.map(|delay| (self.clock.now().saturating_add(delay), reason))
    }

    fn update_deadline(&mut self) {
        if let Some((deadline, reason)) = self.link.as_ref().and_then(|link| link.deadline) {
            if self.clock.now() >= deadline {
                self.close_link(reason);
            }
        }
    }

    fn close_link(&mut self, reason: &str) {
        if let Some(link) = self.link.take() {
            if let Some(transfer) = link.transfer {
                self.transfer_event("aborted", transfer.session_id);
            }
            self.report(json!({"kind": "disconnected", "reason": reason}));
            if self
                .device
                .active
                .as_ref()
                .is_some_and(|active| active.running_since.is_none())
            {
                self.finish_recording(0);
            }
        }
    }

    fn report(&mut self, mut event: Value) {
        self.last_event += 1;
        event["seq"] = self.last_event.into();
        event["time"] = self.clock.now().into();
        if self.events.len() == MAX_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn receive_frame(&mut self, frame: &[u8]) -> Result<(), String> {
        let Some(command) = command_of(frame) else {
            return Ok(());
        };
        let payload = payload_of(frame);
        self.report(json!({"kind": "command", "id": command, "length": payload.len()}));
        if command == 1 {
            self.accept_account(payload);
        } else if self.link.as_ref().is_some_and(Link::open) {
            if command == FEATURES {
                if payload.starts_with(&[0xff, 8]) {
                    self.link.as_mut().unwrap().deadline = None;
                }
            } else {
                self.device_command(command, payload)?;
            }
        }
        Ok(())
    }

    fn accept_account(&mut self, payload: &[u8]) {
        if payload.len() != 35 || !payload.starts_with(&[2, 0, 0]) || !payload[3..].is_ascii() {
            return;
        }
        let account = std::str::from_utf8(&payload[3..]).unwrap();
        if self
            .device
            .account
            .as_deref()
            .is_some_and(|owner| owner != account)
        {
            return;
        }
        let answer_ms = self
            .options
            .deadlines
            .as_ref()
            .and_then(|deadlines| deadlines.answer_ms);
        let deadline = self.deadline(answer_ms, FEATURES_TIMEOUT);
        let link = self.link.as_mut().unwrap();
        let Phase::Encrypted {
            accepted,
            public_key,
            ..
        } = &mut link.phase
        else {
            return;
        };
        if self.device.account.is_none() {
            self.device.account = Some(account.into());
            self.device.hardware.wake(self.clock.now());
        }
        if self.device.recording_key.as_ref() != Some(public_key) {
            self.device.recording_key = Some(public_key.clone());
            for recording in self.device.recordings.values_mut() {
                recording.file = None;
            }
            if let Some(active) = self.device.active.as_mut() {
                active.live = None;
            }
        }
        *accepted = true;
        link.deadline = deadline;
        let mut reply = vec![0];
        reply.extend(PROTOCOL_VERSION.to_le_bytes());
        reply.extend([9, 0, 1, 1, 0, 1, b'V']);
        reply.extend(&self.options.firmware_version.to_le_bytes()[..3]);
        self.push(1, &reply);
        self.push(FEATURES, &0x1ffu32.to_le_bytes());
    }

    fn send(&mut self, frame: &[u8]) {
        if let Some(link) = &mut self.link {
            if link.send(frame).is_err() {
                self.close_link("the encrypted session ended");
            }
        }
    }

    fn push(&mut self, id: u16, payload: &[u8]) {
        if self.link.as_ref().is_some_and(Link::open) {
            self.report(json!({"kind": "push", "id": id, "length": payload.len()}));
            self.send(&encode_frame(id, payload).expect("the command payload fits in one frame"));
        }
    }

    fn send_file_packets(&mut self) {
        let mut transfer = match self.link.as_mut().and_then(|link| link.transfer.take()) {
            Some(transfer) => transfer,
            None => return,
        };
        let file = match &transfer.source {
            TransferSource::Live => {
                let active = self.device.active.as_mut().unwrap();
                let duration_ms = active.duration_ms(self.clock.now());
                active.live.as_mut().unwrap().read(duration_ms)
            }
            TransferSource::Finished(file) => file,
        };
        let end = transfer.end.unwrap_or(file.len()).min(file.len());
        let mut frames = Vec::new();
        for _ in 0..PACKETS_PER_DRAIN {
            if transfer.offset >= end {
                break;
            }
            let next = (transfer.offset + 208).min(end);
            frames.push(FilePacket::Data(RecordingChunk {
                session_id: transfer.session_id,
                offset: transfer.offset as u32,
                data: file[transfer.offset..next].to_vec(),
            }));
            transfer.offset = next;
        }
        for frame in frames {
            self.send_file_packet(&frame);
        }
        if !self.connected() {
            self.transfer_event("aborted", transfer.session_id);
        } else if transfer.end.is_some_and(|end| transfer.offset >= end) {
            self.transfer_event("completed", transfer.session_id);
            self.send_file_packet(&FilePacket::End { is_complete: true });
            self.send_file_packet(&FilePacket::Done {
                session_id: transfer.session_id,
            });
        } else if let Some(link) = &mut self.link {
            link.transfer = Some(transfer);
        }
    }

    fn stop_file(&mut self, send_end: bool) {
        if let Some(transfer) = self.link.as_mut().and_then(|link| link.transfer.take()) {
            self.transfer_event("aborted", transfer.session_id);
            if send_end {
                self.send_file_packet(&FilePacket::End { is_complete: false });
            }
        }
    }

    fn send_file_packet(&mut self, packet: &FilePacket) {
        self.send(&encode_file_packet(packet).expect("the file packet fits in one frame"));
    }

    fn transfer_event(&mut self, state: &str, session_id: u32) {
        self.report(json!({"kind": "transfer", "state": state, "sessionId": session_id}));
    }
}
