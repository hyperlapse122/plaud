use thiserror::Error;

use crate::audio::{fill_buffer, le_u32};

const PAGE_HEADER: usize = 27;
const CRC_OFFSET: usize = 22;
const OPUS_CLOCK: u64 = 48_000;
const PACKETS_PER_PAGE: usize = 50;
const SAMPLES_PER_PACKET: u64 = OPUS_CLOCK / 50;
const CONTINUED: u8 = 1;
const BOS: u8 = 2;
const EOS: u8 = 4;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum OggError {
    #[error("The audio is empty")]
    Empty,
    #[error("The audio is damaged: incomplete Ogg page at byte {0}")]
    IncompletePage(usize),
    #[error("The audio is damaged: invalid Ogg page at byte {0}")]
    InvalidPage(usize),
    #[error("The audio is damaged: wrong checksum at byte {0}")]
    Checksum(usize),
    #[error("The audio has no Opus identification header")]
    MissingOpus,
    #[error("The audio is damaged: invalid Opus headers or packet framing")]
    InvalidOpus,
    #[error("The audio has no complete Opus frames")]
    NoFrames,
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < table.len() {
        let mut value = (index as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 0x8000_0000 != 0 {
                (value << 1) ^ 0x04c1_1db7
            } else {
                value << 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

const CRC_TABLE: [u32; 256] = crc_table();

fn page_crc(page: &[u8]) -> u32 {
    page.iter().enumerate().fold(0u32, |crc, (index, &byte)| {
        let byte = if (CRC_OFFSET..CRC_OFFSET + 4).contains(&index) {
            0
        } else {
            byte
        };
        (crc << 8) ^ CRC_TABLE[((crc >> 24) as u8 ^ byte) as usize]
    })
}

struct Page<'a> {
    bytes: &'a [u8],
    lacing: &'a [u8],
    payload: &'a [u8],
    serial: u32,
    flags: u8,
    granule: u64,
}

impl<'a> Page<'a> {
    fn read(data: &'a [u8], offset: usize) -> Result<Self, OggError> {
        Self::parse(&data[offset..], offset)
    }

    fn lacing_end(input: &[u8], offset: usize) -> Result<usize, OggError> {
        if input.len() < PAGE_HEADER {
            return Err(OggError::IncompletePage(offset));
        }
        if !input.starts_with(b"OggS\0") || input[5] & !(CONTINUED | BOS | EOS) != 0 {
            return Err(OggError::InvalidPage(offset));
        }
        Ok(PAGE_HEADER + usize::from(input[26]))
    }

    fn payload_len(lacing: &[u8]) -> usize {
        lacing.iter().map(|&size| usize::from(size)).sum()
    }

    fn parse(input: &'a [u8], offset: usize) -> Result<Self, OggError> {
        let body_start = Self::lacing_end(input, offset)?;
        let lacing = input
            .get(PAGE_HEADER..body_start)
            .ok_or(OggError::IncompletePage(offset))?;
        let bytes = input
            .get(..body_start + Self::payload_len(lacing))
            .ok_or(OggError::IncompletePage(offset))?;
        if le_u32(&bytes[CRC_OFFSET..]) != page_crc(bytes) {
            return Err(OggError::Checksum(offset));
        }
        Ok(Self {
            bytes,
            lacing,
            payload: &bytes[body_start..],
            serial: le_u32(&bytes[14..]),
            flags: bytes[5],
            granule: u64::from_le_bytes(bytes[6..14].try_into().unwrap()),
        })
    }
}

pub fn check_ogg(file: &[u8]) -> Result<(), OggError> {
    if file.is_empty() {
        return Err(OggError::Empty);
    }
    let mut offset = 0;
    while offset < file.len() {
        offset += Page::read(file, offset)?.bytes.len();
    }
    Ok(())
}

fn valid_head(packet: &[u8]) -> bool {
    if !packet.starts_with(b"OpusHead")
        || packet.len() < 19
        || packet[8] == 0
        || packet[8] > 15
        || packet[9] == 0
    {
        return false;
    }
    let channels = usize::from(packet[9]);
    if packet[18] == 0 {
        return channels <= 2;
    }
    if packet.len() < 21 + channels || packet[19] == 0 || packet[20] > packet[19] {
        return false;
    }
    let streams = u16::from(packet[19]) + u16::from(packet[20]);
    streams <= 255
        && packet[21..21 + channels]
            .iter()
            .all(|&index| index == 255 || u16::from(index) < streams)
}

fn valid_tags(packet: &[u8]) -> bool {
    if !packet.starts_with(b"OpusTags") {
        return false;
    }
    fn take_u32(packet: &mut &[u8]) -> Option<usize> {
        let count = le_u32(packet.get(..4)?) as usize;
        *packet = &packet[4..];
        Some(count)
    }
    fn read_tags(packet: &[u8]) -> Option<()> {
        let mut rest = &packet[8..];
        let vendor = take_u32(&mut rest)?;
        rest = rest.get(vendor..)?;
        let comments = take_u32(&mut rest)?;
        if comments > rest.len() / 4 {
            return None;
        }
        for _ in 0..comments {
            let length = take_u32(&mut rest)?;
            rest = rest.get(length..)?;
        }
        Some(())
    }
    read_tags(packet).is_some()
}

#[derive(Default)]
struct OpusPackets {
    count: usize,
    pending: Vec<u8>,
}

impl OpusPackets {
    fn accept(&mut self, page: &Page<'_>, mut on_frame: impl FnMut(&[u8])) -> Result<(), OggError> {
        if (page.flags & CONTINUED != 0) == self.pending.is_empty() {
            return Err(OggError::InvalidOpus);
        }
        let mut start = 0;
        for &length in page.lacing {
            let end = start + usize::from(length);
            if self.pending.len() + usize::from(length) > 65_536 {
                return Err(OggError::InvalidOpus);
            }
            self.pending.extend_from_slice(&page.payload[start..end]);
            start = end;
            if length == 255 {
                continue;
            }
            let valid = match self.count {
                0 => valid_head(&self.pending),
                1 => valid_tags(&self.pending),
                _ => !self.pending.is_empty(),
            };
            if !valid {
                return Err(OggError::InvalidOpus);
            }
            if self.count >= 2 {
                on_frame(&self.pending);
            }
            self.pending.clear();
            self.count += 1;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct LiveOgg {
    page: Vec<u8>,
    page_len: Option<usize>,
    offset: usize,
    serial: Option<u32>,
    packets: OpusPackets,
}

impl LiveOgg {
    pub(crate) fn push(
        &mut self,
        mut input: &[u8],
        batches: &mut Vec<Vec<u8>>,
    ) -> Result<(), OggError> {
        while !input.is_empty() {
            let length = if let Some(length) = self.page_len {
                length
            } else {
                if !fill_buffer(&mut self.page, &mut input, PAGE_HEADER) {
                    break;
                }
                let lacing_end = Page::lacing_end(&self.page, self.offset)?;
                if !fill_buffer(&mut self.page, &mut input, lacing_end) {
                    break;
                }
                let length = lacing_end + Page::payload_len(&self.page[PAGE_HEADER..]);
                self.page_len = Some(length);
                length
            };
            if !fill_buffer(&mut self.page, &mut input, length) {
                break;
            }

            let page = Page::parse(&self.page, self.offset)?;
            if *self.serial.get_or_insert(page.serial) == page.serial {
                let mut frames = Vec::new();
                self.packets
                    .accept(&page, |frame| frames.push(frame.to_vec()))?;
                if !frames.is_empty() {
                    batches.push(encode_ogg_opus(&frames, 16_000)?);
                }
            }
            self.offset += length;
            self.page.clear();
            self.page_len = None;
        }
        Ok(())
    }
}

pub(crate) struct Playback {
    pub(crate) bytes: Vec<u8>,
    pub(crate) seconds: f64,
}

fn collect_playback(file: &[u8], prefix: bool) -> Result<Option<Playback>, OggError> {
    if !prefix && file.is_empty() {
        return Err(OggError::Empty);
    }
    let mut packets = OpusPackets::default();
    let mut serial = None;
    let mut granule = 0;
    let mut offset = 0;
    let mut audio = Vec::new();
    let mut playable_len = 0;
    let mut last_page = 0;
    while offset < file.len() {
        let page = match Page::read(file, offset) {
            Err(OggError::IncompletePage(_)) if prefix => break,
            result => result?,
        };
        offset += page.bytes.len();
        if serial.is_none() && page.flags & BOS != 0 && page.payload.starts_with(b"OpusHead") {
            serial = Some(page.serial);
        }
        if serial != Some(page.serial) {
            continue;
        }
        packets.accept(&page, |_| {})?;
        let page_start = audio.len();
        audio.extend_from_slice(page.bytes);
        if page.granule != u64::MAX {
            granule = granule.max(page.granule);
        }
        if packets.count > 2 && packets.pending.is_empty() && granule > 0 {
            playable_len = audio.len();
            last_page = page_start;
        }
    }
    if !prefix {
        if serial.is_none() {
            return Err(OggError::MissingOpus);
        }
        if !packets.pending.is_empty() || packets.count < 2 {
            return Err(OggError::InvalidOpus);
        }
        if playable_len == 0 {
            return Err(OggError::NoFrames);
        }
    } else if playable_len > 0 {
        audio.truncate(playable_len);
        let tail = &mut audio[last_page..];
        tail[5] |= EOS;
        let checksum = page_crc(tail);
        tail[CRC_OFFSET..CRC_OFFSET + 4].copy_from_slice(&checksum.to_le_bytes());
    }
    Ok((playable_len > 0).then_some(Playback {
        bytes: audio,
        seconds: granule as f64 / OPUS_CLOCK as f64,
    }))
}

pub(crate) fn playback(file: &[u8]) -> Result<Playback, OggError> {
    collect_playback(file, false)?.ok_or(OggError::NoFrames)
}

pub(crate) fn playback_prefix(file: &[u8]) -> Result<Option<Vec<u8>>, OggError> {
    Ok(collect_playback(file, true)?.map(|playable| playable.bytes))
}

pub fn playback_ogg(file: &[u8]) -> Result<Vec<u8>, OggError> {
    Ok(playback(file)?.bytes)
}

pub fn ogg_duration_seconds(file: &[u8]) -> Result<f64, OggError> {
    Ok(playback(file)?.seconds)
}

struct OggWriter {
    bytes: Vec<u8>,
    sequence: u32,
}

impl OggWriter {
    fn new(input_sample_rate: u32) -> Self {
        let mut writer = Self {
            bytes: Vec::new(),
            sequence: 0,
        };
        let mut head = [0; 19];
        head[..8].copy_from_slice(b"OpusHead");
        head[8] = 1;
        head[9] = 1;
        head[12..16].copy_from_slice(&input_sample_rate.to_le_bytes());
        writer.page(&[head.as_slice()], BOS, 0);
        writer.page(&[b"OpusTags\x09\0\0\0plaud-sdk\0\0\0\0".as_slice()], 0, 0);
        writer
    }

    fn page(&mut self, packets: &[impl AsRef<[u8]>], flags: u8, granule: u64) {
        let start = self.bytes.len();
        let lacing_count: usize = packets
            .iter()
            .map(|packet| packet.as_ref().len() / 255 + 1)
            .sum();
        self.bytes.extend_from_slice(b"OggS\0");
        self.bytes.push(flags);
        self.bytes.extend_from_slice(&granule.to_le_bytes());
        self.bytes.extend_from_slice(&1001u32.to_le_bytes());
        self.bytes.extend_from_slice(&self.sequence.to_le_bytes());
        self.sequence += 1;
        self.bytes.extend_from_slice(&[0; 4]);
        self.bytes.push(lacing_count as u8);
        for packet in packets {
            let size = packet.as_ref().len();
            self.bytes.resize(self.bytes.len() + size / 255, 255);
            self.bytes.push((size % 255) as u8);
        }
        for packet in packets {
            self.bytes.extend_from_slice(packet.as_ref());
        }
        let checksum = page_crc(&self.bytes[start..]);
        self.bytes[start + CRC_OFFSET..start + CRC_OFFSET + 4]
            .copy_from_slice(&checksum.to_le_bytes());
    }
}

/// Encapsulates mono Opus packets of 20 ms, with up to 50 packets per Ogg page.
pub fn encode_ogg_opus(
    packets: &[impl AsRef<[u8]>],
    input_sample_rate: u32,
) -> Result<Vec<u8>, OggError> {
    if packets.is_empty() {
        return Err(OggError::NoFrames);
    }
    let mut writer = OggWriter::new(input_sample_rate);
    let mut start = 0;
    let mut laces = 0;
    for (index, packet) in packets.iter().enumerate() {
        let size = packet.as_ref().len();
        let count = size / 255 + 1;
        if size == 0 || count > 255 {
            return Err(OggError::InvalidOpus);
        }
        if laces + count > 255 || index - start == PACKETS_PER_PAGE {
            writer.page(&packets[start..index], 0, index as u64 * SAMPLES_PER_PACKET);
            start = index;
            laces = 0;
        }
        laces += count;
    }
    writer.page(
        &packets[start..],
        EOS,
        packets.len() as u64 * SAMPLES_PER_PACKET,
    );
    Ok(writer.bytes)
}

/// Generates at least one 20 ms packet of mono Opus silence.
pub fn synthetic_ogg(seconds: u32) -> Vec<u8> {
    synthetic_ogg_packets(seconds.saturating_mul(50))
}

/// Generates mono Opus silence with one constant-size packet per 20 ms.
pub fn synthetic_ogg_packets(packets: u32) -> Vec<u8> {
    const SILENCE: [u8; 30] = {
        let mut packet = [0; 30];
        // Opus code 3, one frame, with 25 bytes of padding.
        packet[0] = 0xfb;
        packet[1] = 0x41;
        packet[2] = 25;
        packet[3] = 0xff;
        packet[4] = 0xfe;
        packet
    };
    let page = [SILENCE; PACKETS_PER_PAGE];
    let mut writer = OggWriter::new(16_000);
    let mut remaining = packets.max(1) as usize;
    let mut granule = 0;
    while remaining > 0 {
        let count = remaining.min(PACKETS_PER_PAGE);
        remaining -= count;
        granule += count as u64 * SAMPLES_PER_PACKET;
        writer.page(
            &page[..count],
            if remaining == 0 { EOS } else { 0 },
            granule,
        );
    }
    writer.bytes
}
