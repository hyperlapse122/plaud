mod common;

use plaud_protocol::{
    commands::{self as cmd, FilePacket},
    crc16, encode_note_pro_advertisement,
    key_exchange::{self, SessionCipher, SessionKeys},
    read_note_pro_advertisement, Error, NoteProAdvertisement, RecordingChunk, RecordingEntry,
};

use common::{credentials, hex, key_envelope};

#[test]
fn advertisement_parses_note_pro_codes_and_bound_states() {
    let mut fixture = hex("5d000271030456010801088810000000000001441400040101");
    let advertisement = read_note_pro_advertisement(&fixture).unwrap();
    assert_eq!(advertisement.serial, "8810000000000001");
    assert_eq!(advertisement.project_code, 881);
    assert_eq!(advertisement.version_code, 67585);
    assert_eq!(advertisement.protocol_version, 20);
    assert_eq!(advertisement.bound, Some(true));
    fixture[24] = 0;
    assert_eq!(
        read_note_pro_advertisement(&fixture).unwrap().bound,
        Some(false)
    );
    fixture[24] = 9;
    assert_eq!(read_note_pro_advertisement(&fixture).unwrap().bound, None);
    assert!(read_note_pro_advertisement(&fixture[..24]).is_none());
    fixture[0] = 0x4c;
    assert!(read_note_pro_advertisement(&fixture).is_none());

    let mut device = NoteProAdvertisement {
        project_code: 883,
        bound: Some(false),
        ..advertisement
    };
    assert_eq!(
        encode_note_pro_advertisement(&device).unwrap().as_slice(),
        hex("5d000273030456010801088810000000000001441400040100"),
    );
    device.serial = "88".into();
    assert!(encode_note_pro_advertisement(&device).is_err());
}

#[test]
fn crc_check_value_holds_across_chunks() {
    assert_eq!(crc16(b"123456789", 0xffff), 0x29b1);
    assert_eq!(crc16(b"6789", crc16(b"12345", 0xffff)), 0x29b1);
}

#[test]
fn requests_match_wire_vectors() {
    assert_eq!(
        cmd::handshake_payload("ab").as_slice(),
        hex(&format!("0200006162{}", "30".repeat(30))),
    );
    assert_eq!(
        cmd::sync_time_payload(1, -210).as_slice(),
        hex("01000000fde2")
    );
    assert_eq!(cmd::read_setting_payload(27).as_slice(), hex("011b00"));
    assert_eq!(
        cmd::write_setting_payload(32, 2).as_slice(),
        hex("02200002000000")
    );
    assert_eq!(
        cmd::pause_resume_recording_payload(0x01020304).as_slice(),
        hex("0403020100")
    );
    assert_eq!(
        cmd::start_transfer_payload(1, 2, 3).as_slice(),
        hex("010000000200000003000000")
    );
    assert_eq!(cmd::set_usb_disk_payload(true), [0]);
    assert_eq!(
        cmd::set_device_name_payload("가").unwrap().as_slice(),
        hex(&format!("eab080{}", "00".repeat(29))),
    );
    assert!(cmd::set_device_name_payload(&"가".repeat(11)).is_err());
    assert!(cmd::encode_frame(9, &[0; 252]).is_ok());
    assert!(cmd::encode_frame(9, &[0; 253]).is_err());
}

#[test]
fn reply_fields_match_wire_vectors() {
    let handshake = cmd::HANDSHAKE
        .parse_reply(&hex("010100001400fbe20101000156010801"))
        .unwrap();
    assert_eq!(handshake.status, 0);
    assert_eq!(handshake.protocol_version, 20);
    assert_eq!(handshake.timezone_minutes, -330);
    assert_eq!(handshake.version(), "V67585");
    let state = cmd::GET_STATE
        .parse_reply(&hex("010300000000000000000000d2496b01"))
        .unwrap();
    assert_eq!(state.session_id, 1_800_000_000);
    assert_eq!(state.find_my_token, 1);

    let paused = cmd::PAUSE_RECORDING
        .parse_reply(&hex("01150000d2496b001600000001"))
        .unwrap();
    assert_eq!(paused.session_id, 1_800_000_000);
    assert_eq!(paused.file_size, 5632);
    assert_eq!(paused.status, 0);
    let stopped = cmd::STOP_RECORDING
        .parse_reply(&hex("01170000d2496b020100220000"))
        .unwrap();
    assert_eq!(stopped.session_id, 1_800_000_000);
    assert_eq!(stopped.file_size, 8704);

    let list = cmd::LIST_RECORDINGS
        .parse_reply(&hex("011a00010000000100000000d2496b00f80e000100"))
        .unwrap();
    assert_eq!(list.request_id, 1);
    assert_eq!(list.total, 1);
    assert_eq!(list.index, 0);
    assert_eq!(
        list.entries,
        vec![RecordingEntry {
            session_id: 1_800_000_000,
            size: 980_992
        }]
    );

    let mut capacity = 62_541_529_088_u64.to_le_bytes().to_vec();
    capacity.extend_from_slice(&((1_u64 << 53) - 1).to_le_bytes());
    let storage = cmd::GET_STORAGE
        .parse_reply(&cmd::encode_frame(6, &capacity).unwrap())
        .unwrap();
    assert_eq!(storage.free_bytes, 62_541_529_088);
    assert_eq!(storage.total_bytes, (1_u64 << 53) - 1);
}

