use std::{sync::Arc, time::Duration};

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use plaud_model::Model;
use serde_json::{json, Value};
use tokio::{
    sync::{mpsc, watch},
    time::{interval, interval_at, timeout, Instant, MissedTickBehavior},
};

use crate::{
    stopped,
    wire::{
        self, Characteristic, Request, WireError, ATT_HEADER_SIZE, DEVICE_ID, MIN_MTU, NOTIFY,
        SERVICE, WRITE,
    },
    State,
};

const ADVERTISE_INTERVAL: Duration = Duration::from_secs(1);
const PING_INTERVAL: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Clone)]
struct Phone {
    outgoing: mpsc::Sender<Vec<Value>>,
    overflow: watch::Sender<bool>,
}

impl Phone {
    fn send(&self, messages: Vec<Value>) {
        if !messages.is_empty() && self.outgoing.try_send(messages).is_err() {
            self.overflow.send_replace(true);
        }
    }

    fn same_socket(&self, phone: &Self) -> bool {
        self.outgoing.same_channel(&phone.outgoing)
    }
}

struct Connection {
    id: String,
    phone: Phone,
    mtu: usize,
    subscribed: bool,
}

pub(crate) enum Backend {
    Model(Box<Model>),
    Guest(crate::guest::Port),
}

impl Backend {
    pub fn model(&self) -> Option<&Model> {
        match self {
            Self::Model(model) => Some(model),
            Self::Guest(_) => None,
        }
    }

    pub fn model_mut(&mut self) -> Result<&mut Model, String> {
        match self {
            Self::Model(model) => Ok(model),
            Self::Guest(_) => Err("model controls are unavailable for a guest".into()),
        }
    }

    fn connected(&self) -> bool {
        match self {
            Self::Model(model) => model.connected(),
            Self::Guest(port) => port.connected(),
        }
    }

    fn connect(&mut self) -> Result<(), String> {
        match self {
            Self::Model(model) => model.connect(),
            Self::Guest(port) => port.connect(),
        }
    }

    pub fn disconnect(&mut self, lost: bool) {
        match self {
            Self::Model(model) if lost => model.drop_link(),
            Self::Model(model) => model.disconnect(),
            Self::Guest(port) => port.disconnect(),
        }
    }
}

pub(crate) struct Device {
    pub backend: Backend,
    connection: Option<Connection>,
    next_id: u64,
}

impl Device {
    pub fn new(backend: Backend) -> Self {
        Self {
            backend,
            connection: None,
            next_id: 0,
        }
    }

    // Drain the model even with no subscriber so deadlines and event history keep advancing.
    pub fn drain(&mut self, last_event: u64) -> u64 {
        let packets = match &mut self.backend {
            Backend::Model(model) => model.drain(),
            Backend::Guest(port) => port.drain(),
        };
        if let Some(connection) = &self.connection {
            if connection.subscribed {
                let mut notifications = Vec::with_capacity(packets.len());
                for mut data in packets {
                    let limit = connection.mtu - ATT_HEADER_SIZE;
                    if data.len() > limit {
                        if let Backend::Model(model) = &mut self.backend {
                            model.notification_cut(data.len(), limit);
                        }
                        data.truncate(limit);
                    }
                    notifications.push(json!({
                        "type": "notification",
                        "connectionId": connection.id,
                        "service": SERVICE,
                        "characteristic": NOTIFY,
                        "data": STANDARD.encode(data)
                    }));
                }
                connection.phone.send(notifications);
            }
        }

        let events = self
            .backend
            .model()
            .map_or_else(Vec::new, |model| model.events(last_event));
        if !self.backend.connected() {
            if let Some(connection) = self.connection.take() {
                let reason = events
                    .iter()
                    .rev()
                    .find(|event| event["kind"] == "disconnected")
                    .and_then(|event| event["reason"].as_str())
                    .unwrap_or("the connection to the device closed");
                connection.phone.send(vec![json!({
                    "type": "disconnected",
                    "connectionId": connection.id,
                    "reason": reason
                })]);
            }
        }
        events
            .last()
            .and_then(|event| event["seq"].as_u64())
            .unwrap_or(last_event)
    }

    fn advertisement(&self) -> Option<Value> {
        let data = self.backend.model()?.advertisement();
        (!data.is_empty()).then(|| {
            json!({
                "type": "advertisement",
                "deviceId": DEVICE_ID,
                "manufacturerData": STANDARD.encode(data)
            })
        })
    }

    fn answer(&mut self, phone: &Phone, scanning: &mut bool, message: Message) -> Vec<Value> {
        let value = match message {
            Message::Text(text) => serde_json::from_str(&text),
            _ => return vec![WireError::bad_message("the message is not JSON").response(None)],
        };
        let Ok(value) = value else {
            return vec![WireError::bad_message("the message is not JSON").response(None)];
        };
        let (id, command, request) = match wire::parse(&value) {
            Ok(request) => request,
            Err(error) => return vec![error.response(wire::request_id(&value))],
        };
        let mut response = json!({"type":"response", "requestId":id, "command":command});
        if let Err(error) = self.handle(phone, scanning, request, &mut response) {
            return vec![error.response(Some(id))];
        }
        let mut replies = vec![response];
        if command == "scan_start" {
            replies.extend(self.advertisement());
        }
        replies
    }

