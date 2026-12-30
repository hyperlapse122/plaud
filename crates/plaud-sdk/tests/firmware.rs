//! The SDK against the unmodified application of a local V67585 file.

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use plaud_emulator::Server;
use plaud_firmware::{Options, Recorder};
use plaud_sdk::{DeviceStatus, Gatt, PlaudClient, PlaudError};
use plaud_testing::{opus_file, TestLink};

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

/// Returns the server of a recorder that hears `sound`, and what the recorder advertises.
fn boot(options: Options, sound: &[u8]) -> (Server, Vec<u8>) {
    let file = std::env::var_os("PLAUD_NOTE_PRO_FIRMWARE")
        .expect("Set PLAUD_NOTE_PRO_FIRMWARE to an external V67585 OTA");
    let mut recorder = Recorder::boot(Path::new(&file), options).unwrap();
    recorder.play(sound).unwrap();
    let advertisement = recorder.advertisement().unwrap();
    let server = Server::firmware(recorder, Some(0), false, None).unwrap();
    (server, advertisement)
}

/// Connects as soon as the recorder advertises, which takes a moment after a connection.
fn link(server: &Server) -> Box<GattAdapter> {
    let link = within(server, 10, "the recorder accepts a phone", || {
        TestLink::remote(server.url(), server.token()).ok()
    });
    Box::new(GattAdapter(Arc::new(link)))
}

fn time(server: &Server) -> u64 {
    server.status()["timeMs"].as_u64().unwrap()
}

/// Repeats `attempt` for some seconds of the board, which pass slower than real time on a busy host.
fn within<T>(
    server: &Server,
    seconds: u64,
    what: &str,
    mut attempt: impl FnMut() -> Option<T>,
) -> T {
    let end = time(server) + seconds * 1000;
    let mut last = (time(server), Instant::now());
    loop {
        if let Some(value) = attempt() {
            return value;
        }
        let now = time(server);
        assert!(now < end, "too late: {what}");
        if now != last.0 {
            last = (now, Instant::now());
        }
        let still = last.1.elapsed();
        assert!(still < Duration::from_secs(30), "the board stopped: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn pass(server: &Server, seconds: u64) {
    let end = time(server) + seconds * 1000;
    within(server, seconds + 1, "time passes", || {
        (time(server) >= end).then_some(())
    });
}

#[test]
#[ignore = "requires Renode and PLAUD_NOTE_PRO_FIRMWARE, see docs/firmware.md"]
fn the_application_closes_the_connection_of_the_test_account() {
    let (server, advertisement) = boot(Options::default(), &opus_file(&[]));
    let read = plaud_sdk::note_pro(advertisement).unwrap();
    assert_eq!(read.serial, "8810000000000001");
    assert_eq!((read.project_code, read.version_code), (881, 67585));
    assert_eq!(read.bound, Some(true));

    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    // The test account has no signature, so the application ends the connection. The second
    // round proves that it accepts phones again.
    for _ in 0..2 {
        let result = client.connect_test(link(&server));
        assert!(
            matches!(result, Err(PlaudError::Disconnected)),
            "{:?}",
            result.err()
        );
    }
}

/// Reads one line of a file, so that no secret appears in the environment.
fn secret(name: &str) -> String {
    let path = std::env::var_os(name).unwrap_or_else(|| panic!("Set {name} to the path of a file"));
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| panic!("Cannot read {name}"));
    text.trim().to_owned()
}

/// Only the account service can sign a serial number, and it signs those of its own recorders.
#[test]
#[ignore = "requires a Plaud account that owns a Note Pro, see docs/firmware.md"]
fn the_owner_controls_the_application_after_its_signature_check() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    client
        .sign_in(
            secret("PLAUD_EMAIL_FILE"),
            secret("PLAUD_PASSWORD_FILE"),
            secret("PLAUD_RESPONSE_KEY_FILE"),
        )
        .expect("sign in");

    // Opus packets that differ, so that the playable copy shows which of them arrived.
    let packets: Vec<[u8; 80]> = (0..=255u8)
        .map(|index| {
            let mut packet = [index; 80];
            packet[..2].copy_from_slice(&[0x4b, 0x41]);
            packet
        })
        .collect();
    let (server, advertisement) = boot(
        Options {
            serial: secret("PLAUD_SERIAL_FILE"),
            ..Options::default()
        },
        &opus_file(&packets),
    );
    let status = client
        .connect(link(&server), advertisement.clone(), false)
        .expect("connect");
    assert_eq!((status.phase.as_str(), status.firmware), ("idle", 67585));
    assert_eq!((status.battery, status.charging), (Some(80), false));

    assert_eq!(client.start_recording().expect("start").phase, "recording");
    pass(&server, 2);
    assert!(client.monitor(1).expect("listen").starts_with(b"OggS"));
    assert_eq!(client.pause_recording().expect("pause").phase, "paused");
    assert_eq!(
        client.resume_recording().expect("resume").phase,
        "recording"
    );
    assert_eq!(client.stop_recording().expect("stop").phase, "idle");

    let press = || {
        server
            .execute("press_record", serde_json::json!({}))
            .unwrap()
    };
    press();
    let second = until_phase(&server, &client, "recording").session_id;
    // The application deletes a recording of less than about a second.
    pass(&server, 3);
    press();
    until_phase(&server, &client, "idle");

    let mut listed = client.recordings().expect("list");
    listed.sort_by_key(|recording| recording.session_id);
    let [first, last] = listed.as_slice() else {
        panic!("{} recordings", listed.len());
    };
    assert_eq!(last.session_id, second);
    let first = first.session_id;
    client.download(first).expect("download");
    let find = |id| {
        let listed = client.recordings().expect("list");
        listed
            .into_iter()
            .find(|recording| recording.session_id == id)
    };
    let copy = find(first).unwrap().playback_path.expect("a playable copy");
    let copy = std::fs::read(copy).unwrap();
    // The application drops the first packets of a recording.
    for packet in &packets[4..=100] {
        assert!(
            copy.windows(packet.len()).any(|part| part == packet),
            "packet {} is missing",
            packet[2]
        );
    }
    client.delete_from_device(first).expect("delete");
    assert!(!find(first).unwrap().on_device);

    client
        .set_device_name("Desk recorder".into())
        .expect("name");
    server
        .execute("set_charging", serde_json::json!({"on": true}))
        .unwrap();
    pass(&server, 1);
    assert!(client.refresh().expect("refresh").charging);
    client.disconnect();
    let status = client
        .connect(link(&server), advertisement, false)
        .expect("connect again");
    assert_eq!(status.name, "Desk recorder");
    client.sign_out().expect("sign out");
    let log = server.status()["log"].to_string();
    assert!(
        !log.contains("rom: missing"),
        "the application needs a ROM service"
    );
}

fn until_phase(server: &Server, client: &PlaudClient, phase: &str) -> DeviceStatus {
    within(server, 10, phase, || {
        let status = client.poll(1000).expect("poll");
        status.filter(|status| status.phase == phase)
    })
}