#[test]
fn truncated_replies_fail_without_reading_missing_fields() {
    assert!(cmd::GET_BATTERY.parse_reply(&[1, 9, 0]).is_err());
    assert!(cmd::GET_STATE
        .parse_reply(&hex("010300000000000000000000000000"))
        .is_err());
    assert!(cmd::STOP_RECORDING
        .parse_reply(&hex("01170000d2496b00"))
        .is_err());
    let mut name = vec![1, 108, 0];
    name.extend_from_slice("aé가😀".as_bytes());
    assert_eq!(cmd::GET_DEVICE_NAME.parse_reply(&name).unwrap(), "aé가😀");
    name.pop();
    assert_eq!(cmd::GET_DEVICE_NAME.parse_reply(&name).unwrap(), "aé가");
}

#[test]
fn only_events_requesting_an_answer_are_acknowledged() {
    assert_eq!(cmd::features_answer(), [1, 138, 0, 0xff, 8]);
    assert_eq!(
        cmd::event_answer(&hex("01130003000c0001000000")),
        Some([1, 19, 0, 3, 0, 12, 0])
    );
    assert_eq!(cmd::event_answer(&hex("01130003000c0000000000")), None);
    assert_eq!(cmd::event_answer(&hex("01130003000c00")), None);
}

#[test]
fn file_packets_round_trip_and_reject_truncation() {
    let packets = [
        FilePacket::Data(RecordingChunk {
            session_id: 7,
            offset: 208,
            data: vec![1, 2, 3],
        }),
        FilePacket::End { is_complete: true },
        FilePacket::End { is_complete: false },
        FilePacket::Done { session_id: 7 },
    ];
    for packet in packets {
        let mut bytes = cmd::encode_file_packet(&packet).unwrap();
        if matches!(packet, FilePacket::Done { .. }) {
            bytes.truncate(7);
        }
        assert_eq!(cmd::parse_file_packet(&bytes), Some(packet));
        for end in 0..bytes.len() {
            assert_eq!(cmd::parse_file_packet(&bytes[..end]), None);
        }
    }
    assert_eq!(cmd::parse_file_packet(&[1, 9, 0]), None);
}

#[test]
fn key_packets_reassemble_out_of_order() {
    let data: Vec<_> = (0..=255).collect();
    let mut packets = key_exchange::build_key_packets(key_exchange::KEYS, &data).unwrap();
    assert_eq!(
        packets.iter().map(Vec::len).collect::<Vec<_>>(),
        [104, 104, 60]
    );
    packets.reverse();
    assert_eq!(key_exchange::join_key_packets(&packets).unwrap(), data);
    assert!(key_exchange::join_key_packets(&packets[1..]).is_err());
}

#[test]
fn baseline_sealed_marker_and_frame_are_interoperable() {
    let credentials = credentials();
    let envelope = key_envelope();
    let mut cipher =
        key_exchange::open_session_cipher(&envelope, &credentials.private_key_der).unwrap();
    let packet = hex("a9ac1926a7ce9a8360d496165459f65eca3de6b00acbc77672");
    let frame = hex("0109000052");
    let mut modified = packet.clone();
    modified[12] ^= 1;
    assert_eq!(cipher.open(modified), Err(Error::Cipher));
    assert_eq!(cipher.open(packet.clone()).unwrap(), frame);
    assert_eq!(cipher.open(packet.clone()), Err(Error::Cipher));
    assert_eq!(cipher.seal(&frame).unwrap(), packet);

    let keys = SessionKeys {
        key: [0xa0; 32],
        nonce: [0xa1; 12],
        aad: [0xa2; 12],
    };
    let mut local = SessionCipher::new(keys).unwrap();
    assert_eq!(local.seal(&frame).unwrap(), packet);
}
