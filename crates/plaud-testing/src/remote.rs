use std::{
    sync::{mpsc as sync, Mutex},
    thread::{self, JoinHandle},
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::{
    net::TcpStream,
    sync::{mpsc, watch},
    time::timeout,
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{
        client::IntoClientRequest,
        http::{header::AUTHORIZATION, Request},
        protocol::WebSocketConfig,
        Error as SocketError, Message,
    },
    MaybeTlsStream, WebSocketStream,
};

use crate::{authorization, endpoint, ATT_HEADER_BYTES, MAX_MTU, REQUEST_TIMEOUT};

const DEVICE: &str = "emulated-note-pro";
const SERVICE: &str = "00001910-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "00002bb0-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "00002bb1-0000-1000-8000-00805f9b34fb";
const CLOSE_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_MESSAGE_BYTES: usize = 64 * 1024;
const MAX_NOTIFICATION_QUEUE: usize = 1024;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Write {
    data: Vec<u8>,
    reply: sync::SyncSender<bool>,
}

pub(crate) struct RemoteLink {
    writes: mpsc::Sender<Write>,
    notices: Mutex<sync::Receiver<Vec<u8>>>,
    stop: watch::Sender<bool>,
    worker: Mutex<Option<JoinHandle<()>>>,
    write_limit: usize,
}

impl RemoteLink {
    pub(crate) fn open(url: &str, token: &str) -> Result<Self, String> {
        let url = endpoint(url)?;
        if url.scheme() != "ws" || url.path() != "/gatt" {
            return Err("expected a ws:// emulator GATT URL".into());
        }
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|_| "invalid emulator WebSocket request")?;
        request
            .headers_mut()
            .insert(AUTHORIZATION, authorization(token)?);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "could not create the emulator WebSocket runtime")?;
        let (ready, opened) = sync::sync_channel(1);
        let (outgoing, writes) = mpsc::channel(16);
        let (packets, notices) = sync::sync_channel(MAX_NOTIFICATION_QUEUE);
        let (stop, shutdown) = watch::channel(false);
        let worker = thread::Builder::new()
            .name("plaud-test-link".into())
            .spawn(move || {
                runtime.block_on(async move {
                    match timeout(REQUEST_TIMEOUT, Connection::open(request, packets)).await {
                        Ok(Ok((connection, mtu))) => {
                            if ready.send(Ok(mtu)).is_ok() {
                                connection.serve(writes, shutdown).await;
                            }
                        }
                        Ok(Err(error)) => {
                            let _ = ready.send(Err(error));
                        }
                        Err(_) => {
                            let _ = ready.send(Err("emulator WebSocket setup timed out".into()));
                        }
                    }
                });
            })
            .map_err(|_| "could not start the emulator WebSocket worker")?;
        let mtu = match opened.recv() {
            Ok(Ok(mtu)) => mtu,
            result => {
                let _ = worker.join();
                return Err(result
                    .ok()
                    .and_then(Result::err)
                    .unwrap_or_else(|| "the emulator WebSocket stopped during setup".into()));
            }
        };
        Ok(Self {
            writes: outgoing,
            notices: Mutex::new(notices),
            stop,
            worker: Mutex::new(Some(worker)),
            write_limit: mtu - ATT_HEADER_BYTES,
        })
    }

    pub(crate) fn write(&self, data: Vec<u8>) -> bool {
        if data.len() > self.write_limit || *self.stop.borrow() {
            return false;
        }
        let (reply, received) = sync::sync_channel(1);
        self.writes.try_send(Write { data, reply }).is_ok() && received.recv().unwrap_or(false)
    }

    pub(crate) fn receive(&self, timeout: Duration) -> Option<Vec<u8>> {
        if *self.stop.borrow() {
            return Some(Vec::new());
        }
        match self.notices.lock().unwrap().recv_timeout(timeout) {
            Ok(data) => Some(data),
            Err(sync::RecvTimeoutError::Timeout) => None,
            Err(sync::RecvTimeoutError::Disconnected) => Some(Vec::new()),
        }
    }

    pub(crate) fn disconnect(&self) {
        self.stop.send_replace(true);
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.join();
        }
    }
}

impl Drop for RemoteLink {
    fn drop(&mut self) {
        self.disconnect();
    }
}

struct Connection {
    socket: Socket,
    id: String,
    request_id: u64,
    packets: sync::SyncSender<Vec<u8>>,
}

