use std::sync::OnceLock;

use getrandom::SysRng;
use plaud_library::{check_ogg, decrypt_audio, ogg_duration_seconds, parse_audio_header};
use plaud_model::Model;
use plaud_protocol::{
    commands::{
        self, command_of, encode_frame, parse_file_packet, FilePacket, LIST_RECORDINGS, SETTING,
        STOP_RECORDING,
    },
    key_exchange::{
        build_key_packets, build_public_key_packets, join_key_packets, open_session_cipher,
        SessionCipher, KEYS, SIGNATURE,
    },
    read_note_pro_advertisement,
};
use rsa::{
    pkcs8::{EncodePrivateKey, EncodePublicKey},
    PrivateKey,
};
use serde_json::{json, Value};

const EPOCH: u64 = 1_800_000_000_000;

fn client_key() -> &'static PrivateKey {
    static KEY: OnceLock<PrivateKey> = OnceLock::new();
    KEY.get_or_init(|| PrivateKey::new(&mut SysRng, 2048).unwrap())
}

fn model() -> Model {
    Model::new(json!({"now": EPOCH, "recordingSeconds": []})).unwrap()
}

fn advance(model: &mut Model, milliseconds: u64) {
    model
        .execute("advance_time", json!({"milliseconds": milliseconds}))
        .unwrap();
}

fn control(model: &mut Model, method: &str) {
    assert_eq!(model.execute(method, json!({})).unwrap(), Value::Null);
}

fn exchange(model: &mut Model, key: &PrivateKey, known_key: bool) -> SessionCipher {
    model.connect().unwrap();
    assert!(model.advertisement().is_empty());
    assert!(model.connect().is_err());
    assert_eq!(model.status()["connection"], "connected");

    let signatures = build_key_packets(SIGNATURE, &[0xa5; 256]).unwrap();
    for packet in signatures.iter().rev() {
        model.write(packet).unwrap();
    }
    if !known_key {
        assert_eq!(model.drain(), [vec![0x11, 0xfe, 0]]);
        // The bridge can discard this notification until its client subscribes.
        for packet in &signatures {
            model.write(packet).unwrap();
        }
        assert_eq!(model.drain(), [vec![0x11, 0xfe, 0]]);
        let der = key.to_public_key().to_public_key_der().unwrap();
        for packet in build_public_key_packets(der.as_bytes()).unwrap() {
            model.write(&packet).unwrap();
        }
    }
    let packets = model.drain();
    assert_eq!(
        packets
            .iter()
            .map(|packet| packet[..2].try_into().unwrap())
            .collect::<Vec<[u8; 2]>>(),
        [KEYS.to_le_bytes(); 3]
    );
    let joined = join_key_packets(&packets).unwrap();
    open_session_cipher(&joined, key.to_pkcs8_der().unwrap().as_bytes()).unwrap()
}

fn write(model: &mut Model, cipher: &mut SessionCipher, command: u16, payload: &[u8]) {
    let frame = encode_frame(command, payload).unwrap();
    model.write(&cipher.seal(&frame).unwrap()).unwrap();
}

fn notifications(model: &mut Model, cipher: &mut SessionCipher) -> Vec<Vec<u8>> {
    model
        .drain()
        .into_iter()
        .map(|packet| cipher.open(packet).unwrap())
        .collect()
}

fn authorize(model: &mut Model, cipher: &mut SessionCipher, account: &str) -> Vec<Vec<u8>> {
    write(model, cipher, 1, &commands::handshake_payload(account));
    notifications(model, cipher)
}

fn open(model: &mut Model, key: &PrivateKey) -> SessionCipher {
    let mut cipher = exchange(model, key, false);
    let replies = authorize(model, &mut cipher, "simulated-account");
    assert_eq!(
        replies
            .iter()
            .map(|frame| command_of(frame))
            .collect::<Vec<_>>(),
        [Some(1), Some(138)]
    );
    assert_eq!(&replies[1][3..], &[0xff, 1, 0, 0]);
    assert_eq!(model.status()["connection"], "open");
    write(model, &mut cipher, 138, &[0xff, 8]);
    cipher
}

