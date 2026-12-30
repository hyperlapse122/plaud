mod common;

use std::{
    collections::VecDeque,
    sync::{Arc, LazyLock, Mutex},
    thread,
    time::{Duration, Instant},
};

use plaud_protocol::{
    commands::{self as cmd, FilePacket},
    key_exchange::{self, SessionCipher, SessionKeys},
    Error, LiveChunks, RecordingChunk, RecordingEntry, Session, SessionOptions, Transport,
    GATT_NOTIFY_UUID, GATT_WRITE_UUID,
};

use common::{credentials, key_envelope};

type Notification = Result<(String, Vec<u8>), String>;

#[derive(Default)]
struct Device {
    incoming: VecDeque<Notification>,
    cipher: Option<SessionCipher>,
    public_key: Vec<Vec<u8>>,
    cached_key: bool,
    active_recording: bool,
    disconnects: usize,
    reject_write: bool,
    reject_account: bool,
    transfer_gap: bool,
    transfer_stops: usize,
    received: Vec<Vec<u8>>,
    /// The clock of the device, if it has its own.
    time: Option<Duration>,
    /// The real time and the time of the device that pass before each notification.
    delay: (Duration, Duration),
}

impl Device {
    fn key_reply(&mut self) {
        let envelope = key_envelope();
        let mut packets = key_exchange::build_key_packets(key_exchange::KEYS, &envelope).unwrap();
        packets.reverse();
        self.incoming.extend(
            packets
                .into_iter()
                .map(|packet| Ok((GATT_NOTIFY_UUID.into(), packet))),
        );
        self.cipher = Some(
            SessionCipher::new(SessionKeys {
                key: [0xa0; 32],
                nonce: [0xa1; 12],
                aad: [0xa2; 12],
            })
            .unwrap(),
        );
    }

    fn push(&mut self, frame: Vec<u8>) {
        let packet = self.cipher.as_mut().unwrap().seal(&frame).unwrap();
        self.incoming
            .push_back(Ok((GATT_NOTIFY_UUID.to_ascii_uppercase(), packet)));
    }

    fn reply(&mut self, command: u16, payload: &[u8]) {
        self.push(cmd::encode_frame(command, payload).unwrap());
    }

    fn file(&mut self, packet: FilePacket) {
        self.push(cmd::encode_file_packet(&packet).unwrap());
    }

    fn list_part(&mut self, id: &[u8], index: u16) {
        let mut payload = id.to_vec();
        payload.extend_from_slice(&2u16.to_le_bytes());
        payload.extend_from_slice(&index.to_le_bytes());
        payload.extend_from_slice(&(7 + u32::from(index)).to_le_bytes());
        payload.extend_from_slice(&6u32.to_le_bytes());
        payload.extend_from_slice(&[0, 1]);
        self.reply(26, &payload);
    }

