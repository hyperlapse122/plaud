//! Wire framing and authenticated encryption for the existing account handshake.

use aws_lc_rs::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305},
    encoding::{AsDer, Pkcs8V1Der},
    rsa::{
        KeyPair, Pkcs1PrivateDecryptingKey, Pkcs1PublicEncryptingKey, PrivateDecryptingKey,
        PublicEncryptingKey,
    },
};
use base64::{engine::general_purpose::STANDARD, Engine};
use zeroize::Zeroizing;

use crate::{read_u16, read_u32, Error};

pub const SIGNATURE: u16 = 0xfe10;
pub const SIGNATURE_ACCEPTED: u16 = 0xfe11;
pub const KEYS: u16 = 0xfe12;
const KEY_CHUNK_SIZE: usize = 100;
const MAX_PUBLIC_KEY_SIZE: usize = 507;
const MARKER: &[u8; 8] = b"PLAUD.AI";
const SESSION_KEYS_SIZE: usize = 56;

#[derive(Clone)]
pub struct Credentials {
    pub account_id: String,
    /// The decoded server signature for this device.
    pub signature: Vec<u8>,
    /// The account RSA public key in DER SubjectPublicKeyInfo format.
    pub public_key_der: Vec<u8>,
    /// The account RSA private key in PKCS#8 or PKCS#1 DER.
    pub private_key_der: Vec<u8>,
}

impl Credentials {
    pub fn from_pem(
        account_id: String,
        signature_base64: &str,
        public_key_pem: &str,
        private_key_pem: &str,
    ) -> Result<Self, Error> {
        let private_key_der = match pem_to_der(private_key_pem, "PRIVATE KEY") {
            Ok(der) => der,
            Err(_) => pem_to_der(private_key_pem, "RSA PRIVATE KEY")?,
        };
        Ok(Self {
            account_id,
            signature: decode_base64(signature_base64)?,
            public_key_der: pem_to_der(public_key_pem, "PUBLIC KEY")?,
            private_key_der,
        })
    }
}

fn decode_base64(text: &str) -> Result<Vec<u8>, Error> {
    use base64::engine::{general_purpose::GeneralPurpose, DecodePaddingMode};
    let engine = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::general_purpose::PAD
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    let encoded: Zeroizing<Vec<u8>> = Zeroizing::new(
        text.chars()
            .filter(|character| !character.is_whitespace())
            .map(|character| match character {
                '-' => b'+',
                '_' => b'/',
                character if character.is_ascii() => character as u8,
                _ => 0,
            })
            .collect(),
    );
    engine
        .decode(&*encoded)
        .map_err(|_| Error::InvalidCredentials)
}

pub fn pem_to_der(pem: &str, label: &str) -> Result<Vec<u8>, Error> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let body = pem
        .trim()
        .strip_prefix(&begin)
        .and_then(|text| text.strip_suffix(&end))
        .ok_or(Error::InvalidCredentials)?;
    decode_base64(body)
}

pub fn build_public_key_packets(public_key_der: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    let base64 = STANDARD.encode(public_key_der);
    let mut pem = b"-----BEGIN PUBLIC KEY-----\n".to_vec();
    for line in base64.as_bytes().chunks(64) {
        pem.extend_from_slice(line);
        pem.push(b'\n');
    }
    pem.extend_from_slice(b"-----END PUBLIC KEY-----\n");
    if pem.len() > MAX_PUBLIC_KEY_SIZE {
        return Err(Error::InvalidInput(format!(
            "The public key exceeds {MAX_PUBLIC_KEY_SIZE} bytes"
        )));
    }
    build_key_packets(KEYS, &pem)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeyPacket<'a> {
    pub kind: u16,
    pub total: u8,
    pub index: u8,
    pub data: &'a [u8],
}

pub fn build_key_packets(kind: u16, data: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    let total = u8::try_from(data.len().div_ceil(KEY_CHUNK_SIZE))
        .ok()
        .filter(|total| *total > 0)
        .ok_or_else(|| Error::InvalidInput(format!("Cannot send {} key bytes", data.len())))?;
    Ok(data
        .chunks(KEY_CHUNK_SIZE)
        .zip(0..total)
        .map(|(chunk, index)| {
            let mut frame = Vec::with_capacity(chunk.len() + 4);
            frame.extend_from_slice(&kind.to_le_bytes());
            frame.extend_from_slice(&[total, index]);
            frame.extend_from_slice(chunk);
            frame
        })
        .collect())
}

pub fn parse_key_packet(frame: &[u8]) -> Result<KeyPacket<'_>, Error> {
    if frame.len() < 4 || frame[3] >= frame[2] {
        return Err(Error::InvalidPacket("Damaged key packet".into()));
    }
    Ok(KeyPacket {
        kind: read_u16(frame, 0),
        total: frame[2],
        index: frame[3],
        data: &frame[4..],
    })
}

pub fn join_key_packets(packets: &[Vec<u8>]) -> Result<Vec<u8>, Error> {
    let mut parts: Vec<_> = packets
        .iter()
        .map(|packet| parse_key_packet(packet))
        .collect::<Result<_, _>>()?;
    let missing = || Error::InvalidPacket("A key packet is missing or out of sequence".into());
    let kind = parts.first().ok_or_else(missing)?.kind;
    parts.sort_unstable_by_key(|part| part.index);
    let mut joined = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if part.kind != kind
            || usize::from(part.index) != index
            || usize::from(part.total) != parts.len()
        {
            return Err(missing());
        }
        joined.extend_from_slice(part.data);
    }
    Ok(joined)
}