fn transfer(
    model: &mut Model,
    cipher: &mut SessionCipher,
    id: u32,
    size: u32,
) -> (Vec<u8>, Vec<FilePacket>) {
    write(
        model,
        cipher,
        28,
        &commands::start_transfer_payload(id, 0, size),
    );
    let mut file = Vec::new();
    let mut markers = Vec::new();
    loop {
        let frames = notifications(model, cipher);
        if frames.is_empty() {
            break;
        }
        for frame in frames {
            match parse_file_packet(&frame) {
                Some(FilePacket::Data(chunk)) => {
                    assert_eq!(chunk.session_id, id);
                    assert_eq!(chunk.offset as usize, file.len());
                    assert!(chunk.data.len() <= 208);
                    file.extend(chunk.data);
                }
                Some(marker) => markers.push(marker),
                None => {
                    assert_eq!(command_of(&frame), Some(28));
                    assert_eq!(frame[7], 0);
                }
            }
        }
    }
    (file, markers)
}

#[test]
fn controls_use_the_frozen_clock_and_keep_the_event_cursor_on_reset() {
    let mut model = model();
    assert_eq!(model.status()["recordings"], json!([]));
    assert_eq!(
        model.execute("pause", json!({})).unwrap_err(),
        "no recording is running"
    );
    assert_eq!(
        model
            .execute("set_battery", json!({"level":101}))
            .unwrap_err(),
        "level must be an integer from 0 to 100"
    );
    assert_eq!(
        model
            .execute("set_usb_disk", json!({"on":true,"extra":1}))
            .unwrap_err(),
        "unknown parameter extra"
    );
    assert!(model.events(0).is_empty());

    model
        .execute("set_fault", json!({"fault": "microphone"}))
        .unwrap();
    control(&mut model, "press_record");
    assert_eq!(model.status()["fault"], "microphone");
    assert!(model.status()["recording"].is_null());
    model.execute("set_fault", json!({"fault": null})).unwrap();
    control(&mut model, "press_record");
    let id = EPOCH / 1_000;
    assert_eq!(model.status()["recording"]["sessionId"], id);
    advance(&mut model, 1_250);
    control(&mut model, "pause");
    advance(&mut model, 50_000);
    assert_eq!(model.status()["recording"]["seconds"], 1.25);
    control(&mut model, "resume");
    advance(&mut model, 1_750);
    assert_eq!(model.status()["recording"]["seconds"], 3.0);
    control(&mut model, "restart");
    assert_eq!(model.status()["recordings"], json!([id]));
    assert_eq!(
        model
            .execute("add_recording", json!({"seconds":4,"startedAt":id}))
            .unwrap(),
        json!({"sessionId": id + 1})
    );

    let before = model.status()["lastEvent"].as_u64().unwrap();
    control(&mut model, "reset");
    assert_eq!(model.status()["recordings"], json!([]));
    assert_eq!(
        model.events(before),
        [json!({
            "kind": "control", "method": "reset", "seq": before + 1, "time": EPOCH + 53_000,
        })]
    );
    for _ in 0..1_010 {
        control(&mut model, "drop_link");
    }
    let events = model.events(0);
    assert_eq!(events.len(), 1_000);
    assert_eq!(events.last().unwrap()["seq"], model.status()["lastEvent"]);
}

