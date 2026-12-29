use plaud_protocol::key_exchange::{
    build_key_packets, parse_key_packet, seal_session_keys, SessionCipher, SessionKeys, KEYS,
};
use rsa::{
    pkcs1::DecodeRsaPublicKey,
    pkcs8::{DecodePublicKey, EncodePublicKey},
    traits::PublicKeyParts,
    PublicKey,
};
use zeroize::Zeroizing;

const KEY_CHUNK: usize = 100;
const MAX_PUBLIC_KEY: usize = 507;

pub(crate) enum WriteError {
    Ignored,
    Internal(String),
}

#[derive(Default)]
pub(crate) struct KeyParts {
    chunks: Vec<Option<Vec<u8>>>,
}

impl KeyParts {
    pub(crate) fn receive(
        &mut self,
        kind: u16,
        packet: &[u8],
    ) -> Result<Option<Vec<u8>>, WriteError> {
        let packet = parse_key_packet(packet).map_err(|_| WriteError::Ignored)?;
        let (total, index) = (usize::from(packet.total), usize::from(packet.index));
        if packet.kind != kind
            || packet.data.is_empty()
            || packet.data.len() > KEY_CHUNK
            || (kind == KEYS && total > MAX_PUBLIC_KEY.div_ceil(KEY_CHUNK))
            || (!self.chunks.is_empty() && self.chunks.len() != total)
        {
            return Err(WriteError::Ignored);
        }
        self.chunks.resize_with(total, || None);
        self.chunks[index] = Some(packet.data.to_vec());
        if self.chunks.iter().any(Option::is_none) {
            return Ok(None);
        }
        let bytes: Vec<_> = self.chunks.drain(..).flatten().flatten().collect();
        if kind == KEYS && bytes.len() > MAX_PUBLIC_KEY {
            return Err(WriteError::Ignored);
        }
        Ok(Some(bytes))
    }
}

pub(crate) fn parse_public_key(pem: &str) -> Result<Vec<u8>, String> {
    let key = PublicKey::from_public_key_pem(pem.trim())
        .ok()
        .or_else(|| PublicKey::from_pkcs1_pem(pem.trim()).ok())
        .ok_or("invalid RSA public key")?;
    if key.n().bit_width() != 2048 {
        return Err("the RSA public key must be 2048 bits".into());
    }
    let der = key
        .to_public_key_der()
        .map_err(|_| "could not encode the public key")?;
    Ok(der.as_bytes().to_vec())
}

pub(crate) fn start(public_key_der: &[u8]) -> Result<(SessionCipher, Vec<Vec<u8>>), String> {
    let mut secret = Zeroizing::new([0; 56]);
    getrandom::fill(&mut *secret).map_err(|_| "could not generate session keys")?;
    let session_keys = || SessionKeys {
        key: secret[..32].try_into().unwrap(),
        nonce: secret[32..44].try_into().unwrap(),
        aad: secret[44..].try_into().unwrap(),
    };
    let envelope =
        seal_session_keys(session_keys(), public_key_der).map_err(|error| error.to_string())?;
    let packets = build_key_packets(KEYS, &envelope).map_err(|error| error.to_string())?;
    let cipher = SessionCipher::new(session_keys()).map_err(|error| error.to_string())?;
    Ok((cipher, packets))
}

pub(crate) fn read_u16(data: &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(..2)?.try_into().ok()?))
}

pub(crate) fn read_u32(data: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
}
