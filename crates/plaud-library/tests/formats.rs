use std::sync::OnceLock;

use chacha20::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use chacha20::ChaCha20;
use plaud_library::{
    apply_audio_cipher, check_ogg, crc16, decrypt_audio, encode_ogg_opus, is_encrypted_audio,
    ogg_duration_seconds, parse_audio_header, playable_prefix, playback_ogg, seal_simulated,
    synthetic_ogg, synthetic_ogg_packets, AudioProblem, LiveDecoder, OggError,
    SimulatedRecordingSeal,
};
use rsa::pkcs1::{EncodeRsaPrivateKey, EncodeRsaPublicKey};
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
use rsa::PrivateKey;

fn owner() -> &'static PrivateKey {
    static OWNER: OnceLock<PrivateKey> = OnceLock::new();
    OWNER.get_or_init(|| PrivateKey::new(&mut getrandom::SysRng, 2048).unwrap())
}

fn hex(input: &str) -> Vec<u8> {
    input
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn update_header_checksum(file: &mut [u8]) {
    let crc = u32::from(crc16(&file[0x10..512]));
    file[12..16].copy_from_slice(&crc.to_le_bytes());
}

fn set_page_checksum(page: &mut [u8]) {
    page[22..26].fill(0);
    let mut crc = 0u32;
    for &byte in page.iter() {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x04c1_1db7
            };
        }
    }
    page[22..26].copy_from_slice(&crc.to_le_bytes());
}

fn page_len(file: &[u8]) -> usize {
    let header = 27 + file[26] as usize;
    header
        + file[27..header]
            .iter()
            .map(|&length| usize::from(length))
            .sum::<usize>()
}

#[test]
fn reads_recording_header_and_applies_the_cipher_across_non_aligned_segments() {
    let key = std::array::from_fn(|i| i as u8);
    let nonce = std::array::from_fn(|i| 0xa0 + i as u8);
    let plain: Vec<_> = (0..140).map(|i| (i * 7) as u8).collect();
    let mut header = vec![0; 512];
    header[..8].copy_from_slice(b"PLAUD.AI");
    header[8..10].copy_from_slice(&1u16.to_le_bytes());
    header[10..12].copy_from_slice(&512u16.to_le_bytes());
    header[16..22].copy_from_slice(b"user-1");
    header[128..132].copy_from_slice(&4u32.to_le_bytes());
    header[132..144].copy_from_slice(&nonce);
    header[256..].fill(0x5a);
    assert!(!is_encrypted_audio(b"OggS"));
    assert!(parse_audio_header(b"PLAUD.AI").is_err());
    assert_eq!(crc16(b"123456789"), 0x29b1);

    let fixtures = [
        (0u32, "2285f6110cf82067442f887d3574935bf05f396b2e00f34cd59f29544eca1a434a1c2aba7aba7f42a18c5a5d09699fda8c3c5ee0abf63e174d22154037289d7cab33fa7efee83ce7e2982dd64baef979dab6ba5c682fd8ab9071987a5f86a4a51120fcae94393db2375464beaf91e3830cf015cdc6d7188d90d557fc28947f29453e4d3826c366d0f5a8173f"),
        (70, "2285f6110cf82067442f887d3574935bf05f396b2e00f34cd59f29544eca1a434a1c2aba7aba7f42a18c5a5d09699fda8c3c5ee0abf63e174d22154037289d7cab33fa7efee8c87300fb16d61e4d5e39fe075f6abd61da492f81d4eeed66efa93f4e24b47459602a1c90605481a8bb9a6c672377f1a0e62a48ca91d820fdb7d4035a1d16b366c1458c14e4c6"),
    ];
    for (segment_size, ciphertext) in fixtures {
        header[144..148].copy_from_slice(&segment_size.to_le_bytes());
        update_header_checksum(&mut header);
        let file = [header.as_slice(), &hex(ciphertext)].concat();
        let decoded = parse_audio_header(&file).unwrap();
        assert_eq!(decoded.version, 1);
        assert_eq!(decoded.user_id, "user-1");
        assert_eq!(decoded.counter, 4);
        assert_eq!(decoded.nonce, nonce);
        assert_eq!(decoded.segment_size, segment_size);
        assert_eq!(decoded.key_cipher, [0x5a; 256]);
        assert!(decoded.crc_matches);
        assert_eq!(apply_audio_cipher(&file, &key).unwrap(), plain);
    }
    header[0x36] ^= 1;
    assert!(!parse_audio_header(&header).unwrap().crc_matches);
    assert!(matches!(
        decrypt_audio(&header, b""),
        Err(AudioProblem::Damaged(_))
    ));
}

