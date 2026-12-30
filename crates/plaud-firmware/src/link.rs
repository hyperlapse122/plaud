//! The channel to a running board. See `renode/link.cs` for the other side and
//! `rom/src/ble.rs` for the radio frames that it carries.

use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use crate::Screen;

const LOG_LINES: usize = 1000;
const PENDING_NOTIFICATIONS: usize = 1024;
const TOKEN_TIMEOUT: Duration = Duration::from_secs(2);

const COMPANY: [u8; 2] = 0x005du16.to_le_bytes();
const MANUFACTURER_DATA: u8 = 0xff;
const WRITE_CHARACTERISTIC: [u8; 2] = 0x2bb1u16.to_le_bytes();
const NOTIFY_CHARACTERISTIC: [u8; 2] = 0x2bb0u16.to_le_bytes();
const CLIENT_CONFIGURATION: [u8; 2] = 0x2902u16.to_le_bytes();

mod from_board {
    pub const RADIO: u8 = 1;
    pub const CONSOLE: u8 = 2;
    pub const SCREEN: u8 = 3;
    pub const VIBRATION: u8 = 4;
    pub const RESTART: u8 = 9;
    pub const CLOCK: u8 = 10;
}

pub(crate) mod to_board {
    pub const RADIO: u8 = 1;
    pub const BUTTON: u8 = 5;
    pub const POWER: u8 = 6;
    pub const BATTERY: u8 = 7;
    pub const SOUND: u8 = 8;
}

mod from_radio {
    pub const READY: u8 = 0x01;
    pub const ATTRIBUTE: u8 = 0x02;
    pub const ADVERTISING_DATA: u8 = 0x03;
    pub const ADVERTISING: u8 = 0x05;
    pub const CONNECTION: u8 = 0x06;
    pub const VALUE: u8 = 0x07;
    pub const PROVISIONED: u8 = 0x0a;
}

pub(crate) mod to_radio {
    pub const CONNECT: u8 = 0x81;
    pub const DISCONNECT: u8 = 0x82;
    pub const WRITE: u8 = 0x83;
    pub const MTU: u8 = 0x85;
    pub const PROVISION: u8 = 0x90;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Phone {
    #[default]
    Absent,
    /// The host asked for a connection, and the board did not answer yet.
    Requested,
    Connected,
}

#[derive(Default)]
struct Advertising {
    active: bool,
    manufacturer_data: Option<Vec<u8>>,
}

/// Everything that the board reported.
#[derive(Default)]
pub(crate) struct Reported {
    /// The number of times that the application started its radio.
    pub starts: u32,
    pub phone: Phone,
    pub notifications: VecDeque<Vec<u8>>,
    pub provisioned: Option<bool>,
    pub screen: Option<Screen>,
    pub vibrations: u64,
    /// The virtual time of the board. It passes slower than real time on a busy host.
    pub time: Duration,
    /// The virtual time of the last change of the picture.
    pub drawn: Duration,
    pub log: VecDeque<String>,
    pub ended: bool,
    attributes: BTreeMap<u16, [u8; 2]>,
    advertising: BTreeMap<u8, Advertising>,
    line: Vec<u8>,
    radio: Vec<u8>,
}

impl Reported {
    /// The set that advertises as a recorder, with its manufacturer data.
    pub fn advertisement(&self) -> Option<(u8, &[u8])> {
        self.advertising.iter().find_map(|(set, state)| {
            let data = state.manufacturer_data.as_deref()?;
            state.active.then_some((*set, data))
        })
    }

    pub fn write_handle(&self) -> Option<u16> {
        self.handle(WRITE_CHARACTERISTIC)
    }

    pub fn configuration_handle(&self) -> Option<u16> {
        let notify = self.handle(NOTIFY_CHARACTERISTIC)?;
        let (handle, kind) = self.attributes.range(notify + 1..).next()?;
        (*kind == CLIENT_CONFIGURATION).then_some(*handle)
    }

    fn handle(&self, kind: [u8; 2]) -> Option<u16> {
        self.attributes
            .iter()
            .find_map(|(handle, other)| (*other == kind).then_some(*handle))
    }