#[test]
fn hardware_controls_show_recording_feedback_and_sleep_on_virtual_time() {
    let mut model = model();
    assert_eq!(
        model.status()["hardware"],
        json!({
            "display": { "awake": true, "mode": "idle", "elapsedMs": 0 },
            "indicator": "off", "hapticCount": 0, "highlights": 0,
        })
    );
    advance(&mut model, 4_999);
    assert_eq!(model.status()["hardware"]["display"]["awake"], true);
    advance(&mut model, 1);
    let asleep = json!({ "awake": false, "mode": "off", "elapsedMs": 0 });
    assert_eq!(model.status()["hardware"]["display"], asleep);
    let cursor = model.status()["lastEvent"].as_u64().unwrap();
    assert!(model.execute("press_highlight", json!({})).is_err());
    assert!(model.events(cursor).is_empty());
    assert_eq!(model.status()["hardware"]["display"], asleep);

    control(&mut model, "press_record");
    advance(&mut model, 5_000);
    assert_eq!(
        model.status()["hardware"],
        json!({
            "display": { "awake": false, "mode": "off", "elapsedMs": 5_000 },
            "indicator": "whiteBlink", "hapticCount": 1, "highlights": 0,
        })
    );
    control(&mut model, "press_highlight");
    assert_eq!(
        model.status()["hardware"],
        json!({
            "display": { "awake": true, "mode": "recording", "elapsedMs": 5_000 },
            "indicator": "purpleMarker", "hapticCount": 2, "highlights": 1,
        })
    );
    assert_eq!(model.events(0).last().unwrap()["method"], "press_highlight");
    advance(&mut model, 999);
    assert_eq!(model.status()["hardware"]["indicator"], "purpleMarker");
    advance(&mut model, 1);
    assert_eq!(model.status()["hardware"]["indicator"], "waveform");
    advance(&mut model, 3_999);
    control(&mut model, "wake_display");
    advance(&mut model, 1);
    assert_eq!(
        model.status()["hardware"]["display"],
        json!({ "awake": true, "mode": "recording", "elapsedMs": 10_000 }),
    );
    control(&mut model, "press_highlight");
    control(&mut model, "pause");
    assert!(model.execute("press_highlight", json!({})).is_err());
    assert_eq!(model.status()["hardware"]["indicator"], "orangePause");
    advance(&mut model, 5_000);
    assert_eq!(model.status()["hardware"]["indicator"], "off");
    assert_eq!(model.status()["hardware"]["display"]["elapsedMs"], 10_000);
    control(&mut model, "resume");
    assert_eq!(model.status()["hardware"]["indicator"], "waveform");
    control(&mut model, "press_record");
    assert_eq!(
        model.status()["hardware"],
        json!({
            "display": { "awake": true, "mode": "idle", "elapsedMs": 0 },
            "indicator": "off", "hapticCount": 5, "highlights": 2,
        })
    );
    control(&mut model, "press_record");
    assert_eq!(model.status()["hardware"]["highlights"], 0);
    control(&mut model, "restart");
    assert_eq!(model.status()["hardware"]["hapticCount"], 6);
    control(&mut model, "reset");
    assert_eq!(model.status()["hardware"]["hapticCount"], 0);
}

#[test]
fn hardware_display_reports_usb_and_charging_and_refused_starts_are_silent() {
    let mut model = model();
    advance(&mut model, 5_000);
    model.execute("set_charging", json!({"on": true})).unwrap();
    assert_eq!(model.status()["hardware"]["display"]["mode"], "charging");
    assert_eq!(model.status()["hardware"]["indicator"], "greenBolt");
    model.execute("set_usb_disk", json!({"on": true})).unwrap();
    assert_eq!(model.status()["hardware"]["display"]["mode"], "usbDisk");
    advance(&mut model, 5_000);
    model.execute("set_usb_disk", json!({"on": true})).unwrap();
    assert_eq!(model.status()["hardware"]["display"]["awake"], false);
    control(&mut model, "press_record");
    assert!(model.status()["recording"].is_null());
    assert_eq!(model.status()["hardware"]["display"]["mode"], "usbDisk");
    assert_eq!(model.status()["hardware"]["hapticCount"], 0);
    model.execute("set_usb_disk", json!({"on": false})).unwrap();
    control(&mut model, "press_record");
    assert_eq!(model.status()["hardware"]["display"]["mode"], "recording");
    control(&mut model, "press_record");
    assert_eq!(model.status()["hardware"]["display"]["mode"], "charging");
    model.execute("set_charging", json!({"on": false})).unwrap();
    assert_eq!(model.status()["hardware"]["display"]["mode"], "idle");
}

