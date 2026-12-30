use plaud_host::Emulator;
use plaud_sdk::{Gatt, PlaudClient, PlaudError};
use plaud_testing::TestLink;
use std::{
    fs,
    sync::{Arc, Weak},
};
use tempfile::TempDir;

struct Adapter {
    transport: Arc<TestLink>,
    cancel_after_first: Option<Weak<PlaudClient>>,
}
impl Gatt for Adapter {
    fn write(&self, data: Vec<u8>) -> bool {
        self.transport.write(data)
    }
    fn receive(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        if let Some(client) = self.cancel_after_first.as_ref().and_then(Weak::upgrade) {
            if client.progress().is_some_and(|p| p.received > 0) {
                client.cancel()
            }
        }
        self.transport.receive(timeout_ms)
    }
    fn elapsed_ms(&self) -> u64 {
        self.transport.elapsed_ms()
    }
    fn disconnect(&self) {
        self.transport.disconnect()
    }
}

fn local() -> (TempDir, Arc<PlaudClient>, Arc<TestLink>) {
    let dir = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(dir.path().display().to_string());
    let transport = Arc::new(
        TestLink::local(r#"{"now":1700000000000,"recordingSeconds":[3,6]}"#.into()).unwrap(),
    );
    let status = client
        .connect_test(Box::new(Adapter {
            transport: transport.clone(),
            cancel_after_first: None,
        }))
        .unwrap();
    assert_eq!(status.firmware, 67585);
    assert_eq!(status.battery, Some(82));
    assert!(client.export_secrets().is_none());
    (dir, client, transport)
}

fn command(link: &TestLink, method: &str, params: &str) {
    let result = link.command(method.into(), params.into());
    assert!(!result.contains("error"), "{result}");
}

#[test]
fn button_recording_live_preview_and_saved_audio() {
    let (_dir, client, link) = local();
    command(&link, "press_record", "{}");
    let running = (0..8).find_map(|_| client.poll(20).unwrap()).unwrap();
    assert_eq!(running.phase, "recording");
    command(&link, "advance_time", r#"{"milliseconds":3000}"#);
    let preview = client.monitor(1).unwrap();
    assert!(plaud_library::ogg_duration_seconds(&preview).unwrap() >= 1.0);
    assert_eq!(client.pause_recording().unwrap().phase, "paused");
    assert!(client.set_battery_mode(0).is_err());
    assert_eq!(client.resume_recording().unwrap().phase, "recording");
    command(&link, "advance_time", r#"{"milliseconds":2000}"#);
    assert_eq!(client.stop_recording().unwrap().phase, "idle");
    client.download(running.session_id).unwrap();
    let items = client.recordings().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].seconds, 5);
    let file = fs::read(items[0].playback_path.as_ref().unwrap()).unwrap();
    assert_eq!(plaud_library::ogg_duration_seconds(&file).unwrap(), 5.0);
}

#[test]
fn verified_cleanup_and_local_trash_are_independent() {
    let (_dir, client, _link) = local();
    let id = client.recordings().unwrap()[0].session_id;
    assert!(client.delete_from_device(id).is_err());
    assert!(client.delete_without_copy(id, 1).is_err());
    client.auto_sync().unwrap();
    assert_eq!(client.deletable().unwrap().len(), 2);
    client.rename(id, "Interview".into()).unwrap();
    assert_eq!(client.recordings().unwrap()[0].title, "Interview");
    client.trash(id).unwrap();
    assert!(client.recordings().unwrap()[0].trashed);
    assert!(client.delete_from_device(id).is_err());
    client.restore(id).unwrap();
    client.delete_from_device(id).unwrap();
    let item = &client.recordings().unwrap()[0];
    assert!(!item.on_device && item.downloaded);
    client.trash(id).unwrap();
    client.empty_trash().unwrap();
    assert_eq!(client.recordings().unwrap().len(), 1);
    client.disconnect();
    assert_eq!(client.recordings().unwrap().len(), 1);
    client.sign_out().unwrap();
    assert!(matches!(client.recordings(), Err(PlaudError::SignedOut)));
}

#[test]
fn interrupted_download_resumes_over_a_fresh_websocket() {
    let dir = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(dir.path().display().to_string());
    let host = Emulator::new(r#"{"recordingSeconds":[12]}"#.into()).unwrap();
    let connect = |cancel| {
        let transport = Arc::new(TestLink::remote(host.url(), host.token()).unwrap());
        client
            .connect_test(Box::new(Adapter {
                transport,
                cancel_after_first: if cancel {
                    Some(Arc::downgrade(&client))
                } else {
                    None
                },
            }))
            .unwrap();
    };
    connect(true);
    let id = client.recordings().unwrap()[0].session_id;
    assert!(matches!(client.download(id), Err(PlaudError::Cancelled)));
    let item = &client.recordings().unwrap()[0];
    assert!(item.partial_bytes > 0 && item.partial_bytes < item.size);
    assert!(client.progress().is_none());
    host.command("drop_link".into(), "{}".into()).unwrap();
    assert!(client.refresh().is_err());
    client.disconnect();
    connect(false);
    client.download(id).unwrap();
    assert_eq!(client.deletable().unwrap(), vec![id]);
    let events = host.events(0);
    assert!(events.contains("transfer"));
    assert!(!events.contains(&host.token()));
    client.disconnect();
    host.shutdown();
}

#[test]
fn settings_and_faults_come_from_the_model() {
    let (_dir, client, link) = local();
    assert_eq!(
        client.set_device_name("Meeting room".into()).unwrap().name,
        "Meeting room"
    );
    assert!(client.set_device_name("한".repeat(11)).is_err());
    assert_eq!(client.set_battery_mode(1).unwrap().battery_mode, Some(1));
    assert_eq!(client.set_beacon(true).unwrap().beacon, Some(true));
    command(&link, "set_battery", r#"{"level":18}"#);
    assert_eq!(client.refresh().unwrap().battery, Some(18));
    command(&link, "set_fault", r#"{"fault":"storage_full"}"#);
    assert!(client
        .start_recording()
        .unwrap_err()
        .to_string()
        .contains("full"));
    command(&link, "set_fault", r#"{"fault":null}"#);
    assert_eq!(client.start_recording().unwrap().phase, "recording");
    assert!(client.start_recording().is_err());
    assert!(client.firmware_update().is_err());
}

#[test]
fn invalid_credentials_or_ads_do_not_open_a_session() {
    let dir = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(dir.path().display().to_string());
    assert!(client.restore_secrets(b"{}".to_vec()).is_err());
    assert!(client
        .sign_in(String::new(), String::new(), String::new())
        .is_err());
    assert!(client.export_secrets().is_none());
    assert!(plaud_sdk::note_pro(vec![0; 25]).is_none());
}

#[test]
fn live_listener_receives_separate_playable_batches_and_releases_transfer() {
    use std::sync::Mutex;
    struct Listener(Arc<Mutex<Vec<f64>>>);
    impl plaud_sdk::LiveAudio for Listener {
        fn play(&self, ogg: Vec<u8>) -> bool {
            let mut seconds = self.0.lock().unwrap();
            seconds.push(plaud_library::ogg_duration_seconds(&ogg).unwrap());
            seconds.len() < 2
        }
    }
    let (_dir, client, link) = local();
    client.start_recording().unwrap();
    command(&link, "advance_time", r#"{"milliseconds":4000}"#);
    let seconds = Arc::new(Mutex::new(vec![]));
    client
        .monitor_live(Box::new(Listener(seconds.clone())))
        .unwrap();
    assert_eq!(*seconds.lock().unwrap(), [1.0, 1.0]);
    assert_eq!(client.stop_recording().unwrap().phase, "idle");
}

#[test]
fn sync_reports_bad_header_after_saving_other_recordings() {
    for bad_index in 0..2 {
        let (folder, client, _link) = local();
        let entries = client.recordings().unwrap();
        let lib = plaud_library::RecordingLibrary::open(folder.path().join("simulation")).unwrap();
        let damaged = &entries[bad_index];
        let mut bytes = vec![0; damaged.size as usize];
        bytes[..8].copy_from_slice(b"PLAUD.AI");
        lib.append_chunk(damaged.session_id, damaged.size, 0, &bytes)
            .unwrap();
        assert!(matches!(
            client.auto_sync(),
            Err(PlaudError::Library { .. })
        ));
        assert_eq!(
            lib.download_offset(damaged.session_id, damaged.size)
                .unwrap(),
            0
        );
        assert_eq!(
            client.deletable().unwrap(),
            [entries[1 - bad_index].session_id]
        );
        client.auto_sync().unwrap();
        assert_eq!(client.deletable().unwrap().len(), 2);
    }
}

#[test]
fn unreadable_original_can_be_renamed_trashed_and_restored_without_losing_other_audio() {
    let (folder, client, _link) = local();
    let entries = client.recordings().unwrap();
    let lib = plaud_library::RecordingLibrary::open(folder.path().join("simulation")).unwrap();
    let damaged = &entries[1];
    let id = damaged.session_id;
    let bytes = vec![0; damaged.size as usize];
    lib.append_chunk(id, damaged.size, 0, &bytes).unwrap();
    assert!(matches!(
        client.auto_sync(),
        Err(PlaudError::Library { .. })
    ));
    assert_eq!(client.deletable().unwrap(), [entries[0].session_id]);
    client.rename(id, "Archive".into()).unwrap();
    client.trash(id).unwrap();
    assert_eq!(
        lib.get(id).unwrap().unwrap().state,
        plaud_library::RecordingState::Trashed
    );
    client.restore(id).unwrap();
    let restored = lib.get(id).unwrap().unwrap();
    assert_eq!(restored.title.as_deref(), Some("Archive"));
    assert_eq!(restored.state, plaud_library::RecordingState::Stored);
    assert!(restored.audio.is_none());
    assert_eq!(restored.sha256, plaud_library::sha256(&bytes));
}

#[test]
fn library_edits_preserve_an_encrypted_original_with_a_different_test_identity() {
    let (folder, client, _link) = local();
    let id = client.recordings().unwrap()[0].session_id;
    client.download(id).unwrap();
    let library = plaud_library::RecordingLibrary::open(folder.path().join("simulation")).unwrap();
    let original = library.original_path(id).unwrap();
    let bytes = fs::read(&original).unwrap();
    assert!(plaud_library::is_encrypted_audio(&bytes));
    fs::remove_file(library.playback_path(id).unwrap().unwrap()).unwrap();
    client.disconnect();

    // A fresh simulation creates an independent key pair. No key leaves either client.
    let second = PlaudClient::new(folder.path().display().to_string());
    second
        .connect_test(Box::new(Adapter {
            transport: Arc::new(TestLink::local(r#"{"recordingSeconds":[]}"#.into()).unwrap()),
            cancel_after_first: None,
        }))
        .unwrap();
    second.rename(id, "Meeting".into()).unwrap();
    second.trash(id).unwrap();
    second.restore(id).unwrap();
    let item = second.recordings().unwrap().pop().unwrap();
    assert_eq!(item.title, "Meeting");
    assert!(item.downloaded && !item.trashed && item.playback_path.is_none());
    assert_eq!(fs::read(original).unwrap(), bytes);
}

#[test]
fn library_edits_report_conflicts_and_leave_the_existing_files_untouched() {
    let (folder, client, _link) = local();
    let id = client.recordings().unwrap()[0].session_id;
    client.download(id).unwrap();
    let library = plaud_library::RecordingLibrary::open(folder.path().join("simulation")).unwrap();
    let original = library.playback_path(id).unwrap().unwrap();
    let before = fs::read(&original).unwrap();
    let occupied = original.with_file_name(plaud_library::audio_name(id, Some("Meeting")));
    fs::write(&occupied, b"unrelated").unwrap();
    assert!(matches!(
        client.rename(id, "Meeting".into()),
        Err(PlaudError::Library { .. })
    ));
    assert_eq!(fs::read(&occupied).unwrap(), b"unrelated");
    assert_eq!(fs::read(&original).unwrap(), before);
    assert_eq!(library.get(id).unwrap().unwrap().title, None);

    client.trash(id).unwrap();
    fs::write(&original, b"occupied").unwrap();
    assert!(matches!(
        client.restore(id),
        Err(PlaudError::Library { .. })
    ));
    assert_eq!(fs::read(&original).unwrap(), b"occupied");
    assert!(client.recordings().unwrap()[0].trashed);
    fs::remove_file(&original).unwrap();
    client.restore(id).unwrap();
    assert_eq!(fs::read(original).unwrap(), before);
}
