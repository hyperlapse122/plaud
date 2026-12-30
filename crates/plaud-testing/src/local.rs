use std::{
    collections::VecDeque,
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

use plaud_model::Model;
use serde_json::Value;

const MODEL_POLL_INTERVAL: Duration = Duration::from_millis(10);

struct LocalState {
    model: Model,
    pending: VecDeque<Vec<u8>>,
}

pub(crate) struct LocalLink {
    state: Mutex<LocalState>,
    changed: Condvar,
}

impl LocalLink {
    pub(crate) fn open(options: Value) -> Result<Self, String> {
        let mut model = Model::new(options)?;
        model.connect()?;
        Ok(Self {
            state: Mutex::new(LocalState {
                model,
                pending: VecDeque::new(),
            }),
            changed: Condvar::new(),
        })
    }

    pub(crate) fn write(&self, data: &[u8]) -> bool {
        self.update(|state| state.model.write(data).is_ok())
    }

    pub(crate) fn command(&self, method: &str, params: Value) -> Result<Value, String> {
        self.update(|state| state.model.execute(method, params))
    }

    pub(crate) fn disconnect(&self) {
        self.update(|state| {
            state.model.disconnect();
            state.pending.clear();
        });
    }

    fn update<T>(&self, operation: impl FnOnce(&mut LocalState) -> T) -> T {
        let result = operation(&mut self.state.lock().unwrap());
        self.changed.notify_all();
        result
    }

    pub(crate) fn receive(&self, timeout: Duration) -> Option<Vec<u8>> {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().unwrap();
        loop {
            if state.pending.is_empty() {
                let packets = state.model.drain();
                state.pending.extend(packets);
            }
            if let Some(packet) = state.pending.pop_front() {
                return Some(packet);
            }
            if !state.model.connected() {
                return Some(Vec::new());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            state = self
                .changed
                .wait_timeout(state, remaining.min(MODEL_POLL_INTERVAL))
                .unwrap()
                .0;
        }
    }
}
