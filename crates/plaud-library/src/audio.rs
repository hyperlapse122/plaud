use std::borrow::Cow;

use chacha20::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use chacha20::ChaCha20;
use rsa::pkcs1::{DecodeRsaPrivateKey, DecodeRsaPublicKey};
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use rsa::{traits::PublicKeyParts, PrivateKey, PublicKey};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::ogg::{playback, playback_prefix, LiveOgg, OggError, Playback};

pub const AUDIO_MAGIC: &[u8; 8] = b"PLAUD.AI";
pub const AUDIO_HEADER_SIZE: usize = 512;
const KEY_ERROR: &str = "The private key does not open this recording";

#[derive(Clone, PartialEq, Eq)]
pub struct AudioHeader {
    pub version: u16,
    pub crc_matches: bool,
    pub user_id: String,
    pub counter: u32,
    pub nonce: [u8; 12],
    pub segment_size: u32,
    pub key_cipher: [u8; 256],
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum AudioProblem {
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Damaged(String),
}

pub fn is_encrypted_audio(file: &[u8]) -> bool {
    file.len() >= AUDIO_HEADER_SIZE && file.starts_with(AUDIO_MAGIC)
}

pub fn parse_audio_header(file: &[u8]) -> Result<AudioHeader, AudioProblem> {
    if !is_encrypted_audio(file) {
        return Err(AudioProblem::Unsupported(
            "Expected an encrypted recording".into(),
        ));
    }
    let header_size = u16::from_le_bytes([file[10], file[11]]);
    if usize::from(header_size) != AUDIO_HEADER_SIZE {
        return Err(AudioProblem::Damaged(format!(
            "Unsupported recording header size {header_size}"
        )));
    }
    let user = &file[0x10..0x30];
    let user = &user[..user
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(user.len())];
    Ok(AudioHeader {
        version: u16::from_le_bytes([file[8], file[9]]),
        crc_matches: le_u32(&file[0x0c..]) == u32::from(crc16(&file[0x10..AUDIO_HEADER_SIZE])),
        user_id: String::from_utf8_lossy(user).into_owned(),
        counter: le_u32(&file[0x80..]),
        nonce: file[0x84..0x90].try_into().unwrap(),
        segment_size: le_u32(&file[0x90..]),
        key_cipher: file[0x100..AUDIO_HEADER_SIZE].try_into().unwrap(),
    })
}

pub(crate) fn le_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0xffffu16;
    for &byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn checked_header(file: &[u8]) -> Result<AudioHeader, AudioProblem> {
    let header = parse_audio_header(file)?;
    if !header.crc_matches {
        return Err(AudioProblem::Damaged(
            "The recording header checksum does not match".into(),
        ));
    }
    Ok(header)
}

pub(crate) fn check_recording_header(file: &[u8]) -> Result<(), AudioProblem> {
    if file.starts_with(AUDIO_MAGIC) {
        if file.len() < AUDIO_HEADER_SIZE {
            return Err(AudioProblem::Damaged(
                "The recording header is incomplete".into(),
            ));
        }
        checked_header(file)?;
    }
    Ok(())
}

struct RecordingCipher {
    cipher: ChaCha20,
    start: u64,
    segment_size: usize,
    position: usize,
}

impl RecordingCipher {
    fn new(key: &[u8; 32], nonce: &[u8; 12], counter: u32, segment_size: u32) -> Self {
        Self {
            cipher: ChaCha20::new_from_slices(key, nonce)
                .expect("Fixed-size ChaCha20 key and nonce"),
            start: u64::from(counter) * 64,
            segment_size: segment_size as usize,
            position: 0,
        }
    }

    fn open(file: &[u8], private_key_der: &[u8]) -> Result<Self, AudioProblem> {
        let header = checked_header(file)?;
        let key_error = || AudioProblem::Unsupported(KEY_ERROR.into());
        let private_key = PrivateKey::from_pkcs8_der(private_key_der)
            .or_else(|_| PrivateKey::from_pkcs1_der(private_key_der))
            .map_err(|_| key_error())?;
        if private_key.size() != header.key_cipher.len() {
            return Err(key_error());
        }
        let key = Zeroizing::new(
            private_key
                .pkcs1v15_decrypt(&header.key_cipher)
                .map_err(|_| key_error())?,
        );
        let key = key.as_slice().try_into().map_err(|_| key_error())?;
        Ok(Self::new(
            key,
            &header.nonce,
            header.counter,
            header.segment_size,
        ))
    }

