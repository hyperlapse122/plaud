use std::sync::OnceLock;

use aws_lc_rs::{
    encoding::{AsDer, Pkcs8V1Der, PublicKeyX509Der},
    rsa::{KeySize, Pkcs1PublicEncryptingKey, PrivateDecryptingKey, PublicEncryptingKey},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use plaud_protocol::Credentials;
use zeroize::Zeroizing;

pub fn hex(value: &str) -> Vec<u8> {
    let (pairs, rest) = value.trim().as_bytes().as_chunks::<2>();
    assert!(rest.is_empty());
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn pem(label: &str, der: &[u8]) -> Zeroizing<String> {
    let body = Zeroizing::new(STANDARD.encode(der));
    Zeroizing::new(format!(
        "-----BEGIN {label}-----\n{body}\n-----END {label}-----\n",
        body = *body
    ))
}

pub fn credentials() -> &'static Credentials {
    static CREDENTIALS: OnceLock<Credentials> = OnceLock::new();
    CREDENTIALS.get_or_init(|| {
        let pair = PrivateDecryptingKey::generate(KeySize::Rsa2048).unwrap();
        let public: PublicKeyX509Der<'_> = pair.public_key().as_der().unwrap();
        let private: Pkcs8V1Der<'_> = pair.as_der().unwrap();
        let public_pem = pem("PUBLIC KEY", public.as_ref());
        let private_pem = pem("PRIVATE KEY", private.as_ref());
        Credentials::from_pem(
            "simulated-account".into(),
            "c2ltdWxhdGVkIHNlcmlhbCBzaWduYXR1cmU",
            &public_pem,
            &private_pem,
        )
        .unwrap()
    })
}

pub fn key_envelope() -> Vec<u8> {
    let mut material = Zeroizing::new(Vec::from([0xa0; 32]));
    material.extend_from_slice(&[0xa1; 12]);
    material.extend_from_slice(&[0xa2; 12]);
    // The authenticated marker bytes come from the TypeScript baseline.
    material.extend(hex("fbe05873e2e9dbca0692b2701cdf4b2242fb2eb4277256ab"));
    let key = PublicEncryptingKey::from_der(&credentials().public_key_der).unwrap();
    let key = Pkcs1PublicEncryptingKey::new(key).unwrap();
    let mut envelope = vec![0; key.ciphertext_size()];
    let length = key.encrypt(&material, &mut envelope).unwrap().len();
    envelope.truncate(length);
    envelope
}