    fn command(&mut self, frame: &[u8]) {
        let id = cmd::command_of(frame).unwrap();
        let payload = cmd::payload_of(frame);
        match id {
            1 => {
                let mut response = vec![0, 20, 0, 0, 0, 1, 1, 0, 1, b'V', 1, 8, 1];
                if self.reject_account {
                    response[0] = 1;
                }
                self.reply(1, &response);
            }
            3 => {
                let mut state = [0; 13];
                state[8] = if self.active_recording { 9 } else { 0 };
                state[12] = 1;
                self.reply(3, &state);
            }
            4 => {
                self.reply(138, &[]);
                self.reply(4, payload);
            }
            8 => {
                self.reply(8, &[49, 0, 44, 0, 0, 0]);
                self.reply(8, &[payload[1], payload[2], 2, 0, 0, 0]);
            }
            9 => {
                self.incoming
                    .push_back(Ok((GATT_WRITE_UUID.into(), vec![7, 77])));
                self.reply(19, &[3, 0, 12, 0, 1, 0, 0, 0]);
                self.reply(9, &[0, 82]);
            }
            20 => {
                self.active_recording = true;
                self.reply(20, &[9, 0, 0, 0, 3, 0, 0, 0, 0]);
            }
            21 | 22 => {
                let mut response = payload[..4].to_vec();
                response.extend_from_slice(&[3, 0, 0, 0, 0]);
                self.reply(id, &response);
            }
            23 => {
                self.active_recording = false;
                self.reply(23, &[9, 0, 0, 0, 2, 1, 6, 0, 0, 0]);
            }
            26 => {
                let wrong = u32::from_le_bytes(payload[..4].try_into().unwrap()).wrapping_add(17);
                self.list_part(&wrong.to_le_bytes(), 1);
                self.list_part(&payload[..4], 0);
                self.list_part(&payload[..4], 0);
                self.list_part(&payload[..4], 1);
                self.list_part(&payload[..4], 1);
            }
            28 => {
                let session_id = u32::from_le_bytes(payload[..4].try_into().unwrap());
                let start = u32::from_le_bytes(payload[4..8].try_into().unwrap());
                let end = u32::from_le_bytes(payload[8..12].try_into().unwrap());
                // The device can send an old transfer's end marker before the current start reply.
                self.file(FilePacket::End { is_complete: false });
                let mut reply = payload[..4].to_vec();
                reply.push(0);
                self.reply(28, &reply);
                let offset = start + u32::from(self.transfer_gap);
                self.file(FilePacket::Data(RecordingChunk {
                    session_id,
                    offset,
                    data: vec![4, 5, 6],
                }));
                if end != 0 {
                    self.file(FilePacket::End { is_complete: true });
                    self.file(FilePacket::Done { session_id });
                }
            }
            29 => {
                self.transfer_stops += 1;
                self.reply(30, &[]);
                self.file(FilePacket::End { is_complete: false });
            }
            30 => {
                let mut reply = payload.to_vec();
                reply.push(0);
                self.reply(31, &reply);
            }
            _ => {}
        }
    }
}

static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

#[derive(Clone, Default)]
struct Link(Arc<Mutex<Device>>);

impl Transport for Link {
    fn write(&mut self, uuid: &str, data: &[u8]) -> Result<(), String> {
        assert_eq!(uuid, GATT_WRITE_UUID);
        let mut device = self.0.lock().unwrap();
        if device.reject_write {
            return Err("write failed".into());
        }
        if let Some(cipher) = &mut device.cipher {
            let frame = cipher.open(data.to_vec()).unwrap();
            device.command(&frame);
            device.received.push(frame);
        } else {
            let part = key_exchange::parse_key_packet(data).unwrap();
            match part.kind {
                key_exchange::SIGNATURE if device.cached_key => device.key_reply(),
                key_exchange::SIGNATURE => {
                    assert_eq!(part.data, b"simulated serial signature");
                    device
                        .incoming
                        .push_back(Ok((GATT_NOTIFY_UUID.into(), vec![0x11, 0xfe])));
                }
                key_exchange::KEYS => {
                    device.public_key.push(data.to_vec());
                    if device.public_key.len() == usize::from(part.total) {
                        let key = key_exchange::join_key_packets(&device.public_key).unwrap();
                        let key = key_exchange::pem_to_der(
                            std::str::from_utf8(&key).unwrap(),
                            "PUBLIC KEY",
                        )
                        .unwrap();
                        assert_eq!(key, credentials().public_key_der);
                        device.key_reply();
                    }
                }
                _ => panic!("unexpected key packet"),
            }
        }
        Ok(())
    }

    fn read(&mut self, _timeout_ms: u32) -> Result<Option<(String, Vec<u8>)>, String> {
        let mut device = self.0.lock().unwrap();
        thread::sleep(device.delay.0);
        let passed = device.delay.1;
        if let Some(time) = &mut device.time {
            *time += passed;
        }
        device.incoming.pop_front().transpose()
    }

    fn elapsed(&self) -> Duration {
        let time = self.0.lock().unwrap().time;
        time.unwrap_or_else(|| EPOCH.elapsed())
    }

    fn disconnect(&mut self) {
        self.0.lock().unwrap().disconnects += 1;
    }
}

fn open(link: &Link) -> Session {
    Session::open_with_options(
        Box::new(link.clone()),
        credentials(),
        SessionOptions {
            timezone_minutes: -210,
        },
    )
    .unwrap()
}

