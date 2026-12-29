//! Transport for a board owned by a separate runtime thread.

use std::{
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use super::Server;

const QUEUE_DEPTH: usize = 32;

/// One connection to the authenticated loopback socket. Each reconnect gets
/// fresh queues so delayed output cannot be routed to a different client.
pub struct GuestConnection {
    pub writes: Receiver<Vec<u8>>,
    pub notifications: SyncSender<Vec<u8>>,
}

type Pending = Arc<Mutex<Option<GuestConnection>>>;

/// A disconnect can revoke an unclaimed session. The bounded channel only
/// signals that the current session changed, so it never holds stale links.
pub struct GuestListener {
    pending: Pending,
    ready: Receiver<()>,
}

impl GuestListener {
    pub fn recv_timeout(&self, timeout: Duration) -> Result<GuestConnection, RecvTimeoutError> {
        let start = Instant::now();
        loop {
            self.ready
                .recv_timeout(timeout.saturating_sub(start.elapsed()))?;
            if let Some(link) = self.pending.lock().unwrap().take() {
                return Ok(link);
            }
        }
    }
}

pub(crate) struct Port {
    pending: Pending,
    ready: SyncSender<()>,
    active: Option<Peer>,
}

struct Peer {
    writes: SyncSender<Vec<u8>>,
    notifications: Receiver<Vec<u8>>,
}

impl Port {
    pub fn connect(&mut self) -> Result<(), String> {
        let (input, writes) = mpsc::sync_channel(QUEUE_DEPTH);
        let (notifications, output) = mpsc::sync_channel(QUEUE_DEPTH);
        let mut pending = self.pending.lock().unwrap();
        *pending = Some(GuestConnection {
            writes,
            notifications,
        });
        if let Err(TrySendError::Disconnected(_)) = self.ready.try_send(()) {
            *pending = None;
            return Err("the guest cannot accept a connection".into());
        }
        self.active = Some(Peer {
            writes: input,
            notifications: output,
        });
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.pending.lock().unwrap().take();
        self.active = None;
    }

    pub fn connected(&self) -> bool {
        self.active.is_some()
    }

    pub fn write(&self, data: Vec<u8>) -> Result<(), String> {
        self.active
            .as_ref()
            .ok_or("the guest disconnected")?
            .writes
            .try_send(data)
            .map_err(|_| "the guest cannot accept a write".into())
    }

    pub fn drain(&mut self) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        if let Some(peer) = &self.active {
            for _ in 0..QUEUE_DEPTH {
                match peer.notifications.try_recv() {
                    Ok(packet) => packets.push(packet),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.disconnect();
                        break;
                    }
                }
            }
        }
        packets
    }
}

impl Server {
    /// Listen for GATT writes only. The runtime owns the receiver and supplies
    /// the notifications. No model, discovery data or HTTP controls are installed.
    pub fn guest() -> Result<(Self, GuestListener), String> {
        let (ready, receiver) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(None));
        let port = Port {
            pending: pending.clone(),
            ready,
            active: None,
        };
        let server = Self::listen(
            super::gatt::Backend::Guest(port),
            Some(0),
            false,
            super::random_token()?,
        )?;
        Ok((
            server,
            GuestListener {
                pending,
                ready: receiver,
            },
        ))
    }
}
