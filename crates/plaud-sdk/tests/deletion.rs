use plaud_host::Emulator;
use plaud_protocol::commands::{DELETE_RECORDING, LIST_RECORDINGS};
use plaud_sdk::{Gatt, PlaudClient, PlaudError};
use plaud_testing::TestLink;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

enum Action {
    Relist(u32),
    RecordAfterList(u32),
    RecordBeforeList(u32),
}

struct Model {
    host: Emulator,
    action: Mutex<Option<Action>>,
}

impl Model {
    fn ids(&self) -> Vec<u32> {
        let status: Value = serde_json::from_str(&self.host.status()).unwrap();
        serde_json::from_value(status["recordings"].clone()).unwrap()
    }

    fn after_reply(&self) {
        let mut pending = self.action.lock().unwrap();
        let Some(action) = pending.as_ref() else {
            return;
        };
        let (id, command) = match action {
            Action::Relist(id) | Action::RecordBeforeList(id) => (*id, DELETE_RECORDING.request),
            Action::RecordAfterList(id) => (*id, LIST_RECORDINGS.request),
        };
        if self.ids().contains(&id) {
            return;
        }
        let events: Vec<Value> = serde_json::from_str(&self.host.events(0)).unwrap();
        let last = events
            .iter()
            .rev()
            .find(|e| e["kind"] == "command")
            .unwrap();
        if last["id"] != command {
            return;
        }
        match pending.take().unwrap() {
            Action::Relist(_) => {
                let params = json!({"seconds": 2, "startedAt": id});
                self.host
                    .command("add_recording".into(), params.to_string())
                    .unwrap();
            }
            _ => {
                self.host
                    .command("press_record".into(), "{}".into())
                    .unwrap();
            }
        }
    }
}

struct Adapter(Arc<Model>, TestLink);

impl Gatt for Adapter {
    fn write(&self, data: Vec<u8>) -> bool {
        self.1.write(data)
    }

    fn receive(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        let reply = self.1.receive(timeout_ms)?;
        self.0.after_reply();
        Some(reply)
    }

    fn elapsed_ms(&self) -> u64 {
        self.1.elapsed_ms()
    }

    fn disconnect(&self) {
        self.1.disconnect()
    }
}

fn with_recorder(test: impl FnOnce(&PlaudClient, &Model, [u32; 3])) {
    let dir = tempfile::tempdir().unwrap();
    let client = PlaudClient::new(dir.path().display().to_string());
    let model = Arc::new(Model {
        host: Emulator::new(r#"{"now":1700000000000,"recordingSeconds":[2,2,2]}"#.into()).unwrap(),
        action: Mutex::new(None),
    });
    let link = TestLink::remote(model.host.url(), model.host.token()).unwrap();
    client
        .connect_test(Box::new(Adapter(model.clone(), link)))
        .unwrap();
    client.auto_sync().unwrap();
    test(&client, &model, model.ids().try_into().unwrap());
    client.disconnect();
    model.host.shutdown();
}

#[test]
fn recording_after_verification_preserves_the_deleted_id() {
    with_recorder(|client, model, [first, second, third]| {
        *model.action.lock().unwrap() = Some(Action::RecordAfterList(first));
        assert_eq!(
            client.delete_verified_recordings(vec![first]).unwrap(),
            [first]
        );
        assert_eq!(client.refresh().unwrap().phase, "recording");
        assert_eq!(model.ids(), [second, third]);
    });
}

#[test]
fn an_acknowledgement_cannot_override_a_retained_recording() {
    with_recorder(|client, model, [first, second, third]| {
        *model.action.lock().unwrap() = Some(Action::Relist(first));
        let error = client.delete_from_device(first).unwrap_err();
        assert!(error.to_string().contains("still lists"), "{error}");
        assert_eq!(model.ids(), [first, second, third]);
    });
}

#[test]
fn batch_failure_names_only_confirmed_deletions_and_stops() {
    with_recorder(|client, model, [first, second, third]| {
        *model.action.lock().unwrap() = Some(Action::Relist(first));
        let error = client
            .delete_verified_recordings(vec![third, first, second])
            .unwrap_err();
        let PlaudError::PartialDeletion {
            deleted,
            failed,
            reason,
        } = error
        else {
            panic!("{error}")
        };
        assert_eq!(deleted, [third]);
        assert_eq!(failed, first);
        assert!(reason.contains("still lists"), "{reason}");
        assert_eq!(model.ids(), [first, second]);
    });
}

#[test]
fn recording_before_verification_leaves_the_delete_unconfirmed() {
    with_recorder(|client, model, [first, _, _]| {
        *model.action.lock().unwrap() = Some(Action::RecordBeforeList(first));
        assert!(matches!(
            client.delete_from_device(first),
            Err(PlaudError::Device { .. })
        ));
        assert_eq!(client.refresh().unwrap().phase, "recording");
    });
}

#[test]
fn every_copy_is_checked_before_the_first_delete() {
    with_recorder(|client, model, [first, second, third]| {
        client.trash(second).unwrap();
        assert!(matches!(
            client.delete_verified_recordings(vec![first, second]),
            Err(PlaudError::Library { .. })
        ));
        assert_eq!(model.ids(), [first, second, third]);
    });
}
