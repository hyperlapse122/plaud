#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod advertisement;
pub mod commands;
pub mod key_exchange;
mod session;
mod stream;

use std::fmt;

pub use advertisement::{
    encode_note_pro_advertisement, read_note_pro_advertisement, NoteProAdvertisement,
};
pub use commands::{
    BatteryInfo, DeviceState, HandshakeInfo, RecordingChunk, RecordingEntry, RecordingStatus,
    SettingValue, StoppedRecording, StorageInfo,
};
pub use key_exchange::Credentials;
pub use session::{Session, SessionOptions, Transport};
pub use stream::{LiveChunks, LiveRecording, RecordingTransfer};

pub const PROTOCOL_VERSION: u16 = 20;
pub const GATT_SERVICE_UUID: &str = "00001910-0000-1000-8000-00805f9b34fb";
pub const GATT_NOTIFY_UUID: &str = "00002bb0-0000-1000-8000-00805f9b34fb";
pub const GATT_WRITE_UUID: &str = "00002bb1-0000-1000-8000-00805f9b34fb";
pub const GATT_REQUESTED_MTU: u16 = 512;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidInput(String),
    InvalidPacket(String),
    InvalidCredentials,
    KeyExchange,
    Cipher,
    AccountRejected,
    Disconnected(String),
    Write(String),
    Timeout {
        waiting_for: String,
        timeout_ms: u32,
    },
    RecordingActive,
    TransferActive,
    TransferAborted,
    NoncontiguousRecording,
    DeviceStatus {
        operation: &'static str,
        status: u8,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(message)
            | Self::InvalidPacket(message)
            | Self::Disconnected(message)
            | Self::Write(message) => f.write_str(message),
            Self::InvalidCredentials => f.write_str("The account credentials are invalid"),
            Self::KeyExchange => f.write_str("The account key could not open the session keys"),
            Self::Cipher => f.write_str("The session packet failed authentication or sequencing"),
            Self::AccountRejected => f.write_str("The device did not accept this account"),
            Self::Timeout {
                waiting_for,
                timeout_ms,
            } => {
                write!(f, "The device sent no {waiting_for} within {timeout_ms} ms")
            }
            Self::RecordingActive => {
                f.write_str("The device is recording. Stop the recording to read the list.")
            }
            Self::TransferActive => f.write_str("A recording transfer is already active"),
            Self::TransferAborted => f.write_str("The device stopped the recording transfer"),
            Self::NoncontiguousRecording => f.write_str("The recording data is not contiguous"),
            Self::DeviceStatus { operation, status } => {
                write!(f, "The device refused to {operation} (status {status})")
            }
        }
    }
}

impl std::error::Error for Error {}

/// CRC-16/CCITT-FALSE. Use 0xffff for the first block and the previous result for later blocks.
pub fn crc16(data: &[u8], initial: u16) -> u16 {
    data.iter().fold(initial, |mut crc, &byte| {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
        crc
    })
}

fn read_u16(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(data[offset..][..2].try_into().unwrap())
}

fn read_u24(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([data[offset], data[offset + 1], data[offset + 2], 0])
}

fn read_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..][..4].try_into().unwrap())
}

fn read_u64(data: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(data[offset..][..8].try_into().unwrap())
}
