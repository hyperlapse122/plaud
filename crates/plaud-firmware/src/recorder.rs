use std::{
    fs::OpenOptions,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use crate::{
    check,
    link::{to_board, to_radio, Link, Phone},
    renode::{note_pro, RunDirectory, Runtime},
    sound,
};

/// Renode needs about ten seconds per boot on a fast machine.
const BOOT_TIMEOUT: Duration = Duration::from_secs(180);
/// How soon a start notices that nobody wants it any more.
const CANCEL_INTERVAL: Duration = Duration::from_millis(250);
const PROVISION_TIMEOUT: Duration = Duration::from_secs(30);
/// In the time of the board. Without an owner the opening animation leads to a pairing screen that never stands still.
const ANIMATION_TIMEOUT: Duration = Duration::from_secs(8);
/// In the time of the board. The opening animation changes the picture several times in this period.
const STILL: Duration = Duration::from_secs(1);
/// The firmware starts or stops a recording after half a second. A longer press leaves a margin.
const LONG_PRESS: Duration = Duration::from_millis(1200);
const SHORT_PRESS: Duration = Duration::from_millis(100);
/// A connection starts with this limit until the phone asks for another one.
const MINIMUM_MTU: u16 = 23;
const PHONE_ADDRESS: [u8; 6] = [0x02, 0, 0, 0, 0, 0x01];

pub struct Options {
    /// The storage of the recorder. A missing file is created. Without a path the storage is temporary.
    pub card: Option<PathBuf>,
    /// The number that a factory stores in the recorder: 16 hexadecimal digits that start with 881.
    pub serial: String,
    /// Whether the recorder reports an owner.
    pub bound: bool,
    /// Set this from another thread to give up a start.
    pub canceled: Arc<AtomicBool>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            card: None,
            serial: "8810000000000001".into(),
            bound: true,
            canceled: Arc::default(),
        }
    }
}

/// The picture that the firmware wrote to the display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub visible: bool,
    pub brightness: u8,
    /// Rows of RGB565 pixels from the top left corner.
    pub pixels: Vec<u16>,
}

impl Screen {
    pub const WIDTH: usize = 120;
    pub const HEIGHT: usize = 240;

    pub(crate) fn read(body: &[u8]) -> Option<Self> {
        let [visible, brightness, pixels @ ..] = body else {
            return None;
        };
        (pixels.len() == 2 * Self::WIDTH * Self::HEIGHT).then(|| Self {
            visible: *visible != 0,
            brightness: *brightness,
            pixels: pixels
                .as_chunks()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect(),
        })
    }
}

/// A Note Pro whose unmodified application runs in Renode.
pub struct Recorder {
    link: Link,
    runtime: Runtime,
    battery: u8,
    charging: bool,
    canceled: Arc<AtomicBool>,
    // The last field, so that Renode closes the card before its directory goes away.
    _card: Option<RunDirectory>,
}

