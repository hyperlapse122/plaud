//! Requests, replies, and file packets for the Note Pro v20 wire format.

use crate::{read_u16, read_u24, read_u32, read_u64, Error};

const COMMAND_FRAME: u8 = 1;
const FILE_FRAME: u8 = 2;
const FRAME_HEADER_SIZE: usize = 3;
const MAX_FRAME_SIZE: usize = 255;
pub const MAX_DEVICE_NAME_BYTES: usize = 31;

pub mod setting {
    pub const FIND_MY: u16 = 27;
    pub const BATTERY_MODE: u16 = 32;
    pub const BEACON: u16 = 49;
}

pub const EVENT: u16 = 19;
pub const TRANSFER_DONE: u16 = 29;
pub const FEATURES: u16 = 138;
pub const RESET_FIND_MY: u16 = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandshakeInfo {
    pub status: u8,
    pub protocol_version: u16,
    pub timezone_minutes: i16,
    pub version_letter: char,
    pub version_code: u32,
}

impl HandshakeInfo {
    pub fn version(&self) -> String {
        format!("{}{:04}", self.version_letter, self.version_code)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceState {
    /// The active or paused recording, or zero when there is no recording.
    pub session_id: u32,
    pub find_my_token: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatteryInfo {
    pub charging: bool,
    pub level: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StorageInfo {
    pub free_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SettingValue {
    pub setting: u16,
    pub value: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecordingStatus {
    pub session_id: u32,
    pub file_size: u32,
    pub status: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StoppedRecording {
    pub session_id: u32,
    pub file_size: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecordingEntry {
    /// The recording start time in Unix seconds.
    pub session_id: u32,
    pub size: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordingChunk {
    pub session_id: u32,
    pub offset: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordingList {
    pub request_id: u32,
    pub total: u16,
    pub index: u16,
    pub entries: Vec<RecordingEntry>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FileStatus {
    pub session_id: u32,
    pub status: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FilePacket {
    Data(RecordingChunk),
    End { is_complete: bool },
    Done { session_id: u32 },
}

pub struct Command<T> {
    pub request: u16,
    pub response: u16,
    min_reply_size: usize,
    parse: fn(&[u8]) -> T,
}

impl<T> Command<T> {
    const fn new(
        request: u16,
        response: u16,
        min_reply_size: usize,
        parse: fn(&[u8]) -> T,
    ) -> Self {
        Self {
            request,
            response,
            min_reply_size,
            parse,
        }
    }

    pub fn parse_reply(&self, frame: &[u8]) -> Result<T, Error> {
        if frame.len() < self.min_reply_size {
            return Err(Error::InvalidPacket(format!(
                "The reply to command {} has {} bytes, expected at least {}",
                self.request,
                frame.len(),
                self.min_reply_size
            )));
        }
        if command_of(frame) != Some(self.response) {
            return Err(Error::InvalidPacket(format!(
                "Expected a reply to command {}",
                self.request
            )));
        }
        Ok((self.parse)(frame))
    }
}

pub const HANDSHAKE: Command<HandshakeInfo> = Command::new(1, 1, 16, |frame| HandshakeInfo {
    status: frame[3],
    protocol_version: read_u16(frame, 4),
    timezone_minutes: i16::from(frame[6] as i8) * 60 + i16::from(frame[7] as i8),
    version_letter: char::from(frame[12]),
    version_code: read_u24(frame, 13),
});

pub const GET_STATE: Command<DeviceState> = Command::new(3, 3, 16, |frame| DeviceState {
    session_id: read_u32(frame, 11),
    find_my_token: frame[15],
});

pub const SYNC_TIME: Command<u32> = Command::new(4, 4, 7, |frame| read_u32(frame, 3));

pub const GET_STORAGE: Command<StorageInfo> = Command::new(6, 6, 19, |frame| StorageInfo {
    free_bytes: read_u64(frame, 3),
    total_bytes: read_u64(frame, 11),
});

pub const SETTING: Command<SettingValue> = Command::new(8, 8, 9, |frame| SettingValue {
    setting: read_u16(frame, 3),
    value: read_u32(frame, 5),
});

pub const GET_BATTERY: Command<BatteryInfo> = Command::new(9, 9, 5, |frame| BatteryInfo {
    charging: frame[3] == 1,
    level: frame[4],
});

fn record_status(frame: &[u8]) -> RecordingStatus {
    RecordingStatus {
        session_id: read_u32(frame, 3),
        file_size: read_u32(frame, 7),
        status: frame[11],
    }
}

pub const START_RECORDING: Command<RecordingStatus> = Command::new(20, 20, 12, record_status);
pub const PAUSE_RECORDING: Command<RecordingStatus> = Command::new(21, 21, 12, record_status);
pub const RESUME_RECORDING: Command<RecordingStatus> = Command::new(22, 22, 12, record_status);
pub const STOP_RECORDING: Command<StoppedRecording> =
    Command::new(23, 23, 13, |frame| StoppedRecording {
        session_id: read_u32(frame, 3),
        file_size: read_u32(frame, 9),
    });

pub const LIST_RECORDINGS: Command<RecordingList> =
    Command::new(26, 26, 11, |frame| RecordingList {
        request_id: read_u32(frame, 3),
        total: read_u16(frame, 7),
        index: read_u16(frame, 9),
        entries: frame[11..]
            .as_chunks::<10>()
            .0
            .iter()
            .map(|part| RecordingEntry {
                session_id: read_u32(part, 0),
                size: read_u32(part, 4),
            })
            .collect(),
    });

fn file_status(frame: &[u8]) -> FileStatus {
    FileStatus {
        session_id: read_u32(frame, 3),
        status: frame[7],
    }
}

pub const START_TRANSFER: Command<FileStatus> = Command::new(28, 28, 8, file_status);
pub const STOP_TRANSFER: Command<()> = Command::new(29, 30, 3, |_| ());
pub const DELETE_RECORDING: Command<FileStatus> = Command::new(30, 31, 8, file_status);

pub const SET_USB_DISK: Command<bool> = Command::new(103, 103, 4, |frame| frame[3] == 0);

fn device_name(frame: &[u8]) -> String {
    let bytes = &frame[3..];
    let bytes = bytes.split(|&byte| byte == 0).next().unwrap_or_default();
    let complete = match std::str::from_utf8(bytes) {
        Err(error) if error.error_len().is_none() => &bytes[..error.valid_up_to()],
        _ => bytes,
    };
    String::from_utf8_lossy(complete).into_owned()
}

pub const SET_DEVICE_NAME: Command<String> = Command::new(107, 108, 3, device_name);
pub const GET_DEVICE_NAME: Command<String> = Command::new(108, 108, 3, device_name);

pub fn handshake_payload(account_id: &str) -> Vec<u8> {
    let mut out = vec![2, 0, 0];
    // The firmware's account field uses the original client's 32 UTF-16 unit limit.
    let units = account_id
        .encode_utf16()
        .chain(std::iter::repeat(u16::from(b'0')))
        .take(32);
    out.extend(char::decode_utf16(units).map(|character| match character {
        Ok(character) if character.is_ascii() => character as u8,
        _ => b'?',
    }));
    out
}

pub fn sync_time_payload(epoch_seconds: u32, timezone_minutes: i16) -> [u8; 6] {
    let mut out = [0; 6];
    out[..4].copy_from_slice(&epoch_seconds.to_le_bytes());
    out[4] = (timezone_minutes / 60) as u8;
    out[5] = (timezone_minutes % 60) as u8;
    out
}

pub fn read_setting_payload(setting: u16) -> [u8; 3] {
    let [first, second] = setting.to_le_bytes();
    [1, first, second]
}

pub fn write_setting_payload(setting: u16, value: u32) -> [u8; 7] {
    let [first, second] = setting.to_le_bytes();
    let [a, b, c, d] = value.to_le_bytes();
    [2, first, second, a, b, c, d]
}

pub const START_STOP_RECORDING_PAYLOAD: [u8; 2] = [1, 0];

pub fn pause_resume_recording_payload(session_id: u32) -> [u8; 5] {
    let [a, b, c, d] = session_id.to_le_bytes();
    [a, b, c, d, 0]
}

pub fn list_recordings_payload(request_id: u32) -> [u8; 9] {
    let mut out = [0; 9];
    out[..4].copy_from_slice(&request_id.to_le_bytes());
    out
}

pub fn start_transfer_payload(session_id: u32, start: u32, end: u32) -> [u8; 12] {
    let mut out = [0; 12];
    out[..4].copy_from_slice(&session_id.to_le_bytes());
    out[4..8].copy_from_slice(&start.to_le_bytes());
    out[8..].copy_from_slice(&end.to_le_bytes());
    out
}

pub fn set_usb_disk_payload(on: bool) -> [u8; 1] {
    [u8::from(!on)]
}

pub fn set_device_name_payload(name: &str) -> Result<[u8; MAX_DEVICE_NAME_BYTES + 1], Error> {
    if name.len() > MAX_DEVICE_NAME_BYTES {
        return Err(Error::InvalidInput(format!(
            "The name exceeds {MAX_DEVICE_NAME_BYTES} bytes"
        )));
    }
    let mut out = [0; MAX_DEVICE_NAME_BYTES + 1];
    out[..name.len()].copy_from_slice(name.as_bytes());
    Ok(out)
}

pub fn encode_frame(command: u16, payload: &[u8]) -> Result<Vec<u8>, Error> {
    if payload.len() > MAX_FRAME_SIZE - FRAME_HEADER_SIZE {
        return Err(Error::InvalidInput(format!(
            "The command frame exceeds {MAX_FRAME_SIZE} bytes"
        )));
    }
    let mut frame = Vec::with_capacity(FRAME_HEADER_SIZE + payload.len());
    frame.push(COMMAND_FRAME);
    frame.extend_from_slice(&command.to_le_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

pub fn command_of(frame: &[u8]) -> Option<u16> {
    match frame {
        [COMMAND_FRAME, low, high, ..] => Some(u16::from_le_bytes([*low, *high])),
        _ => None,
    }
}

pub fn payload_of(frame: &[u8]) -> &[u8] {
    frame.get(FRAME_HEADER_SIZE..).unwrap_or_default()
}

pub fn features_answer() -> [u8; 5] {
    let [low, high] = FEATURES.to_le_bytes();
    [COMMAND_FRAME, low, high, 0xff, 8]
}

pub fn event_answer(event: &[u8]) -> Option<[u8; 7]> {
    if command_of(event) != Some(EVENT) || event.get(7) != Some(&1) {
        return None;
    }
    event[..7].try_into().ok()
}

pub fn parse_file_packet(frame: &[u8]) -> Option<FilePacket> {
    if command_of(frame) == Some(TRANSFER_DONE) {
        return (frame.len() >= 7).then(|| FilePacket::Done {
            session_id: read_u32(frame, 3),
        });
    }
    if frame.len() < 10 || frame[0] != FILE_FRAME {
        return None;
    }
    let data = frame.get(10..10 + usize::from(frame[9]))?;
    let offset = read_u32(frame, 5);
    if offset == u32::MAX {
        return match data {
            [status] => Some(FilePacket::End {
                is_complete: *status == 1,
            }),
            _ => None,
        };
    }
    Some(FilePacket::Data(RecordingChunk {
        session_id: read_u32(frame, 1),
        offset,
        data: data.to_vec(),
    }))
}

pub fn encode_file_packet(packet: &FilePacket) -> Result<Vec<u8>, Error> {
    match packet {
        FilePacket::Data(chunk) => {
            let length = u8::try_from(chunk.data.len()).map_err(|_| {
                Error::InvalidInput("A file packet cannot contain more than 255 data bytes".into())
            })?;
            if chunk.offset == u32::MAX {
                return Err(Error::InvalidInput(
                    "The file offset is reserved for the end marker".into(),
                ));
            }
            let mut frame = Vec::with_capacity(10 + usize::from(length));
            frame.push(FILE_FRAME);
            frame.extend_from_slice(&chunk.session_id.to_le_bytes());
            frame.extend_from_slice(&chunk.offset.to_le_bytes());
            frame.push(length);
            frame.extend_from_slice(&chunk.data);
            Ok(frame)
        }
        FilePacket::End { is_complete } => {
            let status = if *is_complete { 1 } else { 2 };
            Ok(vec![FILE_FRAME, 0, 0, 0, 0, 255, 255, 255, 255, 1, status])
        }
        FilePacket::Done { session_id } => {
            let mut payload = [0xff; 6];
            payload[..4].copy_from_slice(&session_id.to_le_bytes());
            encode_frame(TRANSFER_DONE, &payload)
        }
    }
}
