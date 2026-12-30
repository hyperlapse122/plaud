use plaud_sdk::{Gatt, PlaudClient};
use plaud_testing::TestLink;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex, Weak,
};
use std::time::Duration;

struct Gate {
    armed: Arc<AtomicBool>,
    entered: mpsc::SyncSender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}

struct Adapter {
    link: Arc<TestLink>,
    gate: Option<Gate>,
    drop_next_transfer_frame: Option<Weak<PlaudClient>>,
    dropped: AtomicBool,
}

impl Gatt for Adapter {
    fn write(&self, data: Vec<u8>) -> bool {
        self.link.write(data)
    }

    fn receive(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        if let Some(gate) = &self.gate {
            if gate.armed.swap(false, Ordering::SeqCst) {
                gate.entered.send(()).unwrap();
                gate.release
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
            }
        }
        if self
            .drop_next_transfer_frame
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|client| client.progress().is_some_and(|p| p.received > 0))
            && !self.dropped.swap(true, Ordering::SeqCst)
        {
            assert!(self.link.receive(timeout_ms).is_some());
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

#[test]
fn simultaneous_list_requests_both_return_all_entries() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let link = Arc::new(
        TestLink::local(format!(
            r#"{{"now":1700000000000,"recordingSeconds":[{}]}}"#,
            vec!["1"; 17].join(",")
        ))
        .unwrap(),
    );
    let armed = Arc::new(AtomicBool::new(false));
    let (entered_tx, entered_rx) = mpsc::sync_channel(0);
    let (release_tx, release_rx) = mpsc::sync_channel(0);
    client
        .connect_test(Box::new(Adapter {
            link,
            gate: Some(Gate {
                armed: armed.clone(),
                entered: entered_tx,
                release: Mutex::new(release_rx),
            }),
            drop_next_transfer_frame: None,
            dropped: AtomicBool::new(false),
        }))
        .unwrap();
    armed.store(true, Ordering::SeqCst);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| client.recordings().unwrap());
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (calling_tx, calling_rx) = mpsc::sync_channel(0);
        let second_client = client.clone();
        let second = scope.spawn(move || {
            calling_tx.send(()).unwrap();
            second_client.recordings().unwrap()
        });
        calling_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        release_tx.send(()).unwrap();
        let first = first.join().unwrap();
        let second = second.join().unwrap();
        assert_eq!(first.len(), 17);
        assert_eq!(second.len(), 17);
        assert_eq!(
            first
                .iter()
                .map(|entry| (entry.session_id, entry.size))
                .collect::<Vec<_>>(),
            second
                .iter()
                .map(|entry| (entry.session_id, entry.size))
                .collect::<Vec<_>>()
        );
    });
}

#[test]
fn missing_transfer_frame_never_publishes_audio_or_a_verified_copy() {
    let folder = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(folder.path().display().to_string());
    let link = Arc::new(
        TestLink::local(r#"{"now":1700000000000,"recordingSeconds":[12]}"#.into()).unwrap(),
    );
    client
        .connect_test(Box::new(Adapter {
            link,
            gate: None,
            drop_next_transfer_frame: Some(Arc::downgrade(&client)),
            dropped: AtomicBool::new(false),
        }))
        .unwrap();
    let item = client.recordings().unwrap().remove(0);
    let error = client.download(item.session_id).unwrap_err();
    assert!(
        error.to_string().to_lowercase().contains("contiguous"),
        "{error}"
    );
    let item = client.recordings().unwrap().remove(0);
    assert!(!item.downloaded);
    assert!(item.partial_bytes > 0);
    assert!(item.playback_path.is_none());
    assert!(!client.deletable().unwrap().contains(&item.session_id));
}