    fn apply(&mut self, mut data: &mut [u8]) -> Result<(), AudioProblem> {
        while !data.is_empty() {
            let length = if self.segment_size == 0 {
                data.len()
            } else {
                data.len().min(self.segment_size - self.position)
            };
            let (part, rest) = data.split_at_mut(length);
            let seek = if self.position == 0 {
                self.cipher.try_seek(self.start)
            } else {
                Ok(())
            };
            seek.and_then(|()| self.cipher.try_apply_keystream(part))
                .map_err(|_| {
                    AudioProblem::Damaged("The recording exceeds the cipher counter range".into())
                })?;
            self.position += length;
            if self.position == self.segment_size {
                self.position = 0;
            }
            data = rest;
        }
        Ok(())
    }
}

pub fn apply_audio_cipher(file: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, AudioProblem> {
    let header = parse_audio_header(file)?;
    let mut body = file[AUDIO_HEADER_SIZE..].to_vec();
    RecordingCipher::new(key, &header.nonce, header.counter, header.segment_size)
        .apply(&mut body)?;
    Ok(body)
}

pub fn decrypt_audio(file: &[u8], private_key_der: &[u8]) -> Result<Vec<u8>, AudioProblem> {
    let mut cipher = RecordingCipher::open(file, private_key_der)?;
    let mut body = file[AUDIO_HEADER_SIZE..].to_vec();
    cipher.apply(&mut body)?;
    Ok(body)
}

fn open_original<'a>(
    file: &'a [u8],
    private_key_der: &[u8],
) -> Result<Cow<'a, [u8]>, AudioProblem> {
    if file.starts_with(AUDIO_MAGIC) {
        if file.len() < AUDIO_HEADER_SIZE {
            return Err(AudioProblem::Damaged(
                "The recording header is incomplete".into(),
            ));
        }
        return decrypt_audio(file, private_key_der).map(Cow::Owned);
    }
    Ok(Cow::Borrowed(file))
}

pub(crate) fn open_playback<'a>(
    file: &'a [u8],
    private_key_der: &[u8],
) -> Result<(Cow<'a, [u8]>, Playback), AudioProblem> {
    let original = open_original(file, private_key_der)?;
    let playable = playback(&original).map_err(|e| AudioProblem::Damaged(e.to_string()))?;
    Ok((original, playable))
}

pub fn audio_problem(file: &[u8], private_key_der: &[u8]) -> Option<AudioProblem> {
    open_playback(file, private_key_der).err()
}

/// Builds a playable snapshot of the complete Ogg pages in a cumulative file prefix.
pub fn playable_prefix(
    downloaded: &[u8],
    private_key_der: &[u8],
) -> Result<Option<Vec<u8>>, AudioProblem> {
    if AUDIO_MAGIC.starts_with(downloaded)
        || (downloaded.starts_with(AUDIO_MAGIC) && downloaded.len() < AUDIO_HEADER_SIZE)
    {
        return Ok(None);
    }
    let original = open_original(downloaded, private_key_der)?;
    playback_prefix(&original).map_err(|e| AudioProblem::Damaged(e.to_string()))
}

enum LiveInput {
    Header {
        bytes: Vec<u8>,
        private_key_der: Zeroizing<Vec<u8>>,
    },
    Plain,
    Encrypted(Box<RecordingCipher>),
    Failed(AudioProblem),
}

/// Decodes contiguous chunks of one live Plaud recording into standalone Ogg Opus files.
pub struct LiveDecoder {
    offset: u32,
    input: LiveInput,
    ogg: LiveOgg,
}

impl LiveDecoder {
    /// Starts at byte zero. The private key is used only for encrypted recordings.
    pub fn new(private_key_der: &[u8]) -> Self {
        Self {
            offset: 0,
            input: LiveInput::Header {
                bytes: Vec::new(),
                private_key_der: Zeroizing::new(private_key_der.to_vec()),
            },
            ogg: LiveOgg::default(),
        }
    }

    /// Returns each batch once, in order, as soon as its source page is complete.
    /// Empty or noncontiguous input can be retried at the expected offset. A format or
    /// decryption error ends decoding and discards the batches from this call.
    pub fn push(&mut self, offset: u32, data: &[u8]) -> Result<Vec<Vec<u8>>, AudioProblem> {
        if let LiveInput::Failed(problem) = &self.input {
            return Err(problem.clone());
        }
        if offset != self.offset || data.is_empty() {
            return Err(AudioProblem::Damaged("Noncontiguous recording data".into()));
        }
        let next = u32::try_from(data.len())
            .ok()
            .and_then(|length| offset.checked_add(length))
            .ok_or_else(|| {
                AudioProblem::Damaged("The recording exceeds the offset range".into())
            })?;

        let mut batches = Vec::new();
        if let Err(problem) = self.decode(data, &mut batches) {
            self.input = LiveInput::Failed(problem.clone());
            return Err(problem);
        }
        self.offset = next;
        Ok(batches)
    }