#[test]
fn deadlines_distinguish_an_unaccepted_account_and_an_unanswered_event() {
    let key = client_key();
    let mut model = Model::new(json!({
        "bound": false, "now": EPOCH, "recordingSeconds": [],
        "serial": "8830000000000002", "projectCode": 883,
        "deadlines": {"handshakeMs": 50, "answerMs": 30}
    }))
    .unwrap();
    let before = read_note_pro_advertisement(&model.advertisement()).unwrap();
    assert_eq!(before.bound, Some(false));
    assert_eq!(before.serial, "8830000000000002");
    assert_eq!(before.project_code, 883);

    let mut client = exchange(&mut model, key, false);
    assert_eq!(authorize(&mut model, &mut client, "first-account").len(), 2);
    advance(&mut model, 29);
    assert!(model.connected());
    advance(&mut model, 1);
    assert!(!model.connected());
    assert!(model
        .events(0)
        .iter()
        .any(|event| event["reason"] == "the phone did not answer the device"));
    assert_eq!(
        read_note_pro_advertisement(&model.advertisement())
            .unwrap()
            .bound,
        Some(true)
    );

    let mut other = exchange(&mut model, key, false);
    assert!(authorize(&mut model, &mut other, "other-account").is_empty());
    assert_eq!(model.status()["connection"], "connected");
    advance(&mut model, 50);
    assert_eq!(model.status()["connection"], "none");
    assert!(model
        .events(0)
        .iter()
        .any(|event| event["reason"] == "the phone named no accepted account in time"));
    let log = serde_json::to_string(&model.events(0)).unwrap();
    assert!(!log.contains("first-account") && !log.contains("other-account"));
}

#[test]
fn known_key_and_battery_pushes_use_the_encrypted_link() {
    let key = client_key();
    let pem = key
        .to_public_key()
        .to_public_key_pem(rsa::pkcs8::LineEnding::LF)
        .unwrap();
    let mut model = Model::new(json!({
        "knownPublicKeyPem": pem, "now": EPOCH, "deadlines": {"answerMs": 20}, "batteryLevel": 44
    }))
    .unwrap();
    let mut cipher = exchange(&mut model, key, true);
    assert_eq!(
        authorize(&mut model, &mut cipher, "simulated-account").len(),
        2
    );
    write(&mut model, &mut cipher, 138, &[0xff, 8]);
    advance(&mut model, 40);
    assert!(model.connected());

    model.execute("set_charging", json!({"on": true})).unwrap();
    model.execute("set_charging", json!({"on": true})).unwrap();
    assert_eq!(
        notifications(&mut model, &mut cipher),
        [vec![1, 9, 0, 1, 44]]
    );
    let read = cipher.seal(&[1, 9, 0]).unwrap();
    model.write(&read).unwrap();
    model.write(&read).unwrap();
    assert_eq!(
        notifications(&mut model, &mut cipher),
        [vec![1, 9, 0, 1, 44]]
    );
    let events = model.events(0);
    assert_eq!(events.last().unwrap()["kind"], "write_ignored");
    assert_eq!(events.last().unwrap()["length"], read.len());
}

#[test]
fn live_audio_stays_a_prefix_and_finished_audio_rekeys_after_reconnect() {
    let key = client_key();
    let mut model = model();
    let mut cipher = open(&mut model, key);
    control(&mut model, "press_record");
    let started = notifications(&mut model, &mut cipher);
    let id = commands::START_RECORDING
        .parse_reply(&started[0])
        .unwrap()
        .session_id;
    advance(&mut model, 2_100);

    let (live, markers) = transfer(&mut model, &mut cipher, id, 0);
    assert!(live.len() > 3_500 && markers.is_empty());
    advance(&mut model, 1_000);
    let mut live = live;
    loop {
        let frames = notifications(&mut model, &mut cipher);
        if frames.is_empty() {
            break;
        }
        for frame in frames {
            let Some(FilePacket::Data(chunk)) = parse_file_packet(&frame) else {
                panic!("expected live recording data");
            };
            assert_eq!(chunk.offset as usize, live.len());
            live.extend(chunk.data);
        }
    }

    control(&mut model, "press_record");
    let replies = notifications(&mut model, &mut cipher);
    assert_eq!(
        parse_file_packet(&replies[0]),
        Some(FilePacket::End { is_complete: false })
    );
    let stopped = STOP_RECORDING.parse_reply(&replies[1]).unwrap();
    assert_eq!(stopped.session_id, id);
    let (file, markers) = transfer(&mut model, &mut cipher, id, stopped.file_size);
    assert_eq!(
        markers,
        [
            FilePacket::End { is_complete: true },
            FilePacket::Done { session_id: id }
        ]
    );
    assert_eq!(file.len(), stopped.file_size as usize);
    assert!(file.starts_with(&live));
    assert!(parse_audio_header(&file).unwrap().crc_matches);
    let audio = decrypt_audio(&file, key.to_pkcs8_der().unwrap().as_bytes()).unwrap();
    check_ogg(&audio).unwrap();
    assert_eq!(ogg_duration_seconds(&audio).unwrap(), 3.1);

    model.disconnect();
    let new_key = PrivateKey::new(&mut SysRng, 2048).unwrap();
    let mut cipher = open(&mut model, &new_key);
    let (rekeyed, _) = transfer(&mut model, &mut cipher, id, stopped.file_size);
    assert_ne!(file, rekeyed);
    assert_eq!(
        decrypt_audio(&rekeyed, new_key.to_pkcs8_der().unwrap().as_bytes()).unwrap(),
        audio
    );
}

