use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
};

use getrandom::SysRng;
use plaud_library::{
    check_ogg, decrypt_audio, encode_ogg_opus, ogg_duration_seconds, playable_prefix, AudioProblem,
};
use plaud_model::Model;
use plaud_protocol::{
    commands::{self, setting},
    read_note_pro_advertisement, BatteryInfo, Credentials, Error, LiveChunks, RecordingChunk,
    RecordingEntry, Session, Transport, GATT_NOTIFY_UUID, GATT_WRITE_UUID,
};
use rsa::{
    pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding},
    PrivateKey,
};
use serde_json::{json, Value};

const EPOCH: u64 = 1_800_000_000_000;
const ACCOUNT: &str = "synthetic-parity-account";
const SIGNATURE: &str = "c3ludGhldGljLXBhcmVudC1zaWduYXR1cmU";

fn credentials() -> &'static Credentials {
    static CREDENTIALS: OnceLock<Credentials> = OnceLock::new();
    CREDENTIALS.get_or_init(|| {
        let key = PrivateKey::new(&mut SysRng, 2048).unwrap();
        Credentials::from_pem(
            ACCOUNT.into(),
            SIGNATURE,
            &key.to_public_key()
                .to_public_key_pem(LineEnding::LF)
                .unwrap(),
            &key.to_pkcs8_pem(LineEnding::LF).unwrap(),
        )
        .unwrap()
    })
}

#[derive(Clone)]
struct Device(Arc<Mutex<Model>>);

impl Device {
    fn new(mut options: Value) -> Self {
        options["now"] = json!(EPOCH);
        options["accountId"] = json!(ACCOUNT);
        Self(Arc::new(Mutex::new(Model::new(options).unwrap())))
    }

    fn open(&self) -> Session {
        self.open_as(credentials()).unwrap()
    }

    fn open_as(&self, account: &Credentials) -> Result<Session, Error> {
        self.0.lock().unwrap().connect().unwrap();
        Session::open(
            Box::new(Link {
                device: self.clone(),
                pending: VecDeque::new(),
            }),
            account,
        )
    }

    fn execute(&self, method: &str, params: Value) {
        self.0.lock().unwrap().execute(method, params).unwrap();
    }

    fn advance(&self, milliseconds: u64) {
        self.execute("advance_time", json!({"milliseconds": milliseconds}));
    }

    fn status(&self) -> Value {
        self.0.lock().unwrap().status()
    }
}

struct Link {
    device: Device,
    pending: VecDeque<Vec<u8>>,
}

impl Transport for Link {
    fn write(&mut self, characteristic: &str, data: &[u8]) -> Result<(), String> {
        assert_eq!(characteristic, GATT_WRITE_UUID);
        self.device.0.lock().unwrap().write(data)
    }

    fn read(&mut self, _timeout_ms: u32) -> Result<Option<(String, Vec<u8>)>, String> {
        let mut model = self.device.0.lock().unwrap();
        if !model.connected() {
            return Err("simulated link lost".into());
        }
        if self.pending.is_empty() {
            self.pending.extend(model.drain());
            if !model.connected() {
                return Err("simulated link lost".into());
            }
        }
        Ok(self
            .pending
            .pop_front()
            .map(|packet| (GATT_NOTIFY_UUID.into(), packet)))
    }

    fn disconnect(&mut self) {
        self.device.0.lock().unwrap().disconnect();
    }
}

fn download(session: &mut Session, entry: RecordingEntry, start: u32) -> Vec<u8> {
    let mut file = Vec::new();
    for chunk in session.read_recording(entry, start).unwrap() {
        let chunk = chunk.unwrap();
        assert_eq!(chunk.session_id, entry.session_id);
        assert_eq!(chunk.offset as usize, start as usize + file.len());
        assert!(!chunk.data.is_empty());
        file.extend(chunk.data);
    }
    assert_eq!(file.len(), (entry.size - start) as usize);
    file
}

