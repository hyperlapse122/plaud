use plaud_sdk::{Gatt, PlaudClient, PlaudError};
use plaud_testing::TestLink;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Weak,
};

enum DuringTransfer {
    None,
    Cancel(Weak<PlaudClient>),
    PressRecord(Weak<PlaudClient>),
}

struct Adapter {
    link: Arc<TestLink>,
    action: DuringTransfer,
    fired: AtomicBool,
}

impl Gatt for Adapter {
    fn write(&self, data: Vec<u8>) -> bool {
        self.link.write(data)
    }

    fn receive(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        let client = match &self.action {
            DuringTransfer::None => None,
            DuringTransfer::Cancel(client) | DuringTransfer::PressRecord(client) => {
                client.upgrade()
            }
        };
        if client
            .as_ref()
            .is_some_and(|client| client.progress().is_some_and(|p| p.received > 0))
            && !self.fired.swap(true, Ordering::SeqCst)
        {
            match &self.action {
                DuringTransfer::Cancel(_) => client.unwrap().cancel(),
                DuringTransfer::PressRecord(_) => command(&self.link, "press_record", "{}"),
                DuringTransfer::None => unreachable!(),
            }
        }
        self.link.receive(timeout_ms)
    }

    fn elapsed_ms(&self) -> u64 {
        self.link.elapsed_ms()
    }

    fn disconnect(&self) {
        self.link.disconnect();
    }
}

fn command(link: &TestLink, method: &str, params: &str) {
    let reply = link.command(method.into(), params.into());
    assert!(!reply.contains("error"), "{reply}");
}

fn connect(
    client: &Arc<PlaudClient>,
    link: &Arc<TestLink>,
    action: DuringTransfer,
) -> plaud_sdk::DeviceStatus {
    client
        .connect_test(Box::new(Adapter {
            link: link.clone(),
            action,
            fired: AtomicBool::new(false),
        }))
        .unwrap()
}

fn setup(options: &str) -> (tempfile::TempDir, Arc<PlaudClient>, Arc<TestLink>) {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let link = Arc::new(TestLink::local(options.into()).unwrap());
    (folder, client, link)
}

#[test]
fn already_running_recording_is_visible_when_connecting() {
    let (_folder, client, link) = setup(r#"{"now":1700000000000,"recordingSeconds":[]}"#);
    command(&link, "press_record", "{}");
    command(&link, "advance_time", r#"{"milliseconds":2000}"#);
    let state = connect(&client, &link, DuringTransfer::None);
    assert_eq!(state.phase, "recording");
    assert_ne!(state.session_id, 0);
    assert!(client.recordings().unwrap().is_empty());
    client.stop_recording().unwrap();
    client.auto_sync().unwrap();
    let items = client.recordings().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].session_id, state.session_id);
    assert!(items[0].downloaded);
}

