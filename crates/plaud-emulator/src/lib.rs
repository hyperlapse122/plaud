#![forbid(unsafe_code)]

mod firmware;
mod gatt;
mod guest;
pub use guest::{GuestConnection, GuestListener};
mod http;
mod wire;

use std::{
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddrV4, TcpStream},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::Duration,
};

use axum::Router;
use plaud_firmware::Recorder;
use plaud_model::Model;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::{
    net::{TcpListener, TcpSocket},
    sync::watch,
};
use tokio_util::task::TaskTracker;

use crate::gatt::{Backend, Device};

pub const DEFAULT_PORT: u16 = 47821;

struct State {
    device: Mutex<Device>,
    token_digest: [u8; 32],
    events: watch::Sender<u64>,
    stop: watch::Sender<bool>,
    sockets: TaskTracker,
}

impl State {
    fn update<T>(&self, operation: impl FnOnce(&mut Device) -> T) -> T {
        let mut device = self.device.lock().unwrap();
        let result = operation(&mut device);
        let last_event = device.drain(*self.events.borrow());
        self.events.send_if_modified(|current| {
            if last_event == *current {
                return false;
            }
            *current = last_event;
            true
        });
        result
    }

    fn status(&self) -> Value {
        self.device.lock().unwrap().backend.status()
    }

    fn events(&self, since: u64) -> Vec<Value> {
        self.device
            .lock()
            .unwrap()
            .backend
            .model()
            .map_or_else(Vec::new, |m| m.events(since))
    }
}

/// An authenticated WebSocket server backed by a model, a running application, or an external runtime.
pub struct Server {
    state: Arc<State>,
    addr: SocketAddrV4,
    token: String,
    lan: bool,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Server {
    pub fn start(mut options: Value) -> Result<Self, String> {
        if options.is_null() {
            options = json!({});
        }
        let options = options
            .as_object_mut()
            .ok_or("server options must be an object")?;
        let port = options
            .remove("port")
            .map(|value| {
                value
                    .as_u64()
                    .and_then(|port| u16::try_from(port).ok())
                    .ok_or("port must be an integer from 0 to 65535")
            })
            .transpose()?;
        let lan = options
            .remove("lan")
            .map(|value| value.as_bool().ok_or("lan must be true or false"))
            .transpose()?
            .unwrap_or(false);
        let token = match options.remove("token") {
            Some(Value::String(token)) => token,
            Some(_) => return Err("the token must be text".into()),
            None => random_token()?,
        };

        options
            .entry("deadlines")
            .or_insert_with(|| json!({"handshakeMs":15000,"answerMs":10000}));
        let model = Model::new(Value::Object(std::mem::take(options)))?;
        Self::listen(Backend::Model(Box::new(model)), port, lan, token)
    }

    /// Serves the radio, the display and the hardware controls of a booted recorder.
    pub fn firmware(
        recorder: Recorder,
        port: Option<u16>,
        lan: bool,
        token: Option<String>,
    ) -> Result<Self, String> {
        let token = token.map_or_else(random_token, Ok)?;
        Self::listen(Backend::Firmware(Box::new(recorder)), port, lan, token)
    }

    fn listen(
        backend: Backend,
        port: Option<u16>,
        lan: bool,
        token: String,
    ) -> Result<Self, String> {
        if token.encode_utf16().count() < 8 {
            return Err("the token needs 8 characters at least".into());
        }
        let (events, _) = watch::channel(0);
        let (stop, shutdown) = watch::channel(false);
        let state = Arc::new(State {
            device: Mutex::new(Device::new(backend)),
            token_digest: Sha256::digest(token.as_bytes()).into(),
            events,
            stop,
            sockets: TaskTracker::new(),
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        let listener = {
            let _guard = runtime.enter();
            match bind(port.unwrap_or(DEFAULT_PORT), lan) {
                Err(error) if port.is_none() && error.kind() == ErrorKind::AddrInUse => {
                    bind(0, lan)
                }
                result => result,
            }
            .map_err(|error| format!("could not listen: {error}"))?
        };
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let worker_state = Arc::clone(&state);
        let worker = thread::Builder::new()
            .name("plaud-server".into())
            .spawn(move || runtime.block_on(run(listener, worker_state, shutdown)))
            .map_err(|error| error.to_string())?;
        Ok(Self {
            state,
            addr,
            token,
            lan,
            worker: Mutex::new(Some(worker)),
        })
    }

    pub fn url(&self) -> String {
        format!("ws://{}/gatt", self.addr)
    }

    pub fn token(&self) -> String {
        self.token.clone()
    }

    pub fn status(&self) -> Value {
        self.state.status()
    }

    pub fn events(&self, since: u64) -> Vec<Value> {
        self.state.events(since)
    }

    pub fn execute(&self, method: &str, params: Value) -> Result<Value, String> {
        self.state
            .update(|device| device.backend.execute(method, params))
    }

    pub fn close(&self) {
        if let Some(worker) = self.worker.lock().unwrap().take() {
            self.state.stop.send_replace(true);
            let _ = worker.join();
        }
    }

    pub fn start_line(&self) -> Value {
        let mut line = json!({
            "url": self.url(),
            "httpUrl": format!("http://{}", self.addr),
            "token": self.token,
            "port": self.addr.port()
        });
        if self.lan {
            let urls: Vec<String> = if_addrs::get_if_addrs()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|interface| match interface.ip() {
                    std::net::IpAddr::V4(ip) if !interface.is_loopback() => {
                        Some(format!("ws://{ip}:{}/gatt", self.addr.port()))
                    }
                    _ => None,
                })
                .collect();
            line["lanUrls"] = json!(urls);
        }
        line
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.close();
    }
}

fn bind(port: u16, lan: bool) -> std::io::Result<TcpListener> {
    let loopback = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    if lan
        && port != 0
        && TcpStream::connect_timeout(&loopback.into(), Duration::from_millis(100)).is_ok()
    {
        return Err(ErrorKind::AddrInUse.into());
    }
    let ip = if lan {
        Ipv4Addr::UNSPECIFIED
    } else {
        Ipv4Addr::LOCALHOST
    };
    let socket = TcpSocket::new_v4()?;
    #[cfg(unix)]
    socket.set_reuseaddr(true)?;
    socket.bind(SocketAddrV4::new(ip, port).into())?;
    socket.listen(1024)
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|error| format!("could not generate a token: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

async fn run(
    listener: tokio::net::TcpListener,
    state: Arc<State>,
    shutdown: watch::Receiver<bool>,
) {
    let app = Router::new()
        .fallback(http::route)
        .with_state(state.clone());
    let clock = tokio::spawn({
        let state = state.clone();
        async move {
            let mut tick = tokio::time::interval(Duration::from_millis(10));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                state.update(|_| ());
            }
        }
    });
    let serve = axum::serve(listener, app).with_graceful_shutdown(stopped(shutdown.clone()));
    let finish = async {
        let _ = serve.await;
        state.sockets.close();
        state.sockets.wait().await;
    };
    tokio::pin!(finish);
    tokio::select! {
        _ = &mut finish => {}
        _ = stopped(shutdown) => {
            let _ = tokio::time::timeout(Duration::from_millis(500), finish).await;
        }
    }
    clock.abort();
    state.update(|device| device.backend.disconnect(true));
}

async fn stopped(mut stop: watch::Receiver<bool>) {
    let _ = stop.wait_for(|stopped| *stopped).await;
}