fn audio_duration(file: &[u8]) -> f64 {
    let audio = decrypt_audio(file, &credentials().private_key_der).unwrap();
    check_ogg(&audio).unwrap();
    ogg_duration_seconds(&audio).unwrap()
}

fn clear_open_event(session: &mut Session) {
    let event = session.poll_event(0).unwrap().unwrap();
    assert_eq!(commands::command_of(&event), Some(commands::FEATURES));
}

#[test]
fn empty_list_becomes_a_recording_with_only_unpaused_audio() {
    let device = Device::new(json!({"recordingSeconds": []}));
    let mut session = device.open();
    assert!(session.list_recordings().unwrap().is_empty());
    let started = session.start_recording().unwrap();
    assert_eq!(started.status, 0);
    assert_eq!(session.list_recordings(), Err(Error::RecordingActive));

    device.advance(4_000);
    assert_eq!(
        session
            .pause_recording(started.session_id + 1)
            .unwrap()
            .status,
        2
    );
    assert_eq!(
        session.pause_recording(started.session_id).unwrap().status,
        0
    );
    device.advance(60_000);
    assert_eq!(
        session.resume_recording(started.session_id).unwrap().status,
        0
    );
    device.advance(3_000);
    let stopped = session.stop_recording().unwrap();

    let entries = session.list_recordings().unwrap();
    assert_eq!(
        entries,
        [RecordingEntry {
            session_id: started.session_id,
            size: stopped.file_size,
        }]
    );
    assert_eq!(audio_duration(&download(&mut session, entries[0], 0)), 7.0);
}

#[test]
fn sdk_recording_transitions_drive_hardware_status() {
    let device = Device::new(json!({"bound": false, "charging": true, "recordingSeconds": []}));
    assert_eq!(device.status()["hardware"]["display"]["mode"], "setup");
    device.advance(5_000);
    let mut session = device.open();
    assert_eq!(device.status()["hardware"]["display"]["mode"], "charging");
    device.advance(5_000);

    let started = session.start_recording().unwrap();
    assert_eq!(started.status, 0);
    assert_eq!(device.status()["hardware"]["display"]["mode"], "recording");
    assert_eq!(device.status()["hardware"]["hapticCount"], 1);
    device.advance(5_000);
    assert_ne!(session.start_recording().unwrap().status, 0);
    assert_eq!(device.status()["hardware"]["indicator"], "whiteBlink");
    assert_eq!(device.status()["hardware"]["hapticCount"], 1);

    assert_eq!(
        session.pause_recording(started.session_id).unwrap().status,
        0
    );
    device.advance(5_000);
    assert_ne!(
        session
            .resume_recording(started.session_id + 1)
            .unwrap()
            .status,
        0
    );
    assert_eq!(device.status()["hardware"]["display"]["awake"], false);
    assert_eq!(
        session.resume_recording(started.session_id).unwrap().status,
        0
    );
    device.advance(250);
    assert_eq!(
        device.status()["hardware"]["display"],
        json!({ "awake": true, "mode": "recording", "elapsedMs": 5_250 }),
    );
    device.execute("press_highlight", json!({}));
    assert_eq!(device.status()["hardware"]["highlights"], 1);
    assert_eq!(device.status()["hardware"]["hapticCount"], 2);
    session.stop_recording().unwrap();
    assert_eq!(device.status()["hardware"]["hapticCount"], 4);
    assert_eq!(device.status()["hardware"]["indicator"], "greenBolt");

    let started = session.start_recording().unwrap();
    assert_eq!(
        session.pause_recording(started.session_id).unwrap().status,
        0
    );
    device.advance(5_000);
    device.execute("drop_link", json!({}));
    assert!(device.status()["recording"].is_null());
    assert_eq!(device.status()["hardware"]["display"]["mode"], "charging");
    assert_eq!(device.status()["hardware"]["hapticCount"], 5);
}

