mod common;

use std::collections::VecDeque;

use common::{credentials, hex, key_envelope};
use plaud_protocol::{
    commands::{self as cmd, FilePacket},
    key_exchange::{self, SessionCipher, SessionKeys},
    read_note_pro_advertisement, RecordingChunk, RecordingEntry, Session, Transport,
    GATT_NOTIFY_UUID, GATT_WRITE_UUID,
};

#[test]
fn ignores_unrelated_and_truncated_manufacturer_advertisements() {
    let note_pro = hex("5d000271030456010801088810000000000001441400040101");
    assert_eq!(
        read_note_pro_advertisement(&note_pro).unwrap().serial,
        "8810000000000001"
    );

    let mut other_company = note_pro.clone();
    other_company[..2].copy_from_slice(&0x004cu16.to_le_bytes());
    let mut other_project = note_pro.clone();
    other_project[3..5].copy_from_slice(&882u16.to_le_bytes());
    for invalid in [
        other_company.as_slice(),
        other_project.as_slice(),
        &note_pro[..24],
        &[0, 0, 0, 0],
    ] {
        assert!(read_note_pro_advertisement(invalid).is_none());
    }
}

struct DelayedEndLink {
    incoming: VecDeque<Vec<u8>>,
    cipher: SessionCipher,
    exchanged_keys: bool,
}

impl DelayedEndLink {
    fn reply(&mut self, id: u16, data: &[u8]) {
        self.notify(cmd::encode_frame(id, data).unwrap());
    }

    fn file(&mut self, packet: FilePacket) {
        self.notify(cmd::encode_file_packet(&packet).unwrap());
    }

    fn notify(&mut self, frame: Vec<u8>) {
        self.incoming.push_back(self.cipher.seal(&frame).unwrap());
    }
}

impl Transport for DelayedEndLink {
    fn write(&mut self, uuid: &str, bytes: &[u8]) -> Result<(), String> {
        assert_eq!(uuid, GATT_WRITE_UUID);
        if !self.exchanged_keys {
            assert_eq!(
                key_exchange::parse_key_packet(bytes).unwrap().kind,
                key_exchange::SIGNATURE
            );
            self.incoming.extend(
                key_exchange::build_key_packets(key_exchange::KEYS, &key_envelope()).unwrap(),
            );
            self.exchanged_keys = true;
            return Ok(());
        }
        let frame = self.cipher.open(bytes.to_vec()).unwrap();
        let payload = cmd::payload_of(&frame);
        match cmd::command_of(&frame).unwrap() {
            1 => self.reply(1, &[0, 20, 0, 0, 0, 1, 1, 0, 1, b'V', 1, 8, 1]),
            4 => self.reply(4, payload),
            28 => {
                let session_id = u32::from_le_bytes(payload[..4].try_into().unwrap());
                let mut response = payload[..4].to_vec();
                response.push(0);
                self.reply(28, &response);
                let data = if session_id == 7 {
                    vec![1]
                } else {
                    vec![4, 5, 6]
                };
                self.file(FilePacket::Data(RecordingChunk {
                    session_id,
                    offset: 0,
                    data,
                }));
                if session_id == 8 {
                    self.file(FilePacket::End { is_complete: true });
                    self.file(FilePacket::Done { session_id });
                }
            }
            29 => {
                self.reply(30, &[]);
                self.file(FilePacket::End { is_complete: false });
            }
            command => panic!("unexpected command {command}"),
        }
        Ok(())
    }

    fn read(&mut self, _timeout_ms: u32) -> Result<Option<(String, Vec<u8>)>, String> {
        Ok(self
            .incoming
            .pop_front()
            .map(|packet| (GATT_NOTIFY_UUID.into(), packet)))
    }

    fn disconnect(&mut self) {}
}

#[test]
fn the_previous_transfers_late_end_marker_does_not_abort_a_new_download() {
    let link = DelayedEndLink {
        incoming: VecDeque::new(),
        cipher: SessionCipher::new(SessionKeys {
            key: [0xa0; 32],
            nonce: [0xa1; 12],
            aad: [0xa2; 12],
        })
        .unwrap(),
        exchanged_keys: false,
    };
    let mut session = Session::open(Box::new(link), credentials()).unwrap();
    {
        let mut old = session
            .read_recording(
                RecordingEntry {
                    session_id: 7,
                    size: 100,
                },
                0,
            )
            .unwrap();
        assert_eq!(old.next().unwrap().unwrap().data, [1]);
        old.stop().unwrap();
    }
    let received: Result<Vec<_>, _> = session
        .read_recording(
            RecordingEntry {
                session_id: 8,
                size: 3,
            },
            0,
        )
        .unwrap()
        .collect();
    assert_eq!(
        received.unwrap(),
        [RecordingChunk {
            session_id: 8,
            offset: 0,
            data: vec![4, 5, 6],
        }]
    );
}