#[test]
fn opens_legacy_wrapping_with_the_owners_der_and_rejects_invalid_keys() {
    let private_key = owner().to_pkcs8_der().unwrap();
    let pkcs1 = owner().to_pkcs1_der().unwrap();
    let public = owner().to_public_key();
    let ogg = synthetic_ogg(1);
    let sealed = seal_simulated(
        &ogg,
        "simulated-account",
        public.to_public_key_der().unwrap().as_bytes(),
    )
    .unwrap();
    assert_eq!(
        parse_audio_header(&sealed).unwrap().user_id,
        "simulated-account"
    );
    assert_eq!(decrypt_audio(&sealed, private_key.as_bytes()).unwrap(), ogg);
    assert_eq!(decrypt_audio(&sealed, pkcs1.as_bytes()).unwrap(), ogg);
    let mut malformed = sealed.clone();
    malformed[256..512].copy_from_slice(&public.pkcs1v15_encrypt(&[7; 16]).unwrap());
    update_header_checksum(&mut malformed);
    assert!(matches!(
        decrypt_audio(&malformed, private_key.as_bytes()),
        Err(AudioProblem::Unsupported(_))
    ));
    assert!(matches!(
        decrypt_audio(&sealed, &[]),
        Err(AudioProblem::Unsupported(_))
    ));
    assert!(SimulatedRecordingSeal::new("test", public.to_pkcs1_der().unwrap().as_bytes()).is_ok());
}

#[test]
fn validates_checksums_for_metadata_and_extracts_opus_despite_a_page_sequence_gap() {
    let mut audio = synthetic_ogg(1);
    let head = page_len(&audio);
    let tags = page_len(&audio[head..]);
    audio[head + tags + 18..head + tags + 22].copy_from_slice(&9u32.to_le_bytes());
    set_page_checksum(&mut audio[head + tags..]);
    let mut metadata = audio[..head].to_vec();
    metadata[14..18].copy_from_slice(&99u32.to_le_bytes());
    metadata[28..36].copy_from_slice(b"Metadata");
    set_page_checksum(&mut metadata);
    let mut file = [&metadata, &audio[..head], &audio[head..]].concat();
    assert_eq!(playback_ogg(&file).unwrap(), audio);
    assert_eq!(ogg_duration_seconds(&file).unwrap(), 1.0);
    file[28] ^= 1;
    assert_eq!(playback_ogg(&file), Err(OggError::Checksum(0)));
    assert!(matches!(
        check_ogg(&audio[..audio.len() - 1]),
        Err(OggError::IncompletePage(_))
    ));
    assert_eq!(check_ogg(&[]), Err(OggError::Empty));
}

#[test]
fn generates_twenty_millisecond_constant_size_packets_and_a_playable_prefix() {
    let file = synthetic_ogg_packets(101);
    let first_header = page_len(&file);
    let headers = first_header + page_len(&file[first_header..]);
    assert_eq!(ogg_duration_seconds(&file).unwrap(), 2.02);
    assert!(file[headers + 27..headers + 77]
        .iter()
        .all(|&size| size == 30));
    let first_page_end = headers + page_len(&file[headers..]);
    assert!(playable_prefix(&file[..headers], &[]).unwrap().is_none());

    let public = owner().to_public_key().to_public_key_der().unwrap();
    let private = owner().to_pkcs8_der().unwrap();
    let seal = SimulatedRecordingSeal::new("test", public.as_bytes()).unwrap();
    let prefix = &file[..first_page_end + 30];
    let encrypted_prefix = seal.seal(prefix);
    let finished = seal.seal(&file);
    assert!(finished.starts_with(&encrypted_prefix));
    assert!(
        playable_prefix(&encrypted_prefix[..511], private.as_bytes())
            .unwrap()
            .is_none()
    );
    let snapshot = playable_prefix(&encrypted_prefix, private.as_bytes())
        .unwrap()
        .unwrap();
    assert_eq!(snapshot[headers + 5] & 4, 4);
    assert_eq!(ogg_duration_seconds(&snapshot).unwrap(), 1.0);

    let packets = [[0xf8, 0xff, 0xfe]; 51];
    let file = encode_ogg_opus(&packets, 48_000).unwrap();
    assert_eq!(ogg_duration_seconds(&file).unwrap(), 1.02);
    assert_eq!(ogg_duration_seconds(&synthetic_ogg(0)).unwrap(), 0.02);
}