#[test]
fn downloads_playable_audio_from_zero_and_an_unaligned_offset() {
    let device = Device::new(json!({"recordingSeconds": [12]}));
    let mut session = device.open();
    let list = session.list_recordings().unwrap();
    assert_eq!(list.len(), 1);
    let file = download(&mut session, list[0], 0);
    assert_eq!(audio_duration(&file), 12.0);
    assert_eq!(download(&mut session, list[0], 1000), file[1000..]);
}

#[test]
fn deletion_removes_only_the_selected_recording_after_reconnect() {
    let device = Device::new(json!({"recordingSeconds": [3, 5]}));
    let mut session = device.open();
    let entries = session.list_recordings().unwrap();
    assert_eq!(entries.len(), 2);
    session.delete_recording(entries[0].session_id).unwrap();
    assert_eq!(
        device.status()["recordings"],
        json!([entries[1].session_id])
    );
    session.close();
    assert_eq!(device.open().list_recordings().unwrap(), [entries[1]]);
}

#[test]
fn hardware_buttons_publish_recording_ids_and_state_in_order() {
    let device = Device::new(json!({"recordingSeconds": []}));
    let mut session = device.open();
    clear_open_event(&mut session);
    assert!(device
        .0
        .lock()
        .unwrap()
        .execute("pause", json!({}))
        .is_err());
    device.execute("press_record", json!({}));
    let started = session.poll_event(50).unwrap().unwrap();
    let id = commands::START_RECORDING
        .parse_reply(&started)
        .unwrap()
        .session_id;

    assert!(device
        .0
        .lock()
        .unwrap()
        .execute("resume", json!({}))
        .is_err());
    device.advance(1_000);
    device.execute("pause", json!({}));
    let paused = session.poll_event(50).unwrap().unwrap();
    let paused = commands::PAUSE_RECORDING.parse_reply(&paused).unwrap();
    assert_eq!((paused.session_id, paused.status), (id, 0));
    assert_eq!(device.status()["recording"]["state"], "paused");

    device.execute("resume", json!({}));
    let resumed = session.poll_event(50).unwrap().unwrap();
    let resumed = commands::RESUME_RECORDING.parse_reply(&resumed).unwrap();
    assert_eq!((resumed.session_id, resumed.status), (id, 0));
    assert_eq!(device.status()["recording"]["state"], "recording");
    device.advance(500);
    device.execute("press_record", json!({}));
    let stopped = session.poll_event(50).unwrap().unwrap();
    let stopped = commands::STOP_RECORDING.parse_reply(&stopped).unwrap();
    assert_eq!(stopped.session_id, id);
    assert!(device.status()["recording"].is_null());
    assert_eq!(device.status()["recordings"], json!([id]));
    assert_eq!(session.poll_event(0).unwrap(), None);
}

#[test]
fn recording_faults_refuse_start_and_resume_without_changing_state() {
    for (fault, status) in [
        ("storage_full", 1),
        ("microphone", 3),
        ("battery_empty", 7),
        ("updating", 8),
    ] {
        let device = Device::new(json!({"recordingSeconds": []}));
        let mut session = device.open();
        device.execute("set_fault", json!({"fault": fault}));
        assert_eq!(session.start_recording().unwrap().status, status, "{fault}");
        assert!(device.status()["recording"].is_null(), "{fault}");

        device.execute("set_fault", json!({"fault": null}));
        let started = session.start_recording().unwrap();
        assert_eq!(started.status, 0);
        device.advance(1_000);
        assert_eq!(
            session.pause_recording(started.session_id).unwrap().status,
            0
        );
        device.execute("set_fault", json!({"fault": fault}));
        assert_eq!(
            session.resume_recording(started.session_id).unwrap().status,
            status,
            "{fault}"
        );
        device.advance(1_000);
        assert_eq!(
            device.status()["recording"],
            json!({
                "sessionId": started.session_id, "state": "paused", "seconds": 1.0,
            }),
            "{fault}"
        );

        device.execute("set_fault", json!({"fault": null}));
        assert_eq!(
            session.resume_recording(started.session_id).unwrap().status,
            0
        );
        assert_eq!(device.status()["recording"]["state"], "recording");
    }
}

