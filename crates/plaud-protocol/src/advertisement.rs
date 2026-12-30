use std::fmt::Write;

use crate::{read_u16, read_u24, Error};

const COMPANY_ID: u16 = 0x005d;
const ADVERTISEMENT_SIZE: usize = 25;

#[derive(Clone, Eq, PartialEq)]
pub struct NoteProAdvertisement {
    /// The serial identifies the device to the Plaud account service. Keep it out of logs.
    pub serial: String,
    pub project_code: u16,
    pub version_code: u32,
    pub protocol_version: u16,
    pub bound: Option<bool>,
}

/// Reads manufacturer data that begins with the two-byte company identifier.
pub fn read_note_pro_advertisement(data: &[u8]) -> Option<NoteProAdvertisement> {
    if data.len() != ADVERTISEMENT_SIZE
        || read_u16(data, 0) != COMPANY_ID
        || data[2] != 2
        || data[5..7] != [4, b'V']
        || data[10] != 8
    {
        return None;
    }
    let project_code = read_u16(data, 3);
    if !matches!(project_code, 881 | 883) {
        return None;
    }
    let mut serial = String::with_capacity(16);
    for byte in &data[11..19] {
        write!(serial, "{byte:02X}").expect("formatting a String succeeds");
    }
    Some(NoteProAdvertisement {
        serial,
        project_code,
        version_code: read_u24(data, 7),
        protocol_version: read_u16(data, 20),
        bound: match data[23..25] {
            [1, flag @ (0 | 1)] => Some(flag == 1),
            _ => None,
        },
    })
}

/// Builds the manufacturer data for a Note Pro advertisement.
pub fn encode_note_pro_advertisement(
    device: &NoteProAdvertisement,
) -> Result<[u8; ADVERTISEMENT_SIZE], Error> {
    if device.serial.len() != 16
        || !device
            .serial
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'A'..=b'F'))
    {
        return Err(Error::InvalidInput(
            "A serial number has 16 hexadecimal digits".into(),
        ));
    }
    if device.version_code > 0xff_ffff {
        return Err(Error::InvalidInput(
            "The firmware version exceeds three bytes".into(),
        ));
    }
    let mut data = [0; ADVERTISEMENT_SIZE];
    data[..2].copy_from_slice(&COMPANY_ID.to_le_bytes());
    data[2] = 2;
    data[3..5].copy_from_slice(&device.project_code.to_le_bytes());
    data[5..7].copy_from_slice(&[4, b'V']);
    data[7..10].copy_from_slice(&device.version_code.to_le_bytes()[..3]);
    data[10] = 8;
    for (index, byte) in data[11..19].iter_mut().enumerate() {
        let pair = &device.serial[index * 2..][..2];
        *byte = u8::from_str_radix(pair, 16).expect("validated digits");
    }
    data[19] = 0x44;
    data[20..22].copy_from_slice(&device.protocol_version.to_le_bytes());
    data[22] = 4;
    if let Some(bound) = device.bound {
        data[23] = 1;
        data[24] = u8::from(bound);
    }
    Ok(data)
}