    fn handle(
        &mut self,
        phone: &Phone,
        scanning: &mut bool,
        request: Request<'_>,
        response: &mut Value,
    ) -> Result<(), WireError> {
        match request {
            Request::Scan(enabled) => *scanning = enabled,
            Request::Connect(device_id) => {
                if device_id != DEVICE_ID
                    || self.connection.is_some()
                    || self.backend.connect().is_err()
                {
                    return Err(WireError::new(
                        "device_unavailable",
                        "the device does not advertise",
                    ));
                }
                self.next_id += 1;
                let id = self.next_id.to_string();
                response["connectionId"] = json!(id);
                response["mtu"] = json!(MIN_MTU);
                self.connection = Some(Connection {
                    id,
                    phone: phone.clone(),
                    mtu: MIN_MTU,
                    subscribed: false,
                });
            }
            Request::Disconnect(id) => {
                self.connection_for(phone, id)?;
                self.connection = None;
                self.backend.disconnect(false);
            }
            Request::Mtu(id, mtu) => {
                self.connection_for(phone, id)?.mtu = mtu;
                response["mtu"] = json!(mtu);
            }
            Request::Subscribe(id, characteristic, enabled) => {
                let connection = self.connection_for(phone, id)?;
                require_characteristic(characteristic, NOTIFY)?;
                connection.subscribed = enabled;
            }
            Request::Write(id, characteristic, data) => {
                let connection = self.connection_for(phone, id)?;
                require_characteristic(characteristic, WRITE)?;
                let limit = connection.mtu - ATT_HEADER_SIZE;
                if data.len() > limit {
                    return Err(WireError::new(
                        "mtu_exceeded",
                        format!(
                            "the write has {} bytes, and the MTU allows {limit}",
                            data.len()
                        ),
                    ));
                }
                match &mut self.backend {
                    Backend::Model(model) => model.write(&data),
                    Backend::Guest(port) => port.write(data),
                }
                .map_err(|_| WireError::new("internal", "the emulator failed"))?;
            }
        }
        Ok(())
    }

    fn connection_for(&mut self, phone: &Phone, id: &str) -> Result<&mut Connection, WireError> {
        self.connection
            .as_mut()
            .filter(|connection| connection.id == id && connection.phone.same_socket(phone))
            .ok_or_else(|| {
                WireError::new("stale_connection", "the connection does not exist any more")
            })
    }
}

fn require_characteristic(
    characteristic: Characteristic<'_>,
    expected: &str,
) -> Result<(), WireError> {
    if !characteristic.service.eq_ignore_ascii_case(SERVICE)
        || !characteristic.uuid.eq_ignore_ascii_case(expected)
    {
        return Err(WireError::new(
            "unknown_characteristic",
            "the device has no such characteristic for this command",
        ));
    }
    Ok(())
}

pub(crate) async fn serve(mut socket: WebSocket, state: Arc<State>) {
    let (outgoing, mut pending) = mpsc::channel(32);
    let (overflow, lost) = watch::channel(false);
    let phone = Phone { outgoing, overflow };
    let mut scanning = false;
    let mut advertising = interval(ADVERTISE_INTERVAL);
    advertising.set_missed_tick_behavior(MissedTickBehavior::Skip);
    advertising.tick().await;
    let mut ping = interval_at(Instant::now() + PING_INTERVAL, PING_INTERVAL);
    ping.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut pong_received = true;
    let mut events = state.events.subscribe();
    let mut was_connected = state.device.lock().unwrap().backend.connected();
    let shutdown = stopped(state.stop.subscribe());
    let overflowed = stopped(lost);
    tokio::pin!(shutdown, overflowed);

    'socket: loop {
        tokio::select! {
            _ = &mut shutdown => {
                send(&mut socket, Message::Close(Some(CloseFrame { code: 1001, reason: "".into() }))).await;
                break;
            }
            _ = &mut overflowed => break,
            Some(batch) = pending.recv() => {
                for value in batch {
                    if !send(&mut socket, Message::Text(value.to_string().into())).await {
                        break 'socket;
                    }
                }
            }
            frame = socket.recv() => match frame {
                Some(Ok(Message::Pong(_))) => pong_received = true,
                Some(Ok(Message::Ping(_))) => {}
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(message)) => {
                    let replies = state.update(|device| device.answer(&phone, &mut scanning, message));
                    phone.send(replies);
                }
            },
            _ = ping.tick() => {
                if !pong_received || !send(&mut socket, Message::Ping(Default::default())).await {
                    break;
                }
                pong_received = false;
            }
            _ = advertising.tick() => {
                if scanning {
                    let advertisement = state.device.lock().unwrap().advertisement();
                    phone.send(advertisement.into_iter().collect());
                }
            }
            _ = events.changed() => {
                let device = state.device.lock().unwrap();
                let connected = device.backend.connected();
                if scanning && was_connected && !connected {
                    phone.send(device.advertisement().into_iter().collect());
                }
                was_connected = connected;
            }
        }
    }

    state.update(|device| {
        if device
            .connection
            .as_ref()
            .is_some_and(|connection| connection.phone.same_socket(&phone))
        {
            device.connection = None;
            device.backend.disconnect(true);
        }
    });
}

async fn send(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        timeout(WRITE_TIMEOUT, socket.send(message)).await,
        Ok(Ok(()))
    )
}
