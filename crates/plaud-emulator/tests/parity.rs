use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    sync::mpsc,
    thread,
    time::Duration,
};

use plaud_emulator::Server;
use serde_json::{json, Value};
use tungstenite::{client, Message, WebSocket};

const TOKEN: &str = "synthetic-parity-token";
const TIMEOUT: Duration = Duration::from_secs(3);
const UPGRADE: &str = "Connection: Upgrade\r\nUpgrade: websocket\r\n";
const SERVICE: &str = "00001910-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "00002bb1-0000-1000-8000-00805f9b34fb";

fn server(lan: bool) -> Server {
    Server::start(json!({"port": 0, "token": TOKEN, "lan": lan})).unwrap()
}

fn tcp(server: &Server) -> TcpStream {
    let port = server.start_line()["port"].as_u64().unwrap() as u16;
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    stream.set_write_timeout(Some(TIMEOUT)).unwrap();
    stream
}

fn http_status(stream: TcpStream, path: &str, headers: &str) -> (String, BufReader<TcpStream>) {
    let mut stream = BufReader::new(stream);
    write!(
        stream.get_mut(),
        "GET {path} HTTP/1.1\r\nHost: localhost\r\n{headers}\r\n"
    )
    .unwrap();
    let mut status = String::new();
    stream.read_line(&mut status).unwrap();
    (status, stream)
}

fn websocket(server: &Server) -> WebSocket<TcpStream> {
    client(format!("{}?token={TOKEN}", server.url()), tcp(server))
        .unwrap()
        .0
}

fn exchange(socket: &mut WebSocket<TcpStream>, message: Value) -> Value {
    socket.send(Message::text(message.to_string())).unwrap();
    serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap()
}

fn connect(socket: &mut WebSocket<TcpStream>) -> Value {
    let reply = exchange(
        socket,
        json!({"type":"connect", "deviceId":"emulated-note-pro", "requestId":1}),
    );
    assert_eq!(
        (reply["type"].as_str(), reply["mtu"].as_u64()),
        (Some("response"), Some(23))
    );
    reply["connectionId"].as_str().unwrap();
    reply["connectionId"].clone()
}

#[test]
fn malformed_gatt_requests_keep_their_usable_id_and_leave_the_link_running() {
    let server = server(false);
    let mut phone = websocket(&server);
    let connection = connect(&mut phone);
    let mut cases = [
        (json!([]), Value::Null),
        (json!({"type":"scan_start"}), Value::Null),
        (json!({"type":"connect","requestId":2}), json!(2)),
        (
            json!({
                "type":"request_mtu","requestId":3,"connectionId":connection,"mtu":22,
            }),
            json!(3),
        ),
        (
            json!({
                "type":"write","requestId":4,"connectionId":connection,"service":SERVICE,
                "characteristic":WRITE,"data":"*",
            }),
            json!(4),
        ),
    ];
    for (message, id) in &mut cases {
        let reply = exchange(&mut phone, message.take());
        assert_eq!(reply["type"], "error");
        assert_eq!(reply["code"], "bad_message");
        assert_eq!(reply["requestId"], *id);
        assert!(reply["message"].is_string());
    }

    let reply = exchange(
        &mut phone,
        json!({
            "type":"request_mtu", "requestId":5, "connectionId":connection, "mtu":23,
        }),
    );
    assert_eq!(reply["type"], "response");
    assert_eq!(reply["requestId"], 5);
    assert_eq!(reply["mtu"], 23);
    assert_eq!(server.status()["connection"], "connected");
}

#[test]
fn rejects_an_unusable_path_for_http_and_upgrades_then_accepts_gatt() {
    let server = server(false);
    for headers in ["", UPGRADE] {
        let (status, _) = http_status(tcp(&server), "//", headers);
        assert_eq!(status, "HTTP/1.1 401 Unauthorized\r\n");
    }
    let mut phone = websocket(&server);
    connect(&mut phone);
    assert_eq!(server.status()["connection"], "connected");
}

#[test]
fn shutdown_finishes_with_a_refused_client_still_holding_its_socket() {
    let server = server(false);
    let (status, mut refused) = http_status(tcp(&server), "/gatt", UPGRADE);
    assert_eq!(status, "HTTP/1.1 401 Unauthorized\r\n");

    let mut side = websocket(&server);
    connect(&mut side);
    let (closed, done) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        server.close();
        closed.send(()).unwrap();
    });
    done.recv_timeout(TIMEOUT)
        .expect("shutdown waited for the refused client");
    worker.join().unwrap();
    assert!(matches!(side.read(), Ok(Message::Close(_))));
    let mut response = String::new();
    refused.read_to_string(&mut response).unwrap();
    assert!(response.contains("the token is missing or wrong"));
}

#[test]
fn reports_only_lan_urls_when_lan_is_enabled_and_still_requires_a_token() {
    let local = server(false);
    assert!(local.start_line().get("lanUrls").is_none());
    let lan = server(true);
    let startup = lan.start_line();
    let urls = startup["lanUrls"].as_array().unwrap();
    let port = startup["port"].as_u64().unwrap() as u16;
    for url in urls {
        let url = url::Url::parse(url.as_str().unwrap()).unwrap();
        assert_eq!(url.scheme(), "ws");
        assert!(matches!(url.host(), Some(url::Host::Ipv4(ip)) if !ip.is_loopback()));
        assert_eq!(url.port(), Some(port));
        assert_eq!(url.path(), "/gatt");
    }
    let (status, _) = http_status(tcp(&lan), "/api/status", "");
    assert_eq!(status, "HTTP/1.1 401 Unauthorized\r\n");
    let (authorized, _) = http_status(
        tcp(&lan),
        "/api/status",
        &format!("Authorization: Bearer {TOKEN}\r\n"),
    );
    assert_eq!(authorized, "HTTP/1.1 200 OK\r\n");
}
