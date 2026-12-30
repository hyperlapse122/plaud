use std::{
    collections::VecDeque,
    sync::LazyLock,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{
    commands::{self as cmd, Command, FilePacket},
    key_exchange::{self, SessionCipher},
    read_u16, read_u32, BatteryInfo, Credentials, DeviceState, Error, HandshakeInfo,
    RecordingChunk, RecordingEntry, RecordingStatus, SettingValue, StoppedRecording, StorageInfo,
    GATT_NOTIFY_UUID, GATT_WRITE_UUID,
};

const COMMAND_TIMEOUT_MS: u32 = 4_000;
const START_TRANSFER_TIMEOUT_MS: u32 = 5_000;
const STOP_TRANSFER_TIMEOUT_MS: u32 = 3_000;
const RECORDING_TIMEOUT_MS: u32 = 10_000;
const CANCELLATION_POLL_MS: u32 = 100;

/// A connected BLE adapter with a subscription to the Note Pro notification characteristic.
pub trait Transport: Send {
    /// Buffers notifications that arrive during the write so the next read can receive them.
    fn write(&mut self, characteristic: &str, data: &[u8]) -> Result<(), String>;

    /// Returns one notification with its full characteristic UUID. Return `Ok(None)` when
    /// the wait expires, or `Err` when the underlying connection is lost. A zero wait polls.
    fn read(&mut self, timeout_ms: u32) -> Result<Option<(String, Vec<u8>)>, String>;

    /// The time on the steady clock that `read` waits with. A session measures its deadlines
    /// on this clock, so an emulated recorder that runs slower than real time can supply its own.
    fn elapsed(&self) -> Duration {
        static START: LazyLock<Instant> = LazyLock::new(Instant::now);
        START.elapsed()
    }

    fn disconnect(&mut self);
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SessionOptions {
    /// The host timezone's current signed offset from UTC, in minutes.
    pub timezone_minutes: i16,
}

struct Deadline {
    start: Duration,
    timeout_ms: u32,
    first: bool,
}

impl Deadline {
    fn new(now: Duration, timeout_ms: u32) -> Self {
        Self {
            start: now,
            timeout_ms,
            first: true,
        }
    }

    fn remaining(&mut self, now: Duration) -> Option<u32> {
        if std::mem::take(&mut self.first) && self.timeout_ms == 0 {
            return Some(0);
        }
        let duration = Duration::from_millis(u64::from(self.timeout_ms));
        let remaining = duration.checked_sub(now.saturating_sub(self.start))?;
        let milliseconds = remaining.as_nanos().div_ceil(1_000_000);
        Some(milliseconds as u32)
    }

    fn timeout(&self, waiting_for: impl Into<String>) -> Error {
        Error::Timeout {
            waiting_for: waiting_for.into(),
            timeout_ms: self.timeout_ms,
        }
    }
}

struct Transfer {
    session_id: u32,
    pending: VecDeque<FilePacket>,
}

/// A synchronous, authenticated Note Pro session. Call `poll_event` while idle to handle pushes.
pub struct Session {
    transport: Box<dyn Transport>,
    cipher: Option<SessionCipher>,
    handshake: Option<HandshakeInfo>,
    closed: Option<Error>,
    events: VecDeque<Vec<u8>>,
    transfer: Option<Transfer>,
    last_list_request: Option<u32>,
}

impl Session {
    pub fn open(transport: Box<dyn Transport>, credentials: &Credentials) -> Result<Self, Error> {
        Self::open_with_options(transport, credentials, SessionOptions::default())
    }

    pub fn open_with_options(
        transport: Box<dyn Transport>,
        credentials: &Credentials,
        options: SessionOptions,
    ) -> Result<Self, Error> {
        let mut session = Self {
            transport,
            cipher: None,
            handshake: None,
            closed: None,
            events: VecDeque::new(),
            transfer: None,
            last_list_request: None,
        };
        if credentials.account_id.is_empty() {
            return Err(Error::InvalidCredentials);
        }
        session.cipher = Some(session.exchange_keys(credentials)?);
        let handshake_frame = session
            .request(
                cmd::HANDSHAKE.request,
                cmd::HANDSHAKE.response,
                &cmd::handshake_payload(&credentials.account_id),
                5_000,
            )
            .map_err(|error| match error {
                Error::Timeout { .. } => Error::AccountRejected,
                error => error,
            })?;
        let handshake = cmd::HANDSHAKE.parse_reply(&handshake_frame)?;
        if handshake.status != 0 {
            return Err(Error::AccountRejected);
        }
        session.handshake = Some(handshake);
        session.sync_time(epoch_seconds(), options.timezone_minutes)?;
        Ok(session)
    }

    pub fn handshake(&self) -> &HandshakeInfo {
        self.handshake.as_ref().expect("open initializes handshake")
    }

    pub fn is_closed(&self) -> bool {
        self.closed.is_some()
    }

    pub fn closed_error(&self) -> Option<&Error> {
        self.closed.as_ref()
    }

    pub fn close(&mut self) {
        self.finish(Error::Disconnected(
            "The connection to the device closed".into(),
        ));
    }

    fn finish(&mut self, error: Error) {
        if self.closed.is_none() {
            self.closed = Some(error);
            self.cipher = None;
            self.transfer = None;
            self.events.clear();
            self.transport.disconnect();
        }
    }

    fn deadline(&self, timeout_ms: u32) -> Deadline {
        Deadline::new(self.transport.elapsed(), timeout_ms)
    }

    fn check_open(&self) -> Result<(), Error> {
        self.closed.clone().map_or(Ok(()), Err)
    }

    fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        self.check_open()?;
        self.transport
            .write(GATT_WRITE_UUID, data)
            .map_err(Error::Write)
    }

    fn read_notification(&mut self, timeout: &mut Deadline) -> Result<Option<Vec<u8>>, Error> {
        self.check_open()?;
        while let Some(remaining) = timeout.remaining(self.transport.elapsed()) {
            match self.transport.read(remaining) {
                Ok(Some((uuid, packet))) if uuid.eq_ignore_ascii_case(GATT_NOTIFY_UUID) => {
                    return Ok(Some(packet));
                }
                Ok(Some(_)) => {}
                Ok(None) => return Ok(None),
                Err(reason) => {
                    let error = Error::Disconnected(reason);
                    self.finish(error.clone());
                    return Err(error);
                }
            }
        }
        Ok(None)
    }

    fn read_frame(&mut self, timeout: &mut Deadline) -> Result<Option<Vec<u8>>, Error> {
        while let Some(packet) = self.read_notification(timeout)? {
            let cipher = self.cipher.as_mut().ok_or(Error::Cipher)?;
            if let Ok(frame) = cipher.open(packet) {
                return Ok(Some(frame));
            }
            // Late key-exchange packets and rejected encrypted packets do not enter the session.
        }
        Ok(None)
    }

    fn key_reply(
        &mut self,
        timeout_ms: u32,
        waiting_for: &str,
        accepts_signature: bool,
    ) -> Result<Vec<u8>, Error> {
        let mut deadline = self.deadline(timeout_ms);
        while let Some(packet) = self.read_notification(&mut deadline)? {
            if packet.len() >= 2 {
                let kind = read_u16(&packet, 0);
                if kind == key_exchange::KEYS && packet.len() >= 4
                    || accepts_signature && kind == key_exchange::SIGNATURE_ACCEPTED
                {
                    return Ok(packet);
                }
            }
        }
        Err(deadline.timeout(waiting_for))
    }

    fn exchange_keys(&mut self, credentials: &Credentials) -> Result<SessionCipher, Error> {
        for packet in
            key_exchange::build_key_packets(key_exchange::SIGNATURE, &credentials.signature)?
        {
            self.write(&packet)?;
        }
        let mut first = self.key_reply(3_000, "answer to the signature", true)?;
        if read_u16(&first, 0) == key_exchange::SIGNATURE_ACCEPTED {
            for packet in key_exchange::build_public_key_packets(&credentials.public_key_der)? {
                self.write(&packet)?;
            }
            first = self.key_reply(4_000, "session key", false)?;
        }

        let total = usize::from(key_exchange::parse_key_packet(&first)?.total);
        let mut packets = vec![first];
        while packets.len() < total {
            packets.push(self.key_reply(4_000, "session key", false)?);
        }
        let envelope = key_exchange::join_key_packets(&packets)?;
        key_exchange::open_session_cipher(&envelope, &credentials.private_key_der)
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), Error> {
        self.check_open()?;
        let packet = self.cipher.as_mut().ok_or(Error::Cipher)?.seal(frame)?;
        self.write(&packet)
    }

    /// Sends a command whose reply, if any, will be handled as unsolicited data.
    pub fn send(&mut self, command: u16, payload: &[u8]) -> Result<(), Error> {
        self.send_frame(&cmd::encode_frame(command, payload)?)
    }

    /// Sends a command and waits for a reply with the expected command identifier.
    pub fn request(
        &mut self,
        request: u16,
        response: u16,
        payload: &[u8],
        timeout_ms: u32,
    ) -> Result<Vec<u8>, Error> {
        self.request_matching(request, response, payload, timeout_ms, |_| true)
    }

    fn request_matching(
        &mut self,
        request: u16,
        response: u16,
        payload: &[u8],
        timeout_ms: u32,
        matches: impl Fn(&[u8]) -> bool,
    ) -> Result<Vec<u8>, Error> {
        let mut deadline = self.deadline(timeout_ms);
        self.send(request, payload)?;
        self.wait_for_reply(response, &mut deadline, matches)?
            .ok_or_else(|| deadline.timeout(format!("reply to command {request}")))
    }

    fn wait_for_reply(
        &mut self,
        response: u16,
        deadline: &mut Deadline,
        matches: impl Fn(&[u8]) -> bool,
    ) -> Result<Option<Vec<u8>>, Error> {
        while let Some(frame) = self.read_frame(deadline)? {
            if cmd::command_of(&frame) == Some(response) && matches(&frame) {
                return Ok(Some(frame));
            }
            self.handle_unsolicited(frame);
        }
        Ok(None)
    }

    fn call<T>(&mut self, command: &Command<T>, payload: &[u8]) -> Result<T, Error> {
        let reply = self.request(
            command.request,
            command.response,
            payload,
            COMMAND_TIMEOUT_MS,
        )?;
        command.parse_reply(&reply)
    }

    fn call_for_session<T>(
        &mut self,
        command: &Command<T>,
        session_id: u32,
        payload: &[u8],
        timeout_ms: u32,
    ) -> Result<T, Error> {
        let reply = self.request_matching(
            command.request,
            command.response,
            payload,
            timeout_ms,
            |frame| matches_u32(frame, session_id),
        )?;
        command.parse_reply(&reply)
    }

    fn handle_unsolicited(&mut self, frame: Vec<u8>) {
        if let Some(packet) = cmd::parse_file_packet(&frame) {
            if let Some(transfer) = &mut self.transfer {
                let belongs_to_transfer = match &packet {
                    FilePacket::Data(chunk) => chunk.session_id == transfer.session_id,
                    FilePacket::Done { session_id } => *session_id == transfer.session_id,
                    FilePacket::End { .. } => true,
                };
                if belongs_to_transfer {
                    transfer.pending.push_back(packet);
                }
            }
            return;
        }
        match cmd::command_of(&frame) {
            Some(cmd::FEATURES) => {
                let _ = self.send_frame(&cmd::features_answer());
            }
            Some(cmd::EVENT) => {
                if let Some(answer) = cmd::event_answer(&frame) {
                    let _ = self.send_frame(&answer);
                }
            }
            Some(command) if command == cmd::LIST_RECORDINGS.response => return,
            _ => {}
        }
        self.events.push_back(frame);
    }

    /// Returns one push frame and processes any acknowledgments due before it.
    pub fn poll_event(&mut self, timeout_ms: u32) -> Result<Option<Vec<u8>>, Error> {
        self.check_open()?;
        let mut deadline = self.deadline(timeout_ms);
        loop {
            if let Some(event) = self.events.pop_front() {
                return Ok(Some(event));
            }
            let Some(frame) = self.read_frame(&mut deadline)? else {
                return Ok(None);
            };
            self.handle_unsolicited(frame);
        }
    }

    pub fn get_state(&mut self) -> Result<DeviceState, Error> {
        self.call(&cmd::GET_STATE, &[])
    }

    pub fn sync_time(&mut self, epoch_seconds: u32, timezone_minutes: i16) -> Result<u32, Error> {
        self.call(
            &cmd::SYNC_TIME,
            &cmd::sync_time_payload(epoch_seconds, timezone_minutes),
        )
    }

    pub fn get_storage(&mut self) -> Result<StorageInfo, Error> {
        self.call(&cmd::GET_STORAGE, &[])
    }

    pub fn read_setting(&mut self, setting: u16) -> Result<SettingValue, Error> {
        self.setting(setting, &cmd::read_setting_payload(setting))
    }

    pub fn write_setting(&mut self, setting: u16, value: u32) -> Result<SettingValue, Error> {
        self.setting(setting, &cmd::write_setting_payload(setting, value))
    }

    fn setting(&mut self, setting: u16, payload: &[u8]) -> Result<SettingValue, Error> {
        let reply = self.request_matching(
            cmd::SETTING.request,
            cmd::SETTING.response,
            payload,
            COMMAND_TIMEOUT_MS,
            |frame| frame.len() < 5 || read_u16(frame, 3) == setting,
        )?;
        cmd::SETTING.parse_reply(&reply)
    }

    pub fn get_battery(&mut self) -> Result<BatteryInfo, Error> {
        self.call(&cmd::GET_BATTERY, &[])
    }

    pub fn start_recording(&mut self) -> Result<RecordingStatus, Error> {
        self.call(&cmd::START_RECORDING, &cmd::START_STOP_RECORDING_PAYLOAD)
    }

    pub fn pause_recording(&mut self, session_id: u32) -> Result<RecordingStatus, Error> {
        self.call_for_session(
            &cmd::PAUSE_RECORDING,
            session_id,
            &cmd::pause_resume_recording_payload(session_id),
            COMMAND_TIMEOUT_MS,
        )
    }

    pub fn resume_recording(&mut self, session_id: u32) -> Result<RecordingStatus, Error> {
        self.call_for_session(
            &cmd::RESUME_RECORDING,
            session_id,
            &cmd::pause_resume_recording_payload(session_id),
            COMMAND_TIMEOUT_MS,
        )
    }

    pub fn stop_recording(&mut self) -> Result<StoppedRecording, Error> {
        self.call(&cmd::STOP_RECORDING, &cmd::START_STOP_RECORDING_PAYLOAD)
    }

    pub fn list_recordings(&mut self) -> Result<Vec<RecordingEntry>, Error> {
        if self.get_state()?.session_id != 0 {
            return Err(Error::RecordingActive);
        }
        let now = epoch_seconds();
        let request_id = self
            .last_list_request
            .map_or(now, |last| now.max(last.wrapping_add(1)));
        self.last_list_request = Some(request_id);

        let command = &cmd::LIST_RECORDINGS;
        let mut deadline = self.deadline(COMMAND_TIMEOUT_MS);
        self.send(command.request, &cmd::list_recordings_payload(request_id))?;
        let mut entries = Vec::new();
        let mut total = None;
        loop {
            let reply = self
                .wait_for_reply(command.response, &mut deadline, |frame| {
                    matches_u32(frame, request_id)
                })?
                .ok_or_else(|| deadline.timeout("recording list"))?;
            let part = command.parse_reply(&reply)?;
            if usize::from(part.index) != entries.len() {
                continue;
            }
            let expected = *total.get_or_insert(usize::from(part.total));
            if expected != usize::from(part.total) || entries.len() + part.entries.len() > expected
            {
                return Err(Error::InvalidPacket(
                    "Inconsistent recording list length".into(),
                ));
            }
            if !part.entries.is_empty() {
                entries.extend(part.entries);
                deadline = self.deadline(COMMAND_TIMEOUT_MS);
            }
            if entries.len() == expected {
                return Ok(entries);
            }
        }
    }

    /// Starts a file transfer. A zero end offset requests the full file, including a growing recording.
    pub fn start_transfer(&mut self, session_id: u32, start: u32, end: u32) -> Result<(), Error> {
        self.check_open()?;
        if self.transfer.is_some() {
            return Err(Error::TransferActive);
        }
        if end != 0 && start > end {
            return Err(Error::InvalidInput(
                "The recording start offset exceeds the end offset".into(),
            ));
        }
        let payload = cmd::start_transfer_payload(session_id, start, end);
        let reply = self.call_for_session(
            &cmd::START_TRANSFER,
            session_id,
            &payload,
            START_TRANSFER_TIMEOUT_MS,
        )?;
        check_status(reply.status, "send the recording")?;
        self.transfer = Some(Transfer {
            session_id,
            pending: VecDeque::new(),
        });
        Ok(())
    }

    /// Reads the next available file chunk. Completion or failure clears local state and requests a stop on the device.
    pub fn next_recording_chunk(&mut self) -> Result<Option<RecordingChunk>, Error> {
        self.next_recording_chunk_inner(None)
    }

    /// Reads a chunk and checks for cancellation between frames and polling intervals of up to 100 ms.
    pub fn next_recording_chunk_cancellable(
        &mut self,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Option<RecordingChunk>, Error> {
        self.next_recording_chunk_inner(Some(&mut cancelled))
    }

    fn next_recording_chunk_inner(
        &mut self,
        cancelled: Option<&mut dyn FnMut() -> bool>,
    ) -> Result<Option<RecordingChunk>, Error> {
        self.check_open()?;
        if self.transfer.is_none() {
            return Ok(None);
        }
        let result = self.read_transfer_chunk(cancelled);
        if !matches!(result, Ok(Some(_))) {
            let _ = self.stop_transfer();
        }
        result
    }

    fn read_transfer_chunk(
        &mut self,
        mut cancelled: Option<&mut dyn FnMut() -> bool>,
    ) -> Result<Option<RecordingChunk>, Error> {
        let mut deadline = self.deadline(RECORDING_TIMEOUT_MS);
        loop {
            if cancelled.as_mut().is_some_and(|cancelled| cancelled()) {
                return Err(Error::TransferAborted);
            }
            let transfer = self.transfer.as_mut().expect("there is an active transfer");
            match transfer.pending.pop_front() {
                Some(FilePacket::Data(chunk)) => return Ok(Some(chunk)),
                Some(FilePacket::Done { .. }) => return Ok(None),
                Some(FilePacket::End { is_complete: false }) => return Err(Error::TransferAborted),
                Some(FilePacket::End { is_complete: true }) => continue,
                None => {}
            }
            let frame = if cancelled.is_some() {
                let remaining = deadline
                    .remaining(self.transport.elapsed())
                    .ok_or_else(|| deadline.timeout("recording data"))?;
                let mut interval = self.deadline(remaining.min(CANCELLATION_POLL_MS));
                let Some(frame) = self.read_frame(&mut interval)? else {
                    continue;
                };
                frame
            } else {
                self.read_frame(&mut deadline)?
                    .ok_or_else(|| deadline.timeout("recording data"))?
            };
            self.handle_unsolicited(frame);
        }
    }

    /// Stops an active transfer and discards pending file frames before the next transfer.
    pub fn stop_transfer(&mut self) -> Result<(), Error> {
        if self.transfer.take().is_none() {
            return Ok(());
        }
        let command = &cmd::STOP_TRANSFER;
        let reply = self.request(
            command.request,
            command.response,
            &[],
            STOP_TRANSFER_TIMEOUT_MS,
        )?;
        command.parse_reply(&reply)
    }

    pub fn delete_recording(&mut self, session_id: u32) -> Result<(), Error> {
        let reply = self.call_for_session(
            &cmd::DELETE_RECORDING,
            session_id,
            &session_id.to_le_bytes(),
            COMMAND_TIMEOUT_MS,
        )?;
        check_status(reply.status, "delete the recording")
    }

    pub fn set_usb_disk(&mut self, enabled: bool) -> Result<bool, Error> {
        self.call(&cmd::SET_USB_DISK, &cmd::set_usb_disk_payload(enabled))
    }

    pub fn set_device_name(&mut self, name: &str) -> Result<String, Error> {
        self.call(&cmd::SET_DEVICE_NAME, &cmd::set_device_name_payload(name)?)
    }

    pub fn get_device_name(&mut self) -> Result<String, Error> {
        self.call(&cmd::GET_DEVICE_NAME, &[])
    }

    pub fn reset_find_my(&mut self) -> Result<(), Error> {
        self.send(cmd::RESET_FIND_MY, &[])
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

fn epoch_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as u32
}

fn matches_u32(frame: &[u8], value: u32) -> bool {
    frame.len() < 7 || read_u32(frame, 3) == value
}

fn check_status(status: u8, operation: &'static str) -> Result<(), Error> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::DeviceStatus { operation, status })
    }
}