    pub fn note(&mut self, line: String) {
        // Trace records hold numbers whose text is not in the file. Messages start with a time.
        let record = line.starts_with("app ") && !line.starts_with("app [");
        if record || line == "\"" {
            return;
        }
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    fn accept(&mut self, kind: u8, body: &[u8]) {
        match kind {
            from_board::RADIO => {
                self.radio.extend_from_slice(body);
                while let [kind, low, high, rest @ ..] = self.radio.as_slice() {
                    let length = usize::from(u16::from_le_bytes([*low, *high]));
                    let Some(frame) = rest.get(..length).map(<[u8]>::to_vec) else {
                        break;
                    };
                    let kind = *kind;
                    self.radio.drain(..3 + length);
                    self.radio_frame(kind, &frame);
                }
            }
            from_board::CONSOLE => {
                for byte in body {
                    if *byte == b'\n' {
                        let line = std::mem::take(&mut self.line);
                        self.note(String::from_utf8_lossy(&line).trim_end().to_owned());
                    } else {
                        self.line.push(*byte);
                    }
                }
            }
            from_board::SCREEN => {
                self.drawn = self.time;
                self.screen = Screen::read(body).or(self.screen.take());
            }
            from_board::VIBRATION => {
                if let Ok(count) = body.try_into() {
                    self.vibrations = u64::from_le_bytes(count);
                }
            }
            from_board::CLOCK => {
                if let Ok(time) = body.try_into() {
                    self.time = Duration::from_millis(u64::from_le_bytes(time));
                }
            }
            from_board::RESTART => {
                self.radio.clear();
                self.line.clear();
            }
            _ => self.note(format!("host: unknown frame {kind:#04x} from the board")),
        }
    }

    fn radio_frame(&mut self, kind: u8, body: &[u8]) {
        match (kind, body) {
            (from_radio::READY, _) => {
                self.starts += 1;
                self.phone = Phone::Absent;
                self.notifications.clear();
                self.attributes.clear();
                self.advertising.clear();
            }
            (from_radio::ATTRIBUTE, [low, high, 2, first, second, ..]) => {
                self.attributes
                    .insert(u16::from_le_bytes([*low, *high]), [*first, *second]);
            }
            (from_radio::ADVERTISING_DATA, [set, data @ ..]) => {
                self.advertising.entry(*set).or_default().manufacturer_data =
                    manufacturer_data(data).map(<[u8]>::to_vec);
            }
            (from_radio::ADVERTISING, [set, active]) => {
                self.advertising.entry(*set).or_default().active = *active != 0;
            }
            (from_radio::CONNECTION, [state]) => {
                // 2 is connected. The board reports any other state when it refuses or ends the link.
                self.phone = if *state == 2 {
                    Phone::Connected
                } else {
                    Phone::Absent
                };
            }
            (from_radio::VALUE, [low, high, value @ ..]) => {
                if self.handle(NOTIFY_CHARACTERISTIC) == Some(u16::from_le_bytes([*low, *high]))
                    && self.phone == Phone::Connected
                {
                    if self.notifications.len() == PENDING_NOTIFICATIONS {
                        self.note("host: a notification was lost".into());
                        self.notifications.pop_front();
                    }
                    self.notifications.push_back(value.to_vec());
                }
            }
            (from_radio::PROVISIONED, [stored]) => self.provisioned = Some(*stored != 0),
            _ => {}
        }
    }
}

/// Finds the Plaud manufacturer data in a list of advertising structures.
fn manufacturer_data(mut data: &[u8]) -> Option<&[u8]> {
    while let [length, rest @ ..] = data {
        let entry = rest.get(..usize::from(*length))?;
        match entry {
            [MANUFACTURER_DATA, value @ ..] if value.starts_with(&COMPANY) => return Some(value),
            [] => return None,
            _ => data = &rest[entry.len()..],
        }
    }
    None
}

/// The host end. Dropping it closes the socket, which ends the reader thread.
pub(crate) struct Link {
    stream: TcpStream,
    shared: Arc<(Mutex<Reported>, Condvar)>,
}

impl Link {
    /// Takes the first connection that presents the token.
    pub fn accept(listener: &TcpListener, token: &str) -> io::Result<Self> {
        let deadline = Instant::now() + TOKEN_TIMEOUT;
        listener.set_nonblocking(true)?;
        let stream = loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(TOKEN_TIMEOUT))?;
                    let mut received = vec![0; token.len()];
                    if stream.read_exact(&mut received).is_ok() && received == token.as_bytes() {
                        break stream;
                    }
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return Err(ErrorKind::TimedOut.into());
                    }
                    thread::park_timeout(Duration::from_millis(5));
                }
                Err(error) => return Err(error),
            }
        };
        stream.set_read_timeout(None)?;
        stream.set_nodelay(true)?;
        let shared = Arc::new((Mutex::default(), Condvar::new()));
        let reader = stream.try_clone()?;
        let target = Arc::clone(&shared);
        thread::Builder::new()
            .name("plaud-board".into())
            .spawn(move || receive(reader, &target))?;
        Ok(Self { stream, shared })
    }

    pub fn listener() -> io::Result<TcpListener> {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
    }

    pub fn reported(&self) -> MutexGuard<'_, Reported> {
        self.shared.0.lock().unwrap()
    }

    /// Waits until the board reported a state that `check` accepts.
    pub fn wait<T>(
        &self,
        timeout: Duration,
        mut check: impl FnMut(&mut Reported) -> Option<T>,
    ) -> Option<T> {
        let deadline = Instant::now() + timeout;
        let mut reported = self.reported();
        loop {
            if let Some(value) = check(&mut reported) {
                return Some(value);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if reported.ended || remaining.is_zero() {
                return None;
            }
            reported = self.shared.1.wait_timeout(reported, remaining).unwrap().0;
        }
    }

    pub fn send(&self, kind: u8, body: &[u8]) -> Result<(), String> {
        let mut frame = Vec::with_capacity(5 + body.len());
        frame.push(kind);
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(body);
        (&self.stream)
            .write_all(&frame)
            .map_err(|error| format!("The board stopped. {error}"))
    }

    pub fn send_radio(&self, kind: u8, parts: &[&[u8]]) -> Result<(), String> {
        let body = parts.concat();
        let mut frame = vec![kind];
        frame.extend_from_slice(&(body.len() as u16).to_le_bytes());
        frame.extend_from_slice(&body);
        self.send(to_board::RADIO, &frame)
    }

    pub fn close(&self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

fn receive(mut stream: TcpStream, shared: &(Mutex<Reported>, Condvar)) {
    let mut header = [0; 5];
    while stream.read_exact(&mut header).is_ok() {
        let length = u32::from_le_bytes(header[1..].try_into().unwrap());
        let mut body = Vec::new();
        if (&mut stream)
            .take(length.into())
            .read_to_end(&mut body)
            .is_err()
            || body.len() != length as usize
        {
            break;
        }
        shared.0.lock().unwrap().accept(header[0], &body);
        shared.1.notify_all();
    }
    let mut reported = shared.0.lock().unwrap();
    reported.ended = true;
    reported.phone = Phone::Absent;
    reported.advertising.clear();
    shared.1.notify_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn radio(reported: &mut Reported, kind: u8, body: &[u8]) {
        let mut frame = vec![kind];
        frame.extend_from_slice(&(body.len() as u16).to_le_bytes());
        frame.extend_from_slice(body);
        // The board can split a frame at any byte.
        for byte in frame {
            reported.accept(from_board::RADIO, &[byte]);
        }
    }

    #[test]
    fn only_an_active_set_with_plaud_data_counts_as_an_advertisement() {
        let mut reported = Reported::default();
        radio(
            &mut reported,
            from_radio::ADVERTISING_DATA,
            &[0, 3, 3, 0x50, 0x4c],
        );
        radio(
            &mut reported,
            from_radio::ADVERTISING_DATA,
            &[1, 2, 1, 6, 4, 0xff, 0x5d, 0, 9],
        );
        radio(&mut reported, from_radio::ADVERTISING, &[0, 1]);
        assert_eq!(reported.advertisement(), None);
        radio(&mut reported, from_radio::ADVERTISING, &[1, 1]);
        assert_eq!(reported.advertisement(), Some((1, &[0x5d, 0, 9][..])));
        radio(&mut reported, from_radio::ADVERTISING, &[1, 0]);
        assert_eq!(reported.advertisement(), None);
    }

    #[test]
    fn a_truncated_advertising_structure_is_ignored() {
        assert_eq!(manufacturer_data(&[9, 0xff, 0x5d, 0]), None);
        assert_eq!(manufacturer_data(&[0, 0xff]), None);
        assert_eq!(manufacturer_data(&[]), None);
    }

    #[test]
    fn values_reach_the_phone_only_from_the_notify_characteristic() {
        let mut reported = Reported::default();
        for (handle, kind) in [(0x13u8, 0x2bb1u16), (0x15, 0x2bb0), (0x16, 0x2902)] {
            let [low, high] = kind.to_le_bytes();
            radio(
                &mut reported,
                from_radio::ATTRIBUTE,
                &[handle, 0, 2, low, high],
            );
        }
        assert_eq!(reported.write_handle(), Some(0x13));
        assert_eq!(reported.configuration_handle(), Some(0x16));
        radio(&mut reported, from_radio::VALUE, &[0x15, 0, 1]);
        assert!(reported.notifications.is_empty(), "no phone is connected");
        radio(&mut reported, from_radio::CONNECTION, &[2]);
        radio(&mut reported, from_radio::VALUE, &[0x18, 0, 2]);
        radio(&mut reported, from_radio::VALUE, &[0x15, 0, 3, 4]);
        assert_eq!(reported.notifications, [vec![3, 4]]);
        radio(&mut reported, from_radio::CONNECTION, &[0]);
        assert_eq!(reported.phone, Phone::Absent);
    }

    #[test]
    fn a_reset_in_the_middle_of_a_frame_does_not_hide_the_next_start() {
        let mut reported = Reported::default();
        reported.accept(from_board::RADIO, &[from_radio::VALUE, 200, 0, 1, 2]);
        reported.accept(from_board::RESTART, &[]);
        radio(&mut reported, from_radio::READY, &[]);
        assert_eq!(reported.starts, 1);
    }

    #[test]
    fn a_stranger_cannot_take_the_place_of_the_board() {
        let listener = Link::listener().unwrap();
        let address = listener.local_addr().unwrap();
        let mut stranger = TcpStream::connect(address).unwrap();
        stranger.write_all(b"wrong").unwrap();
        let mut board = TcpStream::connect(address).unwrap();
        board.write_all(b"right").unwrap();
        board
            .write_all(&[from_board::VIBRATION, 8, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        let link = Link::accept(&listener, "right").unwrap();
        let count = link.wait(Duration::from_secs(5), |reported| {
            (reported.vibrations > 0).then_some(reported.vibrations)
        });
        assert_eq!(count, Some(7));
        drop(board);
        link.wait(Duration::from_secs(5), |_| None::<()>);
        assert!(link.reported().ended);
    }
}