#[test]
fn button_events_follow_start_and_stop_and_allow_sync() {
    let (_folder, client, link) = setup(r#"{"now":1700000000000,"recordingSeconds":[]}"#);
    connect(&client, &link, DuringTransfer::None);
    command(&link, "press_record", "{}");
    let started = (0..8).find_map(|_| client.poll(50).unwrap()).unwrap();
    assert_eq!(started.phase, "recording");
    command(&link, "advance_time", r#"{"milliseconds":3000}"#);
    command(&link, "press_record", "{}");
    let stopped = (0..8).find_map(|_| client.poll(50).unwrap()).unwrap();
    assert_eq!(stopped.phase, "idle");
    client.auto_sync().unwrap();
    let item = &client.recordings().unwrap()[0];
    assert_eq!(item.session_id, started.session_id);
    assert!(item.downloaded && item.playback_path.is_some());
    assert_eq!(item.seconds, 3);
}

#[test]
fn cancel_sync_keeps_partial_and_leaves_later_entries_pending() {
    let (_folder, client, link) = setup(r#"{"now":1700000000000,"recordingSeconds":[12,12]}"#);
    connect(
        &client,
        &link,
        DuringTransfer::Cancel(Arc::downgrade(&client)),
    );
    assert!(matches!(client.auto_sync(), Err(PlaudError::Cancelled)));
    assert!(client.progress().is_none());
    let pending = client.recordings().unwrap();
    assert_eq!(pending.len(), 2);
    assert!(pending.iter().all(|entry| !entry.downloaded));
    assert_eq!(
        pending
            .iter()
            .filter(|entry| entry.partial_bytes > 0)
            .count(),
        1
    );
    client.auto_sync().unwrap();
    assert!(client
        .recordings()
        .unwrap()
        .iter()
        .all(|entry| entry.downloaded));
}

#[test]
fn button_recording_interrupts_download_and_explicit_sync_resumes_it() {
    let (_folder, client, link) = setup(r#"{"now":1700000000000,"recordingSeconds":[12]}"#);
    connect(
        &client,
        &link,
        DuringTransfer::PressRecord(Arc::downgrade(&client)),
    );
    assert!(client.auto_sync().is_err());
    assert!(client.progress().is_none());
    let started = (0..8).find_map(|_| client.poll(50).unwrap()).unwrap();
    assert_eq!(started.phase, "recording");
    command(&link, "advance_time", r#"{"milliseconds":3000}"#);
    command(&link, "press_record", "{}");
    assert_eq!(
        (0..8).find_map(|_| client.poll(50).unwrap()).unwrap().phase,
        "idle"
    );
    let pending = client.recordings().unwrap();
    assert_eq!(pending.len(), 2);
    assert!(pending.iter().any(|entry| entry.partial_bytes > 0));
    client.auto_sync().unwrap();
    assert!(client
        .recordings()
        .unwrap()
        .iter()
        .all(|entry| entry.downloaded));
}

#[test]
fn signing_out_forgets_identity_without_deleting_downloaded_audio() {
    let (_folder, client, link) = setup(r#"{"now":1700000000000,"recordingSeconds":[3]}"#);
    connect(&client, &link, DuringTransfer::None);
    client.auto_sync().unwrap();
    let path = client.recordings().unwrap()[0]
        .playback_path
        .clone()
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    client.sign_out().unwrap();
    assert!(client.export_secrets().is_none());
    assert!(client.saved_serial().is_none());
    assert!(matches!(client.recordings(), Err(PlaudError::SignedOut)));
    assert_eq!(std::fs::read(path).unwrap(), before);
}

#[test]
fn missing_response_key_is_rejected_before_sign_in() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let error = client
        .sign_in(
            "simulated@example.invalid".into(),
            "synthetic-password".into(),
            String::new(),
        )
        .unwrap_err();
    assert!(matches!(error, PlaudError::Account { .. }));
    assert!(error.to_string().to_lowercase().contains("key"));
    assert!(client.export_secrets().is_none());
}

#[test]
fn changed_settings_are_read_back_from_the_recorder() {
    let (_folder, client, link) = setup(r#"{"now":1700000000000,"recordingSeconds":[]}"#);
    connect(&client, &link, DuringTransfer::None);
    client.set_battery_mode(1).unwrap();
    client.set_beacon(true).unwrap();
    client.set_device_name("책상 녹음기".into()).unwrap();
    client.set_usb_disk(true).unwrap();
    assert!(client
        .set_device_name("열두 글자를 넘는 긴 이름입니다".into())
        .is_err());
    let state = client.refresh().unwrap();
    assert_eq!(state.battery_mode, Some(1));
    assert_eq!(state.beacon, Some(true));
    assert_eq!(state.name, "책상 녹음기");
}

fn synthetic_owner() -> serde_json::Value {
    use aws_lc_rs::{
        encoding::{AsDer, Pkcs8V1Der, PublicKeyX509Der},
        rsa::{KeyPair, KeySize},
        signature::KeyPair as _,
    };
    let key = KeyPair::generate(KeySize::Rsa2048).unwrap();
    let private: Pkcs8V1Der = key.as_der().unwrap();
    let public: PublicKeyX509Der = key.public_key().as_der().unwrap();
    serde_json::json!({
        "account": {
            "account_id": "synthetic-owner",
            "public_key_der": public.as_ref(),
            "private_key_der": private.as_ref(),
            "session": {"api_origin":"https://api.plaud.ai","access_token":"synthetic-token","response_key":format!("{}=", "A".repeat(43))}
        },
        "device": {"serial":"8810000000000001","signature":[5,6]}
    })
}

#[test]
fn discovery_accepts_only_the_supported_protocol() {
    let mut ad = plaud_protocol::NoteProAdvertisement {
        serial: "8810000000000001".into(),
        project_code: 881,
        version_code: 67585,
        protocol_version: 20,
        bound: Some(true),
    };
    for version in [19, 20, 21] {
        ad.protocol_version = version;
        let bytes = plaud_protocol::encode_note_pro_advertisement(&ad).unwrap();
        let nearby = plaud_sdk::note_pro(bytes.to_vec());
        assert_eq!(nearby.is_some(), version == 20);
    }
}

#[test]
fn stored_owner_uses_cached_signature_and_downloads_every_device_file() {
    let (folder, client, link) =
        setup(r#"{"accountId":"synthetic-owner","recordingSeconds":[3,8]}"#);
    let saved = synthetic_owner();
    client
        .restore_secrets(serde_json::to_vec(&saved).unwrap())
        .unwrap();
    let mut ad = plaud_protocol::NoteProAdvertisement {
        serial: client.saved_serial().unwrap(),
        project_code: 881,
        version_code: 67585,
        protocol_version: 20,
        bound: Some(false),
    };
    let connect_owner = |link: Arc<TestLink>, ad: &plaud_protocol::NoteProAdvertisement| {
        client.connect(
            Box::new(Adapter {
                link,
                action: DuringTransfer::None,
                fired: AtomicBool::new(false),
            }),
            plaud_protocol::encode_note_pro_advertisement(ad)
                .unwrap()
                .to_vec(),
            false,
        )
    };
    let unbound = Arc::new(TestLink::local(r#"{"bound":false}"#.into()).unwrap());
    assert!(matches!(
        connect_owner(unbound, &ad),
        Err(PlaudError::RegistrationRequired)
    ));
    ad.bound = Some(true);
    let status = connect_owner(link, &ad).unwrap();
    assert_eq!(status.name, "Plaud Note Pro");
    assert_eq!(
        (status.firmware, status.battery, status.charging),
        (67585, Some(82), false)
    );
    let before = client.recordings().unwrap();
    assert_eq!(before.len(), 2);
    assert!(before.iter().all(|file| file.on_device && !file.downloaded));
    client.auto_sync().unwrap();
    let after = client.recordings().unwrap();
    assert_eq!(after.len(), before.len());
    for entry in after {
        assert!(before
            .iter()
            .any(|remote| remote.session_id == entry.session_id));
        assert!(entry.downloaded && entry.on_device);
        let path = std::path::PathBuf::from(entry.playback_path.unwrap());
        assert!(path
            .canonicalize()
            .unwrap()
            .starts_with(folder.path().canonicalize().unwrap()));
        let duration = plaud_library::ogg_duration_seconds(&std::fs::read(path).unwrap()).unwrap();
        assert!(duration == 3.0 || duration == 8.0);
    }
    client.disconnect();
}

#[test]
fn sign_out_removes_restored_owner_from_the_public_sdk() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let saved = synthetic_owner();
    client
        .restore_secrets(serde_json::to_vec(&saved).unwrap())
        .unwrap();
    let mut damaged = saved.clone();
    damaged["account"]["private_key_der"] = serde_json::json!([]);
    assert!(client
        .restore_secrets(serde_json::to_vec(&damaged).unwrap())
        .is_err());
    assert!(client.export_secrets().is_some());
    assert_eq!(client.saved_serial().as_deref(), Some("8810000000000001"));
    let owner_dir = folder
        .path()
        .join(plaud_library::sha256(b"synthetic-owner"));
    let library = plaud_library::RecordingLibrary::open(owner_dir).unwrap();
    let audio = plaud_library::synthetic_ogg(1);
    let id = 1_798_264_800;
    let size = audio.len() as u32;
    library.append_chunk(id, size, 0, &audio).unwrap();
    library.finish(id, size, &[]).unwrap();
    let path = client.recordings().unwrap()[0]
        .playback_path
        .clone()
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), audio);
    client.sign_out().unwrap();
    assert!(client.export_secrets().is_none());
    assert!(client.saved_serial().is_none());
    assert!(matches!(client.recordings(), Err(PlaudError::SignedOut)));
    assert_eq!(std::fs::read(path).unwrap(), audio);
}

#[test]
fn sync_preserves_playable_audio_when_another_recording_reuses_the_id() {
    let (_folder, client, initial) = setup(r#"{"now":1700000000000,"recordingSeconds":[1]}"#);
    connect(&client, &initial, DuringTransfer::None);
    client.auto_sync().unwrap();
    let original = client.recordings().unwrap().pop().unwrap();
    let path = original.playback_path.unwrap();
    let audio = std::fs::read(&path).unwrap();
    client.disconnect();
    let other = Arc::new(
        TestLink::local(r#"{"now":1700000000000,"recordingSeconds":[2]}"#.into()).unwrap(),
    );
    connect(&client, &other, DuringTransfer::None);
    let remote = client.recordings().unwrap().pop().unwrap();
    assert_eq!(remote.session_id, original.session_id);
    assert!(remote.size > original.size && !remote.downloaded);
    assert!(
        matches!(client.auto_sync(), Err(PlaudError::Library { reason }) if reason == plaud_library::LibraryError::RecordingChanged.to_string())
    );
    assert_eq!(std::fs::read(&path).unwrap(), audio);
    assert!(client.deletable().unwrap().is_empty());
    client.disconnect();
    let saved = client.recordings().unwrap().pop().unwrap();
    assert_eq!(
        (saved.session_id, saved.size),
        (original.session_id, original.size)
    );
    assert!(saved.downloaded && !saved.on_device);
}

#[test]
fn renamed_and_purged_copies_survive_reopening_and_sync() {
    let (folder, client, link) = setup(r#"{"now":1700000000000,"recordingSeconds":[3,6]}"#);
    connect(&client, &link, DuringTransfer::None);
    client.auto_sync().unwrap();
    let entries = client.recordings().unwrap();
    let (older, newer) = (entries[1].session_id, entries[0].session_id);
    client.rename(older, "팀 회의 / 3월".into()).unwrap();
    let path = client.recordings().unwrap()[1]
        .playback_path
        .clone()
        .unwrap();
    assert!(path.ends_with(" 팀 회의 3월.ogg"));
    let audio = std::fs::read(&path).unwrap();
    client.trash(older).unwrap();
    assert!(!std::path::Path::new(&path).exists());
    client.restore(older).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), audio);
    client.trash(newer).unwrap();
    client.empty_trash().unwrap();
    let directory = folder.path().join("simulation");
    for name in [
        format!("originals/{newer}.bin"),
        format!("trash/{newer}.bin"),
        format!("trash/{newer}.ogg"),
    ] {
        assert!(!directory.join(name).exists());
    }
    assert!(!std::path::Path::new(entries[0].playback_path.as_ref().unwrap()).exists());
    client.auto_sync().unwrap();
    let library = plaud_library::RecordingLibrary::open(directory).unwrap();
    let restored = library.get(older).unwrap().unwrap();
    assert_eq!(restored.title.as_deref(), Some("팀 회의 3월"));
    assert_eq!(restored.state, plaud_library::RecordingState::Stored);
    assert_eq!(
        library.get(newer).unwrap().unwrap().state,
        plaud_library::RecordingState::Purged
    );
    assert_eq!(client.recordings().unwrap().len(), 2);
    assert_eq!(client.deletable().unwrap(), [older]);
}