#[test]
fn proves_cached_and_uncached_key_exchange_and_acknowledgments() {
    for cached_key in [false, true] {
        let link = Link::default();
        link.0.lock().unwrap().cached_key = cached_key;
        let mut session = open(&link);
        assert_eq!(session.handshake().version(), "V67585");
        assert!(!session.is_closed());
        assert_eq!(session.get_battery().unwrap().level, 82);
        assert_eq!(session.poll_event(0).unwrap().unwrap()[1], 138);
        assert_eq!(session.poll_event(0).unwrap().unwrap()[1], 19);
        assert_eq!(session.poll_event(0).unwrap(), None);
        session.close();
        session.close();
        let device = link.0.lock().unwrap();
        assert!(device.received.contains(&vec![1, 138, 0, 0xff, 8]));
        assert!(device.received.contains(&vec![1, 19, 0, 3, 0, 12, 0]));
        assert_eq!(
            device.received.iter().find(|frame| frame[1] == 4).unwrap()[7..],
            [0xfd, 0xe2]
        );
        assert_eq!(device.disconnects, 1);
    }
}

#[test]
fn rejects_an_account_and_closes_the_connection() {
    let link = Link::default();
    link.0.lock().unwrap().reject_account = true;
    assert!(matches!(
        Session::open(Box::new(link.clone()), credentials()),
        Err(Error::AccountRejected)
    ));
    assert_eq!(link.0.lock().unwrap().disconnects, 1);
}

#[test]
fn idle_polling_acknowledges_new_events() {
    let link = Link::default();
    let mut session = open(&link);
    assert_eq!(session.poll_event(0).unwrap().unwrap()[1], 138);
    let event = [1, 19, 0, 4, 0, 3, 0, 1];
    link.0.lock().unwrap().push(event.to_vec());
    assert_eq!(session.poll_event(0).unwrap().unwrap(), event);
    assert_eq!(link.0.lock().unwrap().received.last().unwrap(), &event[..7]);
}

#[test]
fn an_unanswered_command_and_failed_write_allow_a_later_request() {
    let link = Link::default();
    let mut session = open(&link);
    assert!(matches!(
        session.request(0x7ffd, 9, &[], 100),
        Err(Error::Timeout {
            timeout_ms: 100,
            ..
        })
    ));
    link.0.lock().unwrap().reject_write = true;
    assert_eq!(
        session.get_battery(),
        Err(Error::Write("write failed".into()))
    );
    link.0.lock().unwrap().reject_write = false;
    assert_eq!(session.get_battery().unwrap().level, 82);
    assert_eq!(session.read_setting(27).unwrap().value, 2);
}

#[test]
fn a_deadline_passes_on_the_clock_of_the_transport() {
    let milliseconds = Duration::from_millis;
    // Two other notifications arrive before the reply to command 9.
    for (real, device, answered) in [(40, 1, true), (0, 60, false)] {
        let link = Link::default();
        let mut session = open(&link);
        while session.poll_event(0).unwrap().is_some() {}
        {
            let mut state = link.0.lock().unwrap();
            state.time = Some(milliseconds(1_000));
            state.delay = (milliseconds(real), milliseconds(device));
        }
        let reply = session.request(9, 9, &[], 100);
        if answered {
            assert_eq!(cmd::payload_of(&reply.unwrap()), [0, 82]);
        } else {
            assert!(matches!(reply, Err(Error::Timeout { .. })), "{reply:?}");
        }
    }
}

#[test]
fn close_disconnects_once_without_waiting_for_a_live_transfer_to_finish() {
    let link = Link::default();
    let mut session = open(&link);
    session.start_transfer(9, 0, 0).unwrap();
    assert_eq!(
        session.next_recording_chunk().unwrap().unwrap().session_id,
        9
    );
    // The live transfer has no end marker. Closing must not wait for one.
    session.close();
    assert!(matches!(
        session.next_recording_chunk(),
        Err(Error::Disconnected(_))
    ));
    drop(session);
    assert_eq!(link.0.lock().unwrap().disconnects, 1);
}

#[test]
fn a_dropped_link_ends_the_pending_request_and_closes_once() {
    let link = Link::default();
    let mut session = open(&link);
    link.0
        .lock()
        .unwrap()
        .incoming
        .push_back(Err("connection lost".into()));
    let error = Error::Disconnected("connection lost".into());
    assert_eq!(session.get_battery(), Err(error.clone()));
    assert_eq!(session.closed_error(), Some(&error));
    assert_eq!(session.get_battery(), Err(error));
    assert!(session.is_closed());
    drop(session);
    assert_eq!(link.0.lock().unwrap().disconnects, 1);
}