pub struct SessionKeys {
    pub key: [u8; 32],
    pub nonce: [u8; 12],
    pub aad: [u8; 12],
}

impl Drop for SessionKeys {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.key.zeroize();
        self.nonce.zeroize();
        self.aad.zeroize();
    }
}

pub struct SessionCipher {
    key: LessSafeKey,
    nonce: [u8; 12],
    aad: [u8; 12],
    sent: u32,
    received: Option<u32>,
}

impl SessionCipher {
    pub fn new(keys: SessionKeys) -> Result<Self, Error> {
        let key = UnboundKey::new(&CHACHA20_POLY1305, &keys.key).map_err(|_| Error::Cipher)?;
        Ok(Self {
            key: LessSafeKey::new(key),
            nonce: keys.nonce,
            aad: keys.aad,
            sent: 1,
            received: None,
        })
    }

    pub fn seal(&mut self, frame: &[u8]) -> Result<Vec<u8>, Error> {
        self.sent = self.sent.checked_add(1).ok_or(Error::Cipher)?;
        let mut packet = Vec::with_capacity(4 + frame.len() + CHACHA20_POLY1305.tag_len());
        packet.extend_from_slice(&self.sent.to_le_bytes());
        packet.extend_from_slice(frame);
        self.seal_payload(&mut packet)?;
        Ok(packet)
    }

    pub fn open(&mut self, mut packet: Vec<u8>) -> Result<Vec<u8>, Error> {
        let length = self.open_payload(&mut packet)?.len();
        if length < 4 {
            return Err(Error::Cipher);
        }
        let sequence = read_u32(&packet, 0);
        if self.received.is_some_and(|previous| sequence <= previous) {
            return Err(Error::Cipher);
        }
        self.received = Some(sequence);
        packet.truncate(length);
        packet.drain(..4);
        Ok(packet)
    }

    fn seal_payload(&self, bytes: &mut Vec<u8>) -> Result<(), Error> {
        // The Note Pro v20 wire format specifies a fixed session nonce.
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(self.nonce),
                Aad::from(self.aad),
                bytes,
            )
            .map_err(|_| Error::Cipher)
    }

    fn open_payload<'a>(&self, bytes: &'a mut [u8]) -> Result<&'a mut [u8], Error> {
        self.key
            .open_in_place(
                Nonce::assume_unique_for_key(self.nonce),
                Aad::from(self.aad),
                bytes,
            )
            .map_err(|_| Error::Cipher)
    }
}

fn private_key(der: &[u8]) -> Result<PrivateDecryptingKey, Error> {
    if let Ok(key) = PrivateDecryptingKey::from_pkcs8(der) {
        return Ok(key);
    }
    let key = KeyPair::from_der(der).map_err(|_| Error::InvalidCredentials)?;
    let pkcs8: Pkcs8V1Der<'_> = key.as_der().map_err(|_| Error::InvalidCredentials)?;
    PrivateDecryptingKey::from_pkcs8(pkcs8.as_ref()).map_err(|_| Error::InvalidCredentials)
}

pub fn open_session_cipher(
    envelope: &[u8],
    private_key_der: &[u8],
) -> Result<SessionCipher, Error> {
    let key = Pkcs1PrivateDecryptingKey::new(private_key(private_key_der)?)
        .map_err(|_| Error::KeyExchange)?;
    let mut buffer = Zeroizing::new(vec![0; key.min_output_size()]);
    let plain = key
        .decrypt(envelope, &mut buffer)
        .map_err(|_| Error::KeyExchange)?;
    if plain.len() != SESSION_KEYS_SIZE + MARKER.len() + CHACHA20_POLY1305.tag_len() {
        return Err(Error::KeyExchange);
    }
    let cipher = SessionCipher::new(SessionKeys {
        key: plain[..32].try_into().unwrap(),
        nonce: plain[32..44].try_into().unwrap(),
        aad: plain[44..SESSION_KEYS_SIZE].try_into().unwrap(),
    })?;
    let marker = cipher
        .open_payload(&mut plain[SESSION_KEYS_SIZE..])
        .map_err(|_| Error::KeyExchange)?;
    if marker != MARKER {
        return Err(Error::KeyExchange);
    }
    Ok(cipher)
}

/// Builds the device-side key envelope for the simulator.
pub fn seal_session_keys(keys: SessionKeys, public_key_der: &[u8]) -> Result<Vec<u8>, Error> {
    let mut plain = Zeroizing::new(Vec::with_capacity(
        SESSION_KEYS_SIZE + MARKER.len() + CHACHA20_POLY1305.tag_len(),
    ));
    plain.extend_from_slice(&keys.key);
    plain.extend_from_slice(&keys.nonce);
    plain.extend_from_slice(&keys.aad);
    let cipher = SessionCipher::new(keys)?;
    let mut marker = MARKER.to_vec();
    cipher.seal_payload(&mut marker)?;
    plain.extend_from_slice(&marker);
    let key =
        PublicEncryptingKey::from_der(public_key_der).map_err(|_| Error::InvalidCredentials)?;
    let key = Pkcs1PublicEncryptingKey::new(key).map_err(|_| Error::KeyExchange)?;
    let mut output = vec![0; key.ciphertext_size()];
    let len = key
        .encrypt(&plain, &mut output)
        .map_err(|_| Error::KeyExchange)?
        .len();
    output.truncate(len);
    Ok(output)
}