#[test]
fn settings_and_duplicate_list_packets_follow_the_device_contract() {
    let mut model = Model::new(json!({
        "now": EPOCH, "recordingSeconds": [1, 1, 1, 1, 1, 1, 1, 1], "repeatListPackets": true
    }))
    .unwrap();
    let mut client = open(&mut model, client_key());
    write(
        &mut model,
        &mut client,
        8,
        &commands::write_setting_payload(27, 2),
    );
    let replies = notifications(&mut model, &mut client);
    assert_eq!(SETTING.parse_reply(&replies[0]).unwrap().value, 2);
    write(
        &mut model,
        &mut client,
        8,
        &commands::read_setting_payload(1024),
    );
    let replies = notifications(&mut model, &mut client);
    assert_eq!(SETTING.parse_reply(&replies[0]).unwrap().value, u32::MAX);

    write(
        &mut model,
        &mut client,
        26,
        &commands::list_recordings_payload(12),
    );
    let replies = notifications(&mut model, &mut client);
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[0], replies[1]);
    assert_eq!(replies[2], replies[3]);
    let first = LIST_RECORDINGS.parse_reply(&replies[0]).unwrap();
    let last = LIST_RECORDINGS.parse_reply(&replies[2]).unwrap();
    assert_eq!(
        (
            first.request_id,
            first.total,
            first.index,
            first.entries.len()
        ),
        (12, 8, 0, 7)
    );
    assert_eq!(
        (last.request_id, last.total, last.index, last.entries.len()),
        (12, 8, 7, 1)
    );
    assert!(first.entries[6].session_id < last.entries[0].session_id);

    model.execute("set_usb_disk", json!({"on":true})).unwrap();
    write(
        &mut model,
        &mut client,
        26,
        &commands::list_recordings_payload(13),
    );
    assert!(model.drain().is_empty());
    write(&mut model, &mut client, 20, &[1, 0]);
    let replies = notifications(&mut model, &mut client);
    assert_eq!(
        commands::START_RECORDING
            .parse_reply(&replies[0])
            .unwrap()
            .status,
        2
    );
}

#[test]
fn live_transfer_ends_on_pause_and_a_lost_link_saves_the_paused_recording() {
    let mut model = model();
    let mut client = open(&mut model, client_key());
    control(&mut model, "press_record");
    let id = model.status()["recording"]["sessionId"].as_u64().unwrap() as u32;
    notifications(&mut model, &mut client);
    advance(&mut model, 2_000);
    let (prefix, _) = transfer(&mut model, &mut client, id, 0);
    assert!(!prefix.is_empty());

    control(&mut model, "pause");
    let frames = notifications(&mut model, &mut client);
    assert_eq!(
        parse_file_packet(&frames[0]),
        Some(FilePacket::End { is_complete: false })
    );
    assert_eq!(command_of(&frames[1]), Some(21));
    assert_eq!(model.status()["recording"]["state"], "paused");

    model.drop_link();
    assert_eq!(model.status()["recordings"], json!([id]));
    assert!(model.status()["recording"].is_null());
    let events = model.events(0);
    let lost = events
        .iter()
        .position(|event| event["kind"] == "disconnected")
        .unwrap();
    assert_eq!(events[lost]["reason"], "the device went out of range");
    assert_eq!(events[lost + 1]["state"], "stopped");
    assert_eq!(events[lost + 1]["sessionId"], id);
}