#[test]
fn resetting_find_my_restarts_the_device_and_saves_its_recording() {
    let device = Device::new(json!({"recordingSeconds": []}));
    let mut session = device.open();
    clear_open_event(&mut session);
    assert_eq!(session.write_setting(setting::FIND_MY, 2).unwrap().value, 2);
    assert_eq!(session.read_setting(setting::FIND_MY).unwrap().value, 2);
    let id = session.start_recording().unwrap().session_id;
    device.advance(3_000);
    session.reset_find_my().unwrap();
    assert!(matches!(session.poll_event(0), Err(Error::Disconnected(_))));
    assert!(session.is_closed());
    let mut replacement = device.open();
    assert_eq!(replacement.read_setting(setting::FIND_MY).unwrap().value, 0);
    let entries = replacement.list_recordings().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].session_id, id);
    assert_eq!(
        audio_duration(&download(&mut replacement, entries[0], 0)),
        3.0
    );
}

#[test]
fn losing_the_link_aborts_live_transfer_but_the_recording_continues() {
    let device = Device::new(json!({"recordingSeconds": []}));
    let mut session = device.open();
    let id = session.start_recording().unwrap().session_id;
    device.advance(2_100);
    let mut live = session
        .stream_recording(RecordingEntry {
            session_id: id,
            size: 0,
        })
        .unwrap();
    let first = live.next().unwrap().unwrap();
    assert_eq!((first.session_id, first.offset), (id, 0));
    assert!(!first.data.is_empty());
    device.execute("drop_link", json!({}));
    assert!(matches!(live.next(), Some(Err(Error::Disconnected(_)))));
    assert_eq!(live.next(), None);
    drop(live);
    assert!(session.is_closed());
    assert_eq!(device.status()["recording"]["state"], "recording");
    let mut replacement = device.open();
    assert_eq!(replacement.get_state().unwrap().session_id, id);
    device.advance(1_000);
    let stopped = replacement.stop_recording().unwrap();
    assert_eq!(stopped.session_id, id);
    let recorded = replacement.list_recordings().unwrap();
    assert_eq!(
        audio_duration(&download(&mut replacement, recorded[0], 0)),
        3.1
    );
}

#[test]
fn starting_a_recording_aborts_an_unfinished_download() {
    let device = Device::new(json!({"recordingSeconds": [5]}));
    let mut session = device.open();
    let entry = session.list_recordings().unwrap()[0];
    let mut transfer = session.read_recording(entry, 0).unwrap();
    let first = transfer.next().unwrap().unwrap();
    assert_eq!(first.offset, 0);
    device.execute("press_record", json!({}));
    let mut delivered = first.data.len();
    loop {
        match transfer.next() {
            Some(Ok(chunk)) => {
                delivered += chunk.data.len();
                assert!(delivered < entry.size as usize);
            }
            Some(Err(Error::TransferAborted)) => break,
            other => panic!("expected an aborted transfer, got {other:?}"),
        }
    }
    assert_eq!(transfer.next(), None);
    drop(transfer);

    let recording = session.get_state().unwrap().session_id;
    assert_ne!(recording, 0);
    assert_ne!(recording, entry.session_id);
    assert_eq!(session.stop_recording().unwrap().session_id, recording);
    assert_eq!(audio_duration(&download(&mut session, entry, 0)), 5.0);
}

