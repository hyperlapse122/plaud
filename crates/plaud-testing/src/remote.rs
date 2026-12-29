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

use crate::{authorization, endpoint, ScanObserver, ATT_HEADER_BYTES, MAX_MTU, REQUEST_TIMEOUT};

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
        let request = socket_request(&url, authorization(token)?)?;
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

fn socket_request(
    url: &reqwest::Url,
    authorization: reqwest::header::HeaderValue,
) -> Result<Request<()>, String> {
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|_| "invalid emulator WebSocket request")?;
    request.headers_mut().insert(AUTHORIZATION, authorization);
    Ok(request)
}

pub(crate) fn scan(
    url: &reqwest::Url,
    authorization: reqwest::header::HeaderValue,
    timeout_ms: u32,
    observer: &dyn ScanObserver,
) -> Result<Vec<u8>, String> {
    let request = socket_request(url, authorization)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "could not create the emulator WebSocket runtime")?;
    runtime.block_on(async {
        timeout(Duration::from_millis(timeout_ms.into()), async {
            let mut connection = Connection::dial(request, Some(observer), None).await?;
            connection
                .request(json!({"type":"scan_start"}))
                .await?
                .ok_or("the emulator refused the scan")?;
            loop {
                let message = connection.read().await?;
                if message["type"] == "advertisement" && message["deviceId"] == DEVICE {
                    return message["manufacturerData"]
                        .as_str()
                        .and_then(|data| STANDARD.decode(data).ok())
                        .filter(|data| !data.is_empty())
                        .ok_or_else(|| "the emulator returned an invalid advertisement".into());
                }
            }
        })
        .await
        .map_err(|_| "emulator scan timed out")?
    })
}

struct Connection {
    socket: Socket,
    id: String,
    request_id: u64,
    packets: Option<sync::SyncSender<Vec<u8>>>,
}

impl Connection {
    async fn dial(
        request: Request<()>,
        observer: Option<&dyn ScanObserver>,
        packets: Option<sync::SyncSender<Vec<u8>>>,
    ) -> Result<Self, String> {
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE_BYTES))
            .max_frame_size(Some(MAX_MESSAGE_BYTES));
        let mut reported = false;
        let socket = loop {
            match connect_async_with_config(request.clone(), Some(config), true).await {
                Ok((socket, _)) => break socket,
                Err(SocketError::Http(response)) => {
                    return Err(format!(
                        "the emulator WebSocket returned {}",
                        response.status().as_u16()
                    ))
                }
                Err(SocketError::Io(_)) if observer.is_some() => {
                    if !reported {
                        observer.unwrap().unavailable();
                        reported = true;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(_) => return Err("could not open the emulator WebSocket".into()),
            }
        };
        Ok(Self {
            socket,
            id: String::new(),
            request_id: 0,
            packets,
        })
    }

    async fn open(
        request: Request<()>,
        packets: sync::SyncSender<Vec<u8>>,
    ) -> Result<(Self, usize), String> {
        let mut connection = Self::dial(request, None, Some(packets)).await?;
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
                Some("error") if response["message"].is_string() => {
                    return match response["code"].as_str() {
                        Some("stale_connection") => {
                            Err("the emulator GATT connection closed".into())
                        }
                        Some(
                            "bad_message"
                            | "device_unavailable"
                            | "unknown_characteristic"
                            | "mtu_exceeded"
                            | "internal",
                        ) => Ok(None),
                        _ => Err("the emulator returned an invalid GATT response".into()),
                    };
                }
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
                        .as_ref()
                        .ok_or("unexpected notification during scan")?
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