#[test]
fn live_decoder_emits_each_complete_page_once_and_waits_for_an_unfinished_page() {
    let first = [[0xf8, 0xff, 0xfe].as_slice(); 50];
    let second = [[0xfb, 0x41, 1, 0xff, 0xfe, 0].as_slice(); 50];
    let last = [[0xfb, 0x41, 2, 0xff, 0xfe, 0, 0].as_slice()];
    let file = encode_ogg_opus(&[&first[..], &second, &last].concat(), 16_000).unwrap();
    let head = page_len(&file);
    let audio = head + page_len(&file[head..]);
    let first_end = audio + page_len(&file[audio..]);
    let second_end = first_end + page_len(&file[first_end..]);
    let mut decoder = LiveDecoder::new(&[]);
    assert!(decoder.push(0, &file[..first_end - 1]).unwrap().is_empty());
    let batches = decoder
        .push((first_end - 1) as u32, &file[first_end - 1..second_end + 1])
        .unwrap();
    assert_eq!(
        batches,
        [
            encode_ogg_opus(&first, 16_000).unwrap(),
            encode_ogg_opus(&second, 16_000).unwrap(),
        ]
    );
    let batches = decoder
        .push((second_end + 1) as u32, &file[second_end + 1..])
        .unwrap();
    assert_eq!(batches, [encode_ogg_opus(&last, 16_000).unwrap()]);
}

#[test]
fn live_decoder_completes_a_continued_packet_across_pages_and_bytewise_pushes() {
    let silence = [0xf8, 0xff, 0xfe];
    let mut padded_silence = [0; 300];
    padded_silence[..6].copy_from_slice(&[0xfb, 0x41, 255, 40, 0xff, 0xfe]);
    let source = encode_ogg_opus(&[silence.as_slice(), &padded_silence], 16_000).unwrap();
    let head = page_len(&source);
    let audio = head + page_len(&source[head..]);
    let page_header = &source[audio..audio + 27];

    let mut first = page_header.to_vec();
    first[5] = 0;
    first[6..14].copy_from_slice(&960u64.to_le_bytes());
    first[26] = 2;
    first.extend_from_slice(&[3, 255]);
    first.extend_from_slice(&silence);
    first.extend_from_slice(&padded_silence[..255]);
    set_page_checksum(&mut first);

    let mut last = page_header.to_vec();
    last[5] = 5;
    last[18..22].copy_from_slice(&3u32.to_le_bytes());
    last[26] = 1;
    last.push(45);
    last.extend_from_slice(&padded_silence[255..]);
    set_page_checksum(&mut last);

    let file = [&source[..audio], &first, &last].concat();
    let mut decoder = LiveDecoder::new(&[]);
    let mut emitted = Vec::new();
    for (offset, byte) in file.iter().enumerate() {
        for batch in decoder
            .push(offset as u32, std::slice::from_ref(byte))
            .unwrap()
        {
            check_ogg(&batch).unwrap();
            assert_eq!(ogg_duration_seconds(&batch).unwrap(), 0.02);
            emitted.push((offset + 1, batch));
        }
    }
    assert_eq!(
        emitted,
        [
            (
                audio + first.len(),
                encode_ogg_opus(&[silence], 16_000).unwrap()
            ),
            (
                file.len(),
                encode_ogg_opus(&[padded_silence], 16_000).unwrap()
            ),
        ]
    );
}