impl Connection {
    async fn open(
        request: Request<()>,
        packets: sync::SyncSender<Vec<u8>>,
    ) -> Result<(Self, usize), String> {
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE_BYTES))
            .max_frame_size(Some(MAX_MESSAGE_BYTES));
        let (socket, _) = connect_async_with_config(request, Some(config), true)
            .await
            .map_err(|error| match error {
                SocketError::Http(response) => {
                    format!(
                        "the emulator WebSocket returned {}",
                        response.status().as_u16()
                    )
                }
                _ => "could not open the emulator WebSocket".into(),
            })?;
        let mut connection = Self {
            socket,
            id: String::new(),
            request_id: 0,
            packets,
        };
        let response = connection
            .request(json!({ "type": "connect", "deviceId": DEVICE }))
            .await?
            .ok_or("the emulator refused the GATT connection")?;
        connection.id = response["connectionId"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("the emulator did not provide a connection ID")?
            .to_owned();
        let response = connection
            .request(json!({
                "type": "request_mtu", "connectionId": connection.id, "mtu": MAX_MTU
            }))
            .await?
            .ok_or("the emulator refused to negotiate an MTU")?;
        let mtu = response["mtu"]
            .as_u64()
            .and_then(|mtu| usize::try_from(mtu).ok())
            .filter(|mtu| (244..=MAX_MTU).contains(mtu))
            .ok_or("the emulator did not negotiate an MTU between 244 and 517")?;
        connection
            .request(json!({
                "type": "subscribe", "connectionId": connection.id, "service": SERVICE,
                "characteristic": NOTIFY, "enable": true
            }))
            .await?
            .ok_or("the emulator refused the notification subscription")?;
        Ok((connection, mtu))
    }

    async fn request(&mut self, mut request: Value) -> Result<Option<Value>, String> {
        self.request_id += 1;
        request["requestId"] = json!(self.request_id);
        self.socket
            .send(Message::Text(request.to_string().into()))
            .await
            .map_err(|_| "could not write to the emulator WebSocket")?;
        loop {
            let response = self.read().await?;
            if response["requestId"].as_u64() != Some(self.request_id) {
                continue;
            }
            match response["type"].as_str() {
                Some("response") if response["command"] == request["type"] => {
                    return Ok(Some(response));
                }
                Some("error") if response["code"] == "stale_connection" => {
                    return Err("the emulator GATT connection closed".into());
                }
                Some("error") => return Ok(None),
                _ => return Err("the emulator returned an invalid GATT response".into()),
            }
        }
    }

    async fn read(&mut self) -> Result<Value, String> {
        loop {
            let message = match self.socket.next().await {
                Some(Ok(Message::Text(text))) => serde_json::from_str::<Value>(&text)
                    .map_err(|_| "the emulator returned invalid GATT JSON")?,
                Some(Ok(Message::Ping(_))) => {
                    self.socket
                        .flush()
                        .await
                        .map_err(|_| "the emulator WebSocket closed")?;
                    continue;
                }
                Some(Ok(Message::Pong(_))) => continue,
                _ => return Err("the emulator WebSocket closed".into()),
            };
            match message["type"].as_str() {
                Some("notification") if message["connectionId"] == self.id => {
                    if message["service"] != SERVICE || message["characteristic"] != NOTIFY {
                        continue;
                    }
                    let packet = message["data"]
                        .as_str()
                        .and_then(|data| STANDARD.decode(data).ok())
                        .filter(|data| !data.is_empty())
                        .ok_or("the emulator returned an invalid GATT notification")?;
                    self.packets
                        .try_send(packet)
                        .map_err(|_| "the emulator notification queue is full")?;
                }
                Some("disconnected") if message["connectionId"] == self.id => {
                    return Err("the emulator GATT connection closed".into());
                }
                _ => return Ok(message),
            }
        }
    }

    async fn serve(
        mut self,
        mut writes: mpsc::Receiver<Write>,
        mut shutdown: watch::Receiver<bool>,
    ) {
        let stop = shutdown.wait_for(|stopped| *stopped);
        tokio::pin!(stop);
        loop {
            tokio::select! {
                biased;
                _ = &mut stop => break,
                write = writes.recv() => {
                    let Some(Write { data, reply }) = write else {
                        break;
                    };
                    let request = json!({
                        "type": "write", "connectionId": self.id, "service": SERVICE,
                        "characteristic": WRITE, "data": STANDARD.encode(data)
                    });
                    let response = tokio::select! {
                        biased;
                        _ = &mut stop => break,
                        response = timeout(REQUEST_TIMEOUT, self.request(request)) => response,
                    };
                    match response {
                        Ok(Ok(response)) => {
                            let _ = reply.send(response.is_some());
                        }
                        _ => return,
                    }
                }
                response = self.read() => {
                    if response.is_err() {
                        return;
                    }
                }
            }
        }
        let _ = timeout(CLOSE_TIMEOUT, async {
            let _ = self
                .request(json!({ "type": "disconnect", "connectionId": self.id }))
                .await;
            let _ = self.socket.close(None).await;
        })
        .await;
    }
}
