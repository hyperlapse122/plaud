use plaud_host::Emulator;
use plaud_sdk::{Gatt, LiveAudio, PlaudClient};
use plaud_testing::TestLink;
use std::sync::{Arc, Mutex};

struct GattAdapter(Arc<TestLink>);

impl Gatt for GattAdapter {
    fn write(&self, data: Vec<u8>) -> bool {
        self.0.write(data)
    }

    fn receive(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        self.0.receive(timeout_ms)
    }

    fn elapsed_ms(&self) -> u64 {
        self.0.elapsed_ms()
    }

    fn disconnect(&self) {
        self.0.disconnect();
    }
}

fn connect(client: &PlaudClient, host: &Emulator) -> plaud_sdk::DeviceStatus {
    let link = TestLink::remote(host.url(), host.token()).unwrap();
    client
        .connect_test(Box::new(GattAdapter(Arc::new(link))))
        .unwrap()
}

fn command(host: &Emulator, method: &str, params: &str) {
    host.command(method.into(), params.into()).unwrap();
}

#[test]
fn remote_recording_pauses_resumes_downloads_and_decodes() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let host = Emulator::new(r#"{"now":1700000000000,"recordingSeconds":[]}"#.into()).unwrap();
    assert_eq!(connect(&client, &host).phase, "idle");
    let running = client.start_recording().unwrap();
    assert_eq!(running.phase, "recording");
    for result in [
        client.start_recording(),
        client.set_device_name("Desk".into()),
    ] {
        assert!(
            matches!(result, Err(plaud_sdk::PlaudError::Device { reason })
            if reason == plaud_protocol::Error::RecordingActive.to_string())
        );
    }
    assert!(client.recordings().unwrap().is_empty());
    command(&host, "advance_time", r#"{"milliseconds":4000}"#);
    assert_eq!(client.pause_recording().unwrap().phase, "paused");
    command(&host, "advance_time", r#"{"milliseconds":60000}"#);
    assert_eq!(client.resume_recording().unwrap().phase, "recording");
    command(&host, "advance_time", r#"{"milliseconds":3000}"#);
    assert_eq!(client.stop_recording().unwrap().phase, "idle");
    let entries = client.recordings().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].session_id, running.session_id);
    client.download(running.session_id).unwrap();
    let file = std::fs::read(
        client.recordings().unwrap()[0]
            .playback_path
            .as_ref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(plaud_library::ogg_duration_seconds(&file).unwrap(), 7.0);
    client.disconnect();
    host.shutdown();
}

#[test]
fn remote_charging_event_and_refused_microphone_recording() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let host =
        Emulator::new(r#"{"now":1700000000000,"batteryLevel":50,"recordingSeconds":[]}"#.into())
            .unwrap();
    assert!(!connect(&client, &host).charging);
    command(&host, "set_charging", r#"{"on":true}"#);
    let charging = (0..10).find_map(|_| client.poll(100).unwrap()).unwrap();
    assert_eq!(charging.battery, Some(50));
    assert!(charging.charging);
    command(&host, "set_fault", r#"{"fault":"microphone"}"#);
    assert!(client
        .start_recording()
        .unwrap_err()
        .to_string()
        .contains("microphone"));
    assert_eq!(client.refresh().unwrap().phase, "idle");
    client.disconnect();
    host.shutdown();
}

#[test]
fn remote_recording_continues_across_dropped_link() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let host = Emulator::new(r#"{"now":1700000000000,"recordingSeconds":[]}"#.into()).unwrap();
    connect(&client, &host);
    let running = client.start_recording().unwrap();
    command(&host, "advance_time", r#"{"milliseconds":2000}"#);
    command(&host, "drop_link", "{}");
    assert!(client.refresh().is_err());
    client.disconnect();
    command(&host, "advance_time", r#"{"milliseconds":3000}"#);
    let restored = connect(&client, &host);
    assert_eq!(
        (restored.phase.as_str(), restored.session_id),
        ("recording", running.session_id)
    );
    client.stop_recording().unwrap();
    client.download(running.session_id).unwrap();
    let file = std::fs::read(
        client.recordings().unwrap()[0]
            .playback_path
            .as_ref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(plaud_library::ogg_duration_seconds(&file).unwrap(), 5.0);
    client.disconnect();
    host.shutdown();
}

struct Batches(Arc<Mutex<Vec<f64>>>);

impl LiveAudio for Batches {
    fn play(&self, bytes: Vec<u8>) -> bool {
        let mut received = self.0.lock().unwrap();
        received.push(plaud_library::ogg_duration_seconds(&bytes).unwrap());
        received.len() < 2
    }
}

#[test]
fn remote_live_audio_arrives_as_playable_batches() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let host = Emulator::new(r#"{"now":1700000000000,"recordingSeconds":[]}"#.into()).unwrap();
    connect(&client, &host);
    let id = client.start_recording().unwrap().session_id;
    command(&host, "advance_time", r#"{"milliseconds":4000}"#);
    let received = Arc::new(Mutex::new(Vec::new()));
    client
        .monitor_live(Box::new(Batches(received.clone())))
        .unwrap();
    assert_eq!(*received.lock().unwrap(), [1.0, 1.0]);
    client.stop_recording().unwrap();
    client.download(id).unwrap();
    let file = std::fs::read(
        client.recordings().unwrap()[0]
            .playback_path
            .as_ref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(plaud_library::ogg_duration_seconds(&file).unwrap(), 4.0);
    client.disconnect();
    host.shutdown();
}

#[test]
fn host_shutdown_ends_an_authenticated_remote_session() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let host = Emulator::new("{}".into()).unwrap();
    assert_eq!(connect(&client, &host).phase, "idle");
    host.shutdown();
    host.shutdown();
    assert!(client.refresh().is_err());
    client.disconnect();
}

#[cfg(unix)]
#[test]
#[ignore = "requires PLAUD_BINARY from cargo build -p plaud-emulator"]
fn cli_sigterm_closes_authenticated_sdk_session() {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    struct ChildGuard(Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let binary = std::env::var_os("PLAUD_BINARY").expect("set PLAUD_BINARY to the CLI path");
    let mut child = ChildGuard(
        Command::new(&binary)
            .args(["serve", "--port=0", "--recordings=3"])
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let stdout = child.0.stdout.take().unwrap();
    let mut ready = String::new();
    assert_ne!(BufReader::new(stdout).read_line(&mut ready).unwrap(), 0);
    let ready: serde_json::Value = serde_json::from_str(&ready).unwrap();
    let url = ready["url"].as_str().unwrap();
    let token = ready["token"].as_str().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let link = TestLink::remote(url.into(), token.into()).unwrap();
    let status = client
        .connect_test(Box::new(GattAdapter(Arc::new(link))))
        .unwrap();
    assert_eq!(status.phase, "idle");
    assert_eq!(client.recordings().unwrap().len(), 1);
    let sent = Command::new(&binary)
        .args([
            "send",
            "set_battery",
            r#"{"level":37}"#,
            "--url",
            url,
            "--token",
            token,
        ])
        .output()
        .unwrap();
    assert!(sent.status.success());
    assert_eq!(client.refresh().unwrap().battery, Some(37));
    assert!(Command::new("kill")
        .args(["-s", "TERM", &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    assert!(child.0.wait().unwrap().success());
    assert!(client.refresh().is_err());
    client.disconnect();
}