#[test]
fn lists_pages_without_reusing_old_or_repeated_pages() {
    let link = Link::default();
    let mut session = open(&link);
    let expected = [
        RecordingEntry {
            session_id: 7,
            size: 6,
        },
        RecordingEntry {
            session_id: 8,
            size: 6,
        },
    ];
    assert_eq!(session.list_recordings().unwrap(), expected);
    assert_eq!(session.list_recordings().unwrap(), expected);
    assert_eq!(session.start_recording().unwrap().session_id, 9);
    assert_eq!(session.list_recordings(), Err(Error::RecordingActive));
    assert_eq!(session.pause_recording(9).unwrap().file_size, 3);
    assert_eq!(session.resume_recording(9).unwrap().status, 0);
    assert_eq!(session.stop_recording().unwrap().file_size, 6);
    assert_eq!(session.list_recordings().unwrap(), expected);
    assert_eq!(session.delete_recording(7), Ok(()));
}

#[test]
fn downloads_resume_offsets_and_reads_commands_during_a_transfer() {
    let link = Link::default();
    let mut session = open(&link);
    session.start_transfer(7, 3, 6).unwrap();
    assert_eq!(session.start_transfer(8, 0, 6), Err(Error::TransferActive));
    assert_eq!(session.get_battery().unwrap().level, 82);
    assert_eq!(
        session.next_recording_chunk().unwrap(),
        Some(RecordingChunk {
            session_id: 7,
            offset: 3,
            data: vec![4, 5, 6],
        })
    );
    assert_eq!(session.next_recording_chunk().unwrap(), None);
    let short = RecordingEntry {
        session_id: 8,
        size: 6,
    };
    {
        let mut transfer = session.read_recording(short, 0).unwrap();
        assert_eq!(transfer.next().unwrap().unwrap().offset, 0);
    }
    assert_eq!(link.0.lock().unwrap().transfer_stops, 2);
    assert!(session.read_recording(short, 0).unwrap().next().is_some());
}

#[test]
fn device_aborts_a_live_transfer_and_gap_detection_stops_it() {
    let link = Link::default();
    let mut session = open(&link);
    let recording = RecordingEntry {
        session_id: 9,
        size: 0,
    };
    {
        let mut stream = session.stream_recording(recording).unwrap();
        assert_eq!(stream.next().unwrap().unwrap().data, [4, 5, 6]);
        link.0
            .lock()
            .unwrap()
            .file(FilePacket::End { is_complete: false });
        assert_eq!(stream.next(), Some(Err(Error::TransferAborted)));
        assert_eq!(stream.next(), None);
    }
    link.0.lock().unwrap().transfer_gap = true;
    {
        let mut stream = session.stream_recording(recording).unwrap();
        assert_eq!(stream.next(), Some(Err(Error::NoncontiguousRecording)));
        assert_eq!(stream.next(), None);
    }
    assert_eq!(link.0.lock().unwrap().transfer_stops, 2);

    let mut data = RecordingChunk {
        session_id: 9,
        offset: 0,
        data: vec![1, 2],
    };
    let mut chunks = LiveChunks::default();
    assert_eq!(chunks.accept(&data), Ok(()));
    assert_eq!(chunks.accept(&data), Err(Error::NoncontiguousRecording));
    data.offset = 2;
    data.data.clear();
    assert_eq!(chunks.accept(&data), Err(Error::NoncontiguousRecording));
}

#[test]
fn cancellation_stops_the_current_transfer_and_allows_another() {
    let link = Link::default();
    let mut session = open(&link);
    session.start_transfer(9, 0, 0).unwrap();
    assert_eq!(
        session.next_recording_chunk_cancellable(|| true),
        Err(Error::TransferAborted)
    );
    assert_eq!(link.0.lock().unwrap().transfer_stops, 1);
    assert_eq!(session.next_recording_chunk().unwrap(), None);
    session.start_transfer(7, 3, 6).unwrap();
    assert_eq!(session.next_recording_chunk().unwrap().unwrap().offset, 3);
}