impl Recorder {
    /// Boots the file and waits until the recorder advertises its serial number.
    ///
    /// The file does not contain that number, because a factory stores it in the
    /// internal memory. The first start stores it, and the second one reads it.
    pub fn boot(path: &Path, options: Options) -> Result<Self, String> {
        check(path)?;
        let serial = options.serial.to_ascii_uppercase();
        if serial.len() != 16
            || !serial.starts_with("881")
            || !serial.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(
                "The serial number of a Note Pro has 16 hexadecimal digits and starts with 881."
                    .into(),
            );
        }
        let (card, directory) = match options.card {
            Some(card) => (card, None),
            None => {
                let directory = RunDirectory::new()?;
                (directory.0.join("card"), Some(directory))
            }
        };
        check_card(&card)?;
        let (runtime, link) = note_pro::boot(path, &card)?;
        let mut recorder = Self {
            link,
            runtime,
            battery: 80,
            charging: false,
            canceled: options.canceled,
            _card: directory,
        };
        recorder.await_start(0)?;
        recorder.provision(&serial, options.bound)?;
        recorder.restart()?;
        if !recorder.advertises(&serial, options.bound) {
            return Err("The recorder did not keep its serial number.".into());
        }
        Ok(recorder)
    }

    /// Resets the processor and waits until the recorder advertises again.
    /// The internal memory and the card keep their contents.
    pub fn restart(&mut self) -> Result<(), String> {
        let starts = self.link.reported().starts;
        note_pro::restart(&mut self.runtime)?;
        self.await_start(starts)
    }

    fn await_start(&self, starts: u32) -> Result<(), String> {
        self.await_boot("advertise", BOOT_TIMEOUT, |reported| {
            (reported.starts > starts && reported.advertisement().is_some()).then_some(true)
        })?;
        // The application ignores its button until the opening animation ends.
        let started = self.link.reported().time;
        self.await_boot("finish its opening animation", BOOT_TIMEOUT, |reported| {
            let still = reported.time - reported.drawn.max(started);
            (still >= STILL || reported.time - started >= ANIMATION_TIMEOUT).then_some(true)
        })
    }

    fn advertises(&self, serial: &str, bound: bool) -> bool {
        self.advertisement().is_some_and(|data| {
            data.get(11..19).is_some_and(|stored| hex(stored) == serial)
                && data.get(24) == Some(&u8::from(bound))
        })
    }

    fn provision(&self, serial: &str, bound: bool) -> Result<(), String> {
        let [set_serial, set_bound] = note_pro::PROVISIONING;
        self.link.send_radio(
            to_radio::PROVISION,
            &[
                &set_serial.to_le_bytes(),
                &set_bound.to_le_bytes(),
                &[u8::from(bound)],
                serial.as_bytes(),
            ],
        )?;
        self.await_boot("store its serial number", PROVISION_TIMEOUT, |reported| {
            reported.provisioned
        })
    }

    fn await_boot(
        &self,
        action: &str,
        timeout: Duration,
        mut check: impl FnMut(&mut crate::link::Reported) -> Option<bool>,
    ) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.link.wait(CANCEL_INTERVAL, &mut check) {
                Some(true) => return Ok(()),
                Some(false) => break,
                None if self.canceled.load(Ordering::Relaxed) => {
                    return Err("The start was canceled.".into());
                }
                None if !self.running() || Instant::now() >= deadline => break,
                None => {}
            }
        }
        let log: Vec<_> = self.log();
        let recent = log[log.len().saturating_sub(5)..].join(" | ");
        Err(format!(
            "The recorder did not {action}. Its last messages: {recent}"
        ))
    }

    /// Returns false after Renode stopped.
    pub fn running(&self) -> bool {
        !self.link.reported().ended
    }

    /// The virtual time since the board started. It passes slower than real time on a busy host.
    pub fn time(&self) -> Duration {
        self.link.reported().time
    }

    /// The manufacturer data that the recorder advertises, if it does.
    pub fn advertisement(&self) -> Option<Vec<u8>> {
        let reported = self.link.reported();
        reported.advertisement().map(|(_, data)| data.to_vec())
    }

    /// Connects a phone. The recorder accepts one, and only while it advertises.
    pub fn connect(&mut self) -> Result<(), String> {
        let mut reported = self.link.reported();
        let set = match (reported.phone, reported.advertisement()) {
            (Phone::Absent, Some((set, _))) => set,
            _ => return Err("the recorder does not advertise".into()),
        };
        reported.phone = Phone::Requested;
        reported.notifications.clear();
        drop(reported);
        self.link.send_radio(
            to_radio::CONNECT,
            &[&[set], &MINIMUM_MTU.to_le_bytes(), &PHONE_ADDRESS],
        )
    }

    pub fn connected(&self) -> bool {
        self.link.reported().phone != Phone::Absent
    }

    pub fn disconnect(&mut self) {
        let mut reported = self.link.reported();
        if reported.phone != Phone::Absent {
            reported.notifications.clear();
            drop(reported);
            // A failure means that the board stopped, which also ends the connection.
            let _ = self.link.send_radio(to_radio::DISCONNECT, &[]);
        }
    }

    pub fn set_mtu(&mut self, mtu: u16) -> Result<(), String> {
        self.link.send_radio(to_radio::MTU, &[&mtu.to_le_bytes()])
    }

    pub fn subscribe(&mut self, enabled: bool) -> Result<(), String> {
        let handle = self.link.reported().configuration_handle();
        self.write_attribute(handle, &[u8::from(enabled), 0])
    }

    pub fn write(&mut self, data: &[u8]) -> Result<(), String> {
        let handle = self.link.reported().write_handle();
        self.write_attribute(handle, data)
    }

    fn write_attribute(&self, handle: Option<u16>, value: &[u8]) -> Result<(), String> {
        let handle = handle.ok_or("the recorder has no such characteristic")?;
        self.link
            .send_radio(to_radio::WRITE, &[&handle.to_le_bytes(), value])
    }

    /// Takes the notifications that arrived since the last call.
    pub fn notifications(&mut self) -> Vec<Vec<u8>> {
        self.link.reported().notifications.drain(..).collect()
    }

    /// Holds the button long enough to start or stop a recording.
    pub fn press_record(&mut self) -> Result<(), String> {
        self.press(LONG_PRESS)
    }

    /// Presses the button for a moment, which turns the display on or marks a moment of a recording.
    pub fn tap_button(&mut self) -> Result<(), String> {
        self.press(SHORT_PRESS)
    }

    fn press(&self, time: Duration) -> Result<(), String> {
        self.link
            .send(to_board::BUTTON, &(time.as_millis() as u16).to_le_bytes())
    }

    pub fn battery(&self) -> u8 {
        self.battery
    }

    pub fn set_battery(&mut self, percent: u8) -> Result<(), String> {
        if percent > 100 {
            return Err("the battery level must be 100 percent at most".into());
        }
        self.link.send(to_board::BATTERY, &[percent])?;
        self.battery = percent;
        Ok(())
    }

    pub fn charging(&self) -> bool {
        self.charging
    }

    pub fn set_charging(&mut self, charging: bool) -> Result<(), String> {
        self.link.send(to_board::POWER, &[u8::from(charging)])?;
        self.charging = charging;
        Ok(())
    }

    /// Plays an Ogg Opus file to the microphones while the recorder records.
    pub fn play(&mut self, file: &[u8]) -> Result<(), String> {
        self.link.send(to_board::SOUND, &sound::records(file)?)
    }

    pub fn screen(&self) -> Option<Screen> {
        self.link.reported().screen.clone()
    }

    /// The number of times that the firmware ran the vibration motor.
    pub fn vibrations(&self) -> u64 {
        self.link.reported().vibrations
    }

    /// The last messages of the firmware.
    pub fn log(&self) -> Vec<String> {
        self.link.reported().log.iter().cloned().collect()
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Renode creates a missing card and locks it, but it would write to any file that it gets.
fn check_card(path: &Path) -> Result<(), String> {
    let card = match OpenOptions::new().read(true).write(true).open(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        card => card.map_err(|error| format!("Could not open the card file. {error}"))?,
    };
    let length = card.metadata().map_err(|error| error.to_string())?.len();
    if length != 0 && length != note_pro::CARD_BLOCKS * 512 {
        return Err("The card file is not the storage of a recorder. Choose a new path.".into());
    }
    card.try_lock()
        .map_err(|_| "Another recorder uses the card file.".into())
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.runtime.stop();
        self.link.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_new_or_the_storage_of_one_recorder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("card");
        check_card(&path).unwrap();
        let card = std::fs::File::create(&path).unwrap();
        card.set_len(note_pro::CARD_BLOCKS * 512).unwrap();
        card.lock().unwrap();
        assert!(check_card(&path).unwrap_err().contains("Another recorder"));
        drop(card);
        check_card(&path).unwrap();

        let document = dir.path().join("document");
        std::fs::write(&document, b"keep me").unwrap();
        assert!(check_card(&document)
            .unwrap_err()
            .contains("not the storage"));
        assert_eq!(std::fs::read(&document).unwrap(), b"keep me");
    }

    /// Waits for five seconds of the board. The real limit applies only if its clock stops.
    fn soon(recorder: &Recorder, check: impl Fn(&crate::link::Reported) -> bool) -> bool {
        let end = recorder.time() + Duration::from_secs(5);
        let result =
            recorder
                .link
                .wait(Duration::from_secs(120), |reported| match check(reported) {
                    true => Some(true),
                    false => (reported.time >= end).then_some(false),
                });
        result.expect("the clock of the board stopped")
    }

    #[test]
    #[ignore = "requires Renode and a local PLAUD_NOTE_PRO_FIRMWARE file, see docs/firmware.md"]
    fn nothing_answers_a_phone_while_the_processor_is_halted() {
        let path = std::env::var_os("PLAUD_NOTE_PRO_FIRMWARE").unwrap();
        let mut recorder = Recorder::boot(Path::new(&path), Options::default()).unwrap();
        // The application ends the connection of a phone that sends a malformed signature.
        // It also ends a silent connection, but only after 15 seconds.
        let answers = |recorder: &mut Recorder| {
            recorder.write(&[0x10, 0xfe, 1, 0, 0]).unwrap();
            soon(recorder, |reported| {
                reported.phone == Phone::Absent || !reported.notifications.is_empty()
            })
        };
        let connect = |recorder: &mut Recorder| {
            assert!(soon(recorder, |reported| reported
                .advertisement()
                .is_some()));
            recorder.connect().unwrap();
            recorder.set_mtu(512).unwrap();
            recorder.subscribe(true).unwrap();
        };
        connect(&mut recorder);
        assert!(answers(&mut recorder));

        connect(&mut recorder);
        // The rest of the board keeps running.
        for command in ["pause", "cpu IsHalted true", "start"] {
            recorder.runtime.command(command).unwrap();
        }
        assert!(!answers(&mut recorder));
    }
}
