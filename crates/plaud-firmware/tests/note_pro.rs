//! The unmodified application of a local V67585 file, running in Renode.

use std::{
    io::Read,
    path::Path,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use plaud_firmware::{Options, Recorder};
use plaud_protocol::key_exchange::{build_key_packets, SIGNATURE};
use plaud_testing::opus_file;

/// The real time after which a board whose clock stands still counts as stopped.
const STOPPED_CLOCK: Duration = Duration::from_secs(30);

fn boot(options: Options) -> Recorder {
    let path = std::env::var_os("PLAUD_NOTE_PRO_FIRMWARE")
        .expect("Set PLAUD_NOTE_PRO_FIRMWARE to an external V67585 OTA. See docs/firmware.md");
    Recorder::boot(Path::new(&path), options).unwrap()
}

fn until(recorder: &mut Recorder, what: &str, mut check: impl FnMut(&mut Recorder) -> bool) {
    // The limit passes on the clock of the board, which is slower than real time on a busy host.
    let deadline = recorder.time() + Duration::from_secs(60);
    let mut last = (recorder.time(), Instant::now());
    while !check(recorder) {
        assert!(recorder.running(), "Renode stopped before: {what}");
        let time = recorder.time();
        assert!(time < deadline, "{what}: {:#?}", recorder.log());
        if time != last.0 {
            last = (time, Instant::now());
        }
        let still = last.1.elapsed();
        assert!(still < STOPPED_CLOCK, "the board stopped before: {what}");
        thread::park_timeout(Duration::from_millis(20));
    }
}

fn visible(recorder: &Recorder) -> bool {
    recorder
        .screen()
        .is_some_and(|screen| screen.visible && screen.pixels.iter().any(|pixel| *pixel != 0))
}

/// The replacement ROM reports what it lacks, and the application may still go on.
fn assert_rom_was_complete(recorder: &Recorder) {
    for line in recorder.log() {
        for problem in ["rom: missing", "exhausted", "panic", "is full"] {
            assert!(!line.contains(problem), "{line}");
        }
    }
}

#[test]
#[ignore = "requires Renode and a local PLAUD_NOTE_PRO_FIRMWARE file, see docs/firmware.md"]
fn the_application_boots_and_answers_its_button_and_a_phone() {
    let mut recorder = boot(Options::default());
    let advertisement = recorder.advertisement().unwrap();
    assert_eq!(advertisement.len(), 25);
    assert_eq!(advertisement[11..19], [0x88, 0x10, 0, 0, 0, 0, 0, 0x01]);
    assert_eq!(advertisement[23..], [1, 1]);

    recorder.tap_button().unwrap();
    until(&mut recorder, "the display shows a picture", |recorder| {
        visible(recorder)
    });
    let pixels = |recorder: &Recorder| recorder.screen().map(|screen| screen.pixels);
    let before = pixels(&recorder);
    recorder.set_charging(true).unwrap();
    until(&mut recorder, "the display shows the charger", |recorder| {
        visible(recorder) && pixels(recorder) != before
    });

    recorder.connect().unwrap();
    assert!(recorder.connect().is_err(), "a second phone cannot connect");
    recorder.set_mtu(512).unwrap();
    recorder.subscribe(true).unwrap();
    until(&mut recorder, "the advertisement ends", |recorder| {
        recorder.advertisement().is_none()
    });
    recorder.disconnect();
    until(&mut recorder, "the recorder advertises again", |recorder| {
        recorder.advertisement().is_some()
    });
    assert!(!recorder.connected());
    assert_rom_was_complete(&recorder);
}

#[test]
#[ignore = "requires Renode and a local PLAUD_NOTE_PRO_FIRMWARE file, see docs/firmware.md"]
fn the_application_checks_the_signature_of_a_phone() {
    let mut recorder = boot(Options {
        serial: "8810B0000000000F".into(),
        ..Options::default()
    });
    recorder.connect().unwrap();
    recorder.set_mtu(512).unwrap();
    recorder.subscribe(true).unwrap();
    // The radio must keep up with a phone that writes faster than the application reads.
    for _ in 0..300 {
        recorder.write(&[0; 244]).unwrap();
    }
    for packet in build_key_packets(SIGNATURE, &[0x5a; 256]).unwrap() {
        recorder.write(&packet).unwrap();
    }
    until(&mut recorder, "the connection ends", |recorder| {
        !recorder.connected()
    });
    until(&mut recorder, "the application reports why", |recorder| {
        recorder
            .log()
            .iter()
            .any(|line| line.contains("signature failed"))
    });
    assert_rom_was_complete(&recorder);
}

/// Reads the start of the card, where a new file system places its first files.
fn stored(card: &Path) -> Vec<u8> {
    let mut data = Vec::new();
    let file = std::fs::File::open(card).unwrap();
    file.take(64 << 20).read_to_end(&mut data).unwrap();
    data
}

fn contains(data: &[u8], wanted: &[u8]) -> bool {
    data.windows(wanted.len()).any(|part| part == wanted)
}

#[test]
#[ignore = "requires Renode and a local PLAUD_NOTE_PRO_FIRMWARE file, see docs/firmware.md"]
fn a_long_press_records_the_sound_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let card = dir.path().join("card");
    let seconds = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    let booted = seconds();
    let mut recorder = boot(Options {
        card: Some(card.clone()),
        ..Options::default()
    });
    let packets: Vec<[u8; 80]> = (0..200u8)
        .map(|index| {
            let mut packet = [index; 80];
            packet[..2].copy_from_slice(&[0x4b, 0x41]);
            packet
        })
        .collect();
    recorder.play(&opus_file(&packets)).unwrap();
    assert!(!contains(&stored(&card), b"OpusHead"));

    let vibrations = recorder.vibrations();
    recorder.press_record().unwrap();
    until(&mut recorder, "the motor confirms the start", |recorder| {
        recorder.vibrations() > vibrations
    });
    until(&mut recorder, "the file holds the sound", |_| {
        contains(&stored(&card), &packets[100])
    });
    let vibrations = recorder.vibrations();
    recorder.press_record().unwrap();
    until(&mut recorder, "the motor confirms the stop", |recorder| {
        recorder.vibrations() > vibrations
    });
    // The second recording needs a restart of the recording processor.
    let later = [[0x4b, 0x41], [0xee; 2]].concat().repeat(20);
    let later: [u8; 80] = later.try_into().unwrap();
    recorder.play(&opus_file(&[later; 100])).unwrap();
    recorder.press_record().unwrap();
    until(&mut recorder, "the second file holds the sound", |_| {
        contains(&stored(&card), &later)
    });
    recorder.press_record().unwrap();

    // The name of a recording is its start time, which the application counts by itself.
    let log = recorder.log().join("\n");
    let (_, start) = log.split_once("record start success, session_id=").unwrap();
    let start: u64 = start.split(',').next().unwrap().parse().unwrap();
    // The board gets the time of the host at its start and may fall behind afterwards.
    let expected = booted.saturating_sub(5)..seconds() + 5;
    assert!(expected.contains(&start), "started at {start}");

    let data = stored(&card);
    assert!(contains(&data, b"OpusHead"));
    // The application drops the first packets of a recording.
    for packet in &packets[4..=100] {
        assert!(contains(&data, packet), "packet {} is missing", packet[2]);
    }
    assert_rom_was_complete(&recorder);
}

#[test]
#[ignore = "requires Renode and a local PLAUD_NOTE_PRO_FIRMWARE file, see docs/firmware.md"]
fn presses_in_quick_succession_all_reach_the_application() {
    let mut recorder = boot(Options::default());
    let presses = |recorder: &Recorder| {
        let log = recorder.log();
        log.iter().filter(|line| line.contains("PRESS")).count()
    };
    let before = presses(&recorder);
    let vibrations = recorder.vibrations();
    recorder.press_record().unwrap();
    recorder.press_record().unwrap();
    until(&mut recorder, "both presses", |recorder| {
        presses(recorder) >= before + 2
    });
    until(
        &mut recorder,
        "the motor confirms the start and the stop",
        |recorder| recorder.vibrations() >= vibrations + 2,
    );
    assert_rom_was_complete(&recorder);
}