#[test]
fn drop_during_download_fails_the_transfer_and_reopening_can_read_it() {
    let device = Device::new(json!({"recordingSeconds": [5]}));
    let mut session = device.open();
    let entry = session.list_recordings().unwrap()[0];
    let mut transfer = session.read_recording(entry, 0).unwrap();
    let head = transfer.next().unwrap().unwrap();
    assert_eq!(head.offset, 0);
    assert!(!head.data.is_empty());
    device.execute("drop_link", json!({}));
    let Some(Err(error @ Error::Disconnected(_))) = transfer.next() else {
        panic!("the active transfer should report the lost link");
    };
    drop(transfer);
    assert_eq!(session.closed_error(), Some(&error));
    assert_eq!(session.get_battery(), Err(error));

    let mut replacement = device.open();
    let file = download(&mut replacement, entry, 0);
    assert!(file.starts_with(&head.data));
    assert_eq!(audio_duration(&file), 5.0);
}

#[test]
fn live_capture_holds_the_last_complete_page_until_it_cannot_be_final() {
    let device = Device::new(json!({"recordingSeconds": []}));
    let mut session = device.open();
    let id = session.start_recording().unwrap().session_id;
    device.advance(3_000);
    let mut live = session
        .stream_recording(RecordingEntry {
            session_id: id,
            size: 0,
        })
        .unwrap();
    let mut held_prefix = Vec::new();
    let key = &credentials().private_key_der;
    loop {
        held_prefix.extend(live.next().unwrap().unwrap().data);
        if playable_prefix(&held_prefix, key)
            .unwrap()
            .is_some_and(|audio| ogg_duration_seconds(&audio).unwrap() == 2.0)
        {
            break;
        }
    }

    device.execute("press_record", json!({}));
    let mut remaining = 0;
    loop {
        match live.next() {
            Some(Ok(chunk)) => remaining += chunk.data.len(),
            Some(Err(Error::TransferAborted)) => break,
            other => panic!("expected an aborted live transfer, got {other:?}"),
        }
    }
    assert_eq!(remaining, 0);
    drop(live);
    let entry = session.list_recordings().unwrap()[0];
    let finished = download(&mut session, entry, 0);
    assert!(finished.starts_with(&held_prefix));
    assert_eq!(audio_duration(&finished), 3.0);
}

#[test]
fn unbound_device_accepts_the_first_account_and_refuses_another() {
    let device = Device::new(json!({"bound": false}));
    let bound = || {
        read_note_pro_advertisement(&device.0.lock().unwrap().advertisement())
            .unwrap()
            .bound
    };
    assert_eq!(bound(), Some(false));
    device.open().close();
    assert_eq!(bound(), Some(true));

    let mut other = credentials().clone();
    other.account_id = "different-parity-account".into();
    assert!(matches!(
        device.open_as(&other),
        Err(Error::AccountRejected)
    ));
    assert_eq!(bound(), Some(true));
    assert_eq!(device.open().get_battery().unwrap().level, 82);
}

#[test]
fn event_log_describes_the_session_without_account_or_key_material() {
    let device = Device::new(json!({"recordingSeconds": []}));
    let mut session = device.open();
    device.execute("press_record", json!({}));
    let id = session.get_state().unwrap().session_id;
    session.close();

    let events = device.0.lock().unwrap().events(0);
    assert_eq!(events.first().unwrap()["kind"], "connected");
    for (kind, length) in [("command", 35), ("push", 13)] {
        assert!(events.iter().any(|event| {
            event["kind"] == kind && event["id"] == 1 && event["length"] == length
        }));
    }
    assert!(events.iter().any(|event| {
        event["kind"] == "recording" && event["state"] == "recording" && event["sessionId"] == id
    }));
    assert_eq!(events.last().unwrap()["kind"], "disconnected");
    assert_eq!(events.last().unwrap()["reason"], "the phone disconnected");
    let serialized = serde_json::to_string(&events).unwrap();
    for value in [
        ACCOUNT,
        SIGNATURE,
        "synthetic-parent-signature",
        "BEGIN PUBLIC KEY",
    ] {
        assert!(!serialized.contains(value));
    }
}