    fn decode(&mut self, mut data: &[u8], batches: &mut Vec<Vec<u8>>) -> Result<(), AudioProblem> {
        while let LiveInput::Header {
            bytes,
            private_key_der,
        } = &mut self.input
        {
            let target = if bytes.len() < AUDIO_MAGIC.len() {
                AUDIO_MAGIC.len()
            } else {
                AUDIO_HEADER_SIZE
            };
            if !fill_buffer(bytes, &mut data, target) {
                return Ok(());
            }
            if bytes.starts_with(b"OggS") {
                self.ogg.push(bytes, batches).map_err(live_ogg_problem)?;
                self.input = LiveInput::Plain;
            } else if !bytes.starts_with(AUDIO_MAGIC) {
                return Err(AudioProblem::Unsupported("Unsupported audio header".into()));
            } else if bytes.len() == AUDIO_HEADER_SIZE {
                let cipher = RecordingCipher::open(bytes, private_key_der)?;
                self.input = LiveInput::Encrypted(Box::new(cipher));
            }
        }
        if let LiveInput::Encrypted(cipher) = &mut self.input {
            let mut scratch = [0; 8192];
            for chunk in data.chunks(scratch.len()) {
                let plaintext = &mut scratch[..chunk.len()];
                plaintext.copy_from_slice(chunk);
                cipher.apply(plaintext)?;
                self.ogg
                    .push(plaintext, batches)
                    .map_err(live_ogg_problem)?;
            }
        } else {
            self.ogg.push(data, batches).map_err(live_ogg_problem)?;
        }
        Ok(())
    }
}

fn live_ogg_problem(error: OggError) -> AudioProblem {
    AudioProblem::Damaged(error.to_string())
}

pub(crate) fn fill_buffer(buffer: &mut Vec<u8>, input: &mut &[u8], target: usize) -> bool {
    let length = target.saturating_sub(buffer.len()).min(input.len());
    let (part, rest) = input.split_at(length);
    buffer.extend_from_slice(part);
    *input = rest;
    buffer.len() >= target
}

/// Reuses one simulated recording's header when more audio arrives.
pub struct SimulatedRecordingSeal {
    header: [u8; AUDIO_HEADER_SIZE],
    key: Zeroizing<[u8; 32]>,
    nonce: [u8; 12],
}

impl SimulatedRecordingSeal {
    pub fn new(account_id: &str, public_key_der: &[u8]) -> Result<Self, String> {
        let public_key = PublicKey::from_public_key_der(public_key_der)
            .or_else(|_| PublicKey::from_pkcs1_der(public_key_der))
            .map_err(|_| "Expected an RSA public key in DER format".to_owned())?;
        if public_key.size() != 256 {
            return Err("The recording format requires a 2048-bit RSA key".into());
        }
        let mut key = Zeroizing::new([0; 32]);
        let mut nonce = [0; 12];
        let random_error = |_| "Could not generate a simulated recording key".to_owned();
        getrandom::fill(&mut *key).map_err(random_error)?;
        getrandom::fill(&mut nonce).map_err(random_error)?;
        let wrapped = public_key
            .pkcs1v15_encrypt(&key[..])
            .map_err(|_| "Could not wrap the simulated recording key".to_owned())?;
        let mut header = [0; AUDIO_HEADER_SIZE];
        header[..8].copy_from_slice(AUDIO_MAGIC);
        header[8..10].copy_from_slice(&1u16.to_le_bytes());
        header[10..12].copy_from_slice(&(AUDIO_HEADER_SIZE as u16).to_le_bytes());
        let account_end = account_id.floor_char_boundary(32.min(account_id.len()));
        header[0x10..0x10 + account_end].copy_from_slice(&account_id.as_bytes()[..account_end]);
        header[0x30..0x36].copy_from_slice(&[1, 0, 1, 0, 1, 0]);
        header[0x84..0x90].copy_from_slice(&nonce);
        header[0x100..].copy_from_slice(&wrapped);
        let checksum = u32::from(crc16(&header[0x10..])).to_le_bytes();
        header[0x0c..0x10].copy_from_slice(&checksum);
        Ok(Self { header, key, nonce })
    }

    pub fn seal(&self, ogg: &[u8]) -> Vec<u8> {
        let mut file = Vec::with_capacity(self.header.len() + ogg.len());
        file.extend_from_slice(&self.header);
        file.extend_from_slice(ogg);
        RecordingCipher::new(&self.key, &self.nonce, 0, 0)
            .apply(&mut file[AUDIO_HEADER_SIZE..])
            .expect("Simulated audio must fit within the ChaCha20 stream");
        file
    }
}

pub fn seal_simulated(
    ogg: &[u8],
    account_id: &str,
    public_key_der: &[u8],
) -> Result<Vec<u8>, String> {
    Ok(SimulatedRecordingSeal::new(account_id, public_key_der)?.seal(ogg))
}