#[test]
fn live_decoder_rejects_wrong_offsets_and_accepts_a_retry_at_the_expected_offset() {
    let file = synthetic_ogg(1);
    let mut decoder = LiveDecoder::new(&[]);
    assert!(decoder.push(0, &file[..2]).unwrap().is_empty());
    for (offset, data) in [(0, &file[2..]), (3, &file[2..]), (2, &[][..])] {
        assert!(matches!(
            decoder.push(offset, data),
            Err(AudioProblem::Damaged(_))
        ));
    }
    assert_eq!(decoder.push(2, &file[2..]).unwrap(), [file]);
}

#[test]
fn live_decoder_rejects_damaged_checksums_and_invalid_opus_headers() {
    let mut file = synthetic_ogg(1);
    let last = file.len() - 1;
    let mut decoder = LiveDecoder::new(&[]);
    assert!(decoder.push(0, &file[..last]).unwrap().is_empty());
    let err = decoder.push(last as u32, &[file[last] ^ 1]).unwrap_err();
    assert!(matches!(&err, AudioProblem::Damaged(reason) if reason.contains("checksum")));
    assert_eq!(decoder.push(last as u32, &file[last..]).unwrap_err(), err);

    let head = page_len(&file);
    file[28] ^= 1;
    set_page_checksum(&mut file[..head]);
    assert!(matches!(
        LiveDecoder::new(&[]).push(0, &file),
        Err(AudioProblem::Damaged(reason)) if reason.contains("Opus")
    ));

    let mut header = [0; 512];
    header[..8].copy_from_slice(b"PLAUD.AI");
    header[10..12].copy_from_slice(&512u16.to_le_bytes());
    update_header_checksum(&mut header);
    header[16] ^= 1;
    let mut decoder = LiveDecoder::new(&[]);
    assert!(decoder.push(0, &header[..511]).unwrap().is_empty());
    assert!(matches!(decoder.push(511, &header[511..]),
        Err(AudioProblem::Damaged(reason)) if reason.contains("checksum")));
}

#[test]
fn live_decoder_opens_synthetic_recordings_with_segment_resets_and_continuous_encryption() {
    let ogg = synthetic_ogg_packets(301);
    let private = owner().to_pkcs8_der().unwrap();
    let key = [7; 32];
    let nonce = [8; 12];
    let wrapped = owner().to_public_key().pkcs1v15_encrypt(&key).unwrap();
    let mut header = [0; 512];
    header[..8].copy_from_slice(b"PLAUD.AI");
    header[8..10].copy_from_slice(&1u16.to_le_bytes());
    header[10..12].copy_from_slice(&512u16.to_le_bytes());
    header[128..132].copy_from_slice(&7u32.to_le_bytes());
    header[132..144].copy_from_slice(&nonce);
    header[256..].copy_from_slice(&wrapped);
    let mut expected = vec![synthetic_ogg(1); 6];
    expected.push(synthetic_ogg_packets(1));

    for segment_size in [0u32, 777] {
        header[144..148].copy_from_slice(&segment_size.to_le_bytes());
        update_header_checksum(&mut header);
        let mut body = ogg.clone();
        let step = if segment_size == 0 {
            body.len()
        } else {
            segment_size as usize
        };
        for segment in body.chunks_mut(step) {
            let mut cipher = ChaCha20::new_from_slices(&key, &nonce).unwrap();
            cipher.try_seek(7u64 * 64).unwrap();
            cipher.try_apply_keystream(segment).unwrap();
        }
        let file = [&header[..], &body].concat();
        assert!(matches!(
            LiveDecoder::new(&[]).push(0, &file),
            Err(AudioProblem::Unsupported(_))
        ));
        for chunk_size in [37, 208, file.len()] {
            let mut decoder = LiveDecoder::new(private.as_bytes());
            let mut batches = Vec::new();
            for (index, chunk) in file.chunks(chunk_size).enumerate() {
                batches.extend(decoder.push((index * chunk_size) as u32, chunk).unwrap());
            }
            assert_eq!(batches, expected);
        }
    }
}