#[test]
fn charging_push_and_microphone_refusal_are_visible_to_the_session() {
    let device = Device::new(json!({"batteryLevel": 50, "recordingSeconds": []}));
    let mut session = device.open();
    clear_open_event(&mut session);
    assert_eq!(
        session.get_battery().unwrap(),
        BatteryInfo {
            charging: false,
            level: 50
        }
    );
    device.execute("set_charging", json!({"on": true}));
    let event = session.poll_event(50).unwrap().unwrap();
    assert_eq!(
        commands::GET_BATTERY.parse_reply(&event).unwrap(),
        BatteryInfo {
            charging: true,
            level: 50
        }
    );
    device.execute("set_fault", json!({"fault": "microphone"}));
    assert_eq!(session.start_recording().unwrap().status, 3);
    assert!(device.status()["recording"].is_null());
}

#[test]
fn unanswered_account_deadline_is_exact_and_can_be_disabled() {
    let options = [json!({"deadlines": {"handshakeMs": 15_000}}), json!({})];
    let [limited, unlimited] = options.map(Device::new);
    limited.0.lock().unwrap().connect().unwrap();
    unlimited.0.lock().unwrap().connect().unwrap();
    limited.advance(14_999);
    assert_eq!(limited.status()["connection"], "connected");
    limited.advance(1);
    assert_eq!(limited.status()["connection"], "none");
    let events = limited.0.lock().unwrap().events(0);
    assert_eq!(
        events
            .iter()
            .filter(|event| event["kind"] == "disconnected")
            .count(),
        1
    );
    assert!(events.iter().any(|event| {
        event["kind"] == "disconnected"
            && event["reason"] == "the phone named no accepted account in time"
            && event["time"] == EPOCH + 15_000
    }));
    unlimited.advance(75_000);
    assert_eq!(unlimited.status()["connection"], "connected");
}

#[test]
fn rejects_malformed_serials_at_construction() {
    for serial in ["1", "881000000000000G", "88100000000000012"] {
        assert!(Model::new(json!({"serial": serial})).is_err(), "{serial}");
    }
    for serial in ["8810000000000001", "8810B0000000000F"] {
        let device = Model::new(json!({"serial": serial})).unwrap();
        let info = read_note_pro_advertisement(&device.advertisement()).unwrap();
        assert_eq!(info.serial, serial);
    }
}

#[test]
fn corrupt_pages_and_noncontiguous_chunks_are_unplayable() {
    let file = encode_ogg_opus(&[[1, 2, 3]], 48_000).unwrap();
    let valid = playable_prefix(&file, &[]).unwrap().unwrap();
    assert_eq!(ogg_duration_seconds(&valid).unwrap(), 0.02);

    let mut corrupt = file.clone();
    *corrupt.last_mut().unwrap() = 4;
    let mut bytes = Vec::new();
    let mut offsets = LiveChunks::default();
    for part in corrupt.chunks(11) {
        offsets
            .accept(&RecordingChunk {
                session_id: 7,
                offset: bytes.len() as u32,
                data: part.to_vec(),
            })
            .unwrap();
        bytes.extend_from_slice(part);
        if bytes.len() < corrupt.len() {
            assert_eq!(playable_prefix(&bytes, &[]).unwrap(), None);
        } else {
            assert!(matches!(
                playable_prefix(&bytes, &[]),
                Err(AudioProblem::Damaged(reason)) if reason.contains("checksum")
            ));
        }
    }

    let mut offsets = LiveChunks::default();
    let mut chunk = RecordingChunk {
        session_id: 7,
        offset: 5,
        data: file,
    };
    assert_eq!(offsets.accept(&chunk), Err(Error::NoncontiguousRecording));
    chunk.offset = 0;
    offsets.accept(&chunk).unwrap();
}
