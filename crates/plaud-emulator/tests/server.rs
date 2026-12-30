use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use plaud_emulator::Server;
use serde_json::{json, Value};
use tungstenite::{client, client::IntoClientRequest, Message, WebSocket};
use ureq::http::{Request, Response};

const TOKEN: &str = "test-token";
const SERVICE: &str = "00001910-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "00002bb0-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "00002bb1-0000-1000-8000-00805f9b34fb";
const DEADLINE: Duration = Duration::from_secs(3);

fn start() -> Server {
    Server::start(json!({"port":0, "token":TOKEN})).unwrap()
}

fn address(server: &Server) -> String {
    let url = server.url();
    url.strip_prefix("ws://")
        .unwrap()
        .strip_suffix("/gatt")
        .unwrap()
        .into()
}

fn http(
    server: &Server,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> Response<ureq::Body> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(DEADLINE))
        .proxy(None)
        .build()
        .into();
    let mut request = Request::builder().uri(format!("http://{}{path}", address(server)));
    if let Some(token) = token {
        request = request.header("authorization", format!("bEaReR {token}"));
    }
    if let Some(body) = body {
        agent
            .run(request.method("POST").body(body.as_bytes()).unwrap())
            .unwrap()
    } else {
        agent.run(request.body(()).unwrap()).unwrap()
    }
}

fn json_body(mut reply: Response<ureq::Body>) -> Value {
    serde_json::from_str(&reply.body_mut().read_to_string().unwrap()).unwrap()
}

fn command(server: &Server, method: &str, params: Value) -> Value {
    let data = json!({"method":method, "params":params}).to_string();
    let reply = http(server, "/api/command", Some(TOKEN), Some(&data));
    assert_eq!(reply.status(), 200);
    json_body(reply)
}

fn tcp(server: &Server) -> TcpStream {
    let stream = TcpStream::connect(address(server)).unwrap();
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    stream.set_write_timeout(Some(DEADLINE)).unwrap();
    stream
}

fn socket(server: &Server) -> WebSocket<TcpStream> {
    let url = format!("{}?token={}", server.url(), server.token());
    client(url, tcp(server)).unwrap().0
}

fn send(socket: &mut WebSocket<TcpStream>, message: Value) {
    socket.send(Message::text(message.to_string())).unwrap();
}

fn receive(socket: &mut WebSocket<TcpStream>) -> Value {
    serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap()
}

fn request(socket: &mut WebSocket<TcpStream>, message: Value) -> Value {
    let id = message["requestId"].clone();
    send(socket, message);
    loop {
        let response = receive(socket);
        if response["requestId"] == id {
            return response;
        }
    }
}

fn connect(socket: &mut WebSocket<TcpStream>, id: u64) -> Value {
    request(
        socket,
        json!({"type":"connect", "requestId":id, "deviceId":"emulated-note-pro"}),
    )
}

#[test]
fn hardware_controls_follow_the_same_session_over_http() {
    let server =
        Server::start(json!({"port":0, "token":TOKEN, "now":1_700_000_000_000_u64})).unwrap();
    let control = |method| command(&server, method, json!({}))["status"]["hardware"].clone();
    assert_eq!(control("press_record")["indicator"], "waveform");
    let marked = control("press_highlight");
    assert_eq!(marked["indicator"], "purpleMarker");
    assert_eq!(marked["highlights"], 1);
    assert_eq!(marked["hapticCount"], 2);
    command(&server, "advance_time", json!({"milliseconds":5000}));
    let snapshot = json_body(http(&server, "/api/status", Some(TOKEN), None));
    assert_eq!(snapshot["hardware"]["indicator"], "whiteBlink");
    assert_eq!(snapshot["hardware"]["display"]["awake"], false);
    let awake = control("wake_display");
    assert_eq!(awake["display"]["elapsedMs"], 5000);
    assert_eq!(awake["indicator"], "waveform");
    assert_eq!(control("pause")["indicator"], "orangePause");
    assert_eq!(control("press_record")["hapticCount"], 4);
    let denied = http(
        &server,
        "/api/command",
        Some(TOKEN),
        Some(r#"{"method":"press_highlight"}"#),
    );
    assert_eq!(denied.status(), 400);
    assert_eq!(control("reset")["hapticCount"], 0);
}

#[test]
fn authenticates_routes_and_upgrades_before_routing() {
    let server = start();
    for path in [
        "/api/status",
        "/api/events",
        "/api/stream",
        "/api/command",
        "/gatt",
        "/none",
    ] {
        assert_eq!(http(&server, path, None, None).status(), 401);
        assert_eq!(http(&server, path, Some("wrong-token"), None).status(), 401);
    }
    assert_eq!(
        http(
            &server,
            "/api/status?token=test-token&token=wrong-token",
            Some(TOKEN),
            None
        )
        .status(),
        401
    );
    let status = http(
        &server,
        "/api/status?token=test-token&token=%74est-token",
        Some(TOKEN),
        None,
    );
    assert_eq!(status.status(), 200);
    assert_eq!(status.headers()["cache-control"], "no-store");
    assert!(!status.headers().contains_key("access-control-allow-origin"));
    assert_eq!(http(&server, "/none", Some(TOKEN), None).status(), 404);
    let mut upgrade = server.url().into_client_request().unwrap();
    upgrade
        .headers_mut()
        .insert("authorization", "Bearer wrong-token".parse().unwrap());
    let refused = client(upgrade, tcp(&server)).unwrap_err();
    assert!(
        matches!(refused, tungstenite::HandshakeError::Failure(tungstenite::Error::Http(reply)) if reply.status() == 401)
    );
    let mut socket = socket(&server);
    assert_eq!(connect(&mut socket, 1)["mtu"], 23);
}

#[test]
fn rejects_invalid_controls_and_applies_valid_controls() {
    let server = Server::start(
        json!({"port":0,"token":TOKEN,"recordingSeconds":[5],"now":1_800_000_000_000_u64}),
    )
    .unwrap();
    for body in [
        "{",
        "{}",
        r#"{"method":"toString"}"#,
        r#"{"method":"set_battery"}"#,
        r#"{"method":"set_battery","params":{"level":101}}"#,
        r#"{"method":"pause","params":{"now":true}}"#,
        r#"{"method":"pause"}"#,
    ] {
        let denied = http(&server, "/api/command", Some(TOKEN), Some(body));
        assert_eq!(denied.status(), 400, "{body}");
        assert!(json_body(denied)["error"].is_string());
    }
    let large = "x".repeat(64 * 1024 + 1);
    assert_eq!(
        http(&server, "/api/command", Some(TOKEN), Some(&large)).status(),
        413
    );
    assert_eq!(
        command(&server, "press_record", json!({}))["status"]["recording"]["state"],
        "recording"
    );
    assert_eq!(
        command(&server, "pause", json!({}))["status"]["recording"]["state"],
        "paused"
    );
    assert_eq!(
        command(&server, "resume", json!({}))["status"]["recording"]["state"],
        "recording"
    );
    command(&server, "advance_time", json!({"milliseconds":2000}));
    assert!(command(&server, "press_record", json!({}))["status"]["recording"].is_null());
    assert_eq!(
        command(&server, "set_battery", json!({"level":7}))["status"]["battery"]["level"],
        7
    );
    assert_eq!(
        command(&server, "set_usb_disk", json!({"on":true}))["status"]["usbDisk"],
        true
    );
    assert_eq!(
        command(&server, "set_fault", json!({"fault":"storage_full"}))["status"]["fault"],
        "storage_full"
    );
    assert_eq!(
        command(
            &server,
            "add_recording",
            json!({"seconds":3,"startedAt":1_700_000_000})
        )["result"]["sessionId"],
        1_700_000_000
    );
    assert_eq!(server.status()["recordings"].as_array().unwrap().len(), 3);
    let status = command(&server, "reset", json!({}))["status"].clone();
    assert_eq!(status["battery"]["level"], 82);
    assert_eq!(status["usbDisk"], false);
    assert!(status["fault"].is_null());
    assert_eq!(status["recordings"].as_array().unwrap().len(), 1);
}

#[test]
fn replays_events_and_streams_live_updates() {
    let server = start();
    let mut phone = socket(&server);
    let connection = connect(&mut phone, 1)["connectionId"].clone();
    request(
        &mut phone,
        json!({"type":"write","requestId":2,"connectionId":connection,"service":SERVICE,"characteristic":WRITE,"data":"EP4BACo="}),
    );
    command(&server, "set_battery", json!({"level":20}));
    let events = server.events(0);
    assert!(events
        .iter()
        .any(|event| event["kind"] == "battery" && event["level"] == 20));
    assert!(!events.iter().any(|event| event.to_string().contains(TOKEN)));
    let seq = events[events.len() - 2]["seq"].as_u64().unwrap();
    let replay = http(
        &server,
        &format!("/api/events?since={seq}"),
        Some(TOKEN),
        None,
    );
    assert_eq!(
        json_body(replay),
        json!({"events": &events[events.len() - 1..]})
    );
    assert_eq!(
        http(&server, "/api/events?since=x", Some(TOKEN), None).status(),
        400
    );

    let mut stream = tcp(&server);
    write!(stream, "GET /api/stream?since=bad HTTP/1.1\r\nHost: localhost\r\nLast-Event-ID: {seq}\r\nAuthorization: Bearer {TOKEN}\r\nConnection: close\r\n\r\n").unwrap();
    let mut reader = BufReader::new(stream);
    fn read_until(reader: &mut BufReader<TcpStream>, needle: &str) -> String {
        let mut bytes = String::new();
        while !bytes.contains(needle) {
            assert_ne!(reader.read_line(&mut bytes).unwrap(), 0);
        }
        bytes
    }
    assert!(read_until(&mut reader, &format!("id: {}\n", seq + 1)).contains("200 OK"));
    command(&server, "set_battery", json!({"level":21}));
    assert!(read_until(&mut reader, "\"level\":21").contains("data: "));
    server.close();
}

#[test]
fn negotiates_gatt_and_limits_each_connection_to_its_phone() {
    let server = start();
    let mut phone = socket(&server);
    let mut scanner = socket(&server);
    send(&mut phone, json!({"type":"scan_start","requestId":1}));
    assert_eq!(receive(&mut phone)["command"], "scan_start");
    let advertisement = receive(&mut phone);
    assert_eq!(advertisement["type"], "advertisement");
    assert_eq!(advertisement["deviceId"], "emulated-note-pro");
    let data = STANDARD
        .decode(advertisement["manufacturerData"].as_str().unwrap())
        .unwrap();
    assert_eq!(&data[..2], &[0x5d, 0]);

    let id = connect(&mut phone, 2)["connectionId"].clone();
    assert_eq!(connect(&mut scanner, 1)["code"], "device_unavailable");
    send(&mut scanner, json!({"type":"scan_start","requestId":2}));
    assert_eq!(receive(&mut scanner)["type"], "response");
    let mtu = |request, mtu| json!({"type":"request_mtu","requestId":request,"connectionId":id,"mtu":mtu});
    assert_eq!(
        request(&mut scanner, mtu(3, 100))["code"],
        "stale_connection"
    );
    assert_eq!(request(&mut phone, mtu(3, 518))["code"], "bad_message");

    let write = |request, data: String| {
        json!({
            "type":"write","requestId":request,"connectionId":id,"service":SERVICE.to_uppercase(),
            "characteristic":WRITE,"data":data
        })
    };
    assert_eq!(
        request(&mut phone, write(4, STANDARD.encode([0; 20])))["type"],
        "response"
    );
    assert_eq!(
        request(&mut phone, write(5, STANDARD.encode([0; 21])))["code"],
        "mtu_exceeded"
    );
    assert_eq!(request(&mut phone, mtu(6, 100))["mtu"], 100);
    assert_eq!(
        request(&mut phone, write(7, STANDARD.encode([0; 97])))["type"],
        "response"
    );
    assert_eq!(
        request(&mut phone, write(8, STANDARD.encode([0; 98])))["code"],
        "mtu_exceeded"
    );
    assert_eq!(
        request(&mut phone, write(9, "YR==".into()))["code"],
        "bad_message"
    );

    let subscribe = |request, characteristic, enable| {
        json!({
            "type":"subscribe","requestId":request,"connectionId":id,"service":SERVICE,
            "characteristic":characteristic,"enable":enable
        })
    };
    let signature = STANDARD.encode([0x10, 0xfe, 1, 0, 42]);
    send(&mut phone, write(10, signature.clone()));
    assert_eq!(receive(&mut phone)["requestId"], 10);
    assert_eq!(
        request(&mut phone, subscribe(11, WRITE, true))["code"],
        "unknown_characteristic"
    );
    assert_eq!(
        request(&mut phone, subscribe(12, NOTIFY, true))["type"],
        "response"
    );
    send(&mut phone, write(13, signature.clone()));
    let notification = receive(&mut phone);
    assert_eq!(notification["type"], "notification");
    assert_eq!(notification["data"], STANDARD.encode([0x11, 0xfe, 0]));
    assert_eq!(receive(&mut phone)["requestId"], 13);
    request(&mut phone, subscribe(14, NOTIFY, false));
    send(&mut phone, write(15, signature));
    assert_eq!(receive(&mut phone)["requestId"], 15);

    assert_eq!(
        request(
            &mut phone,
            json!({"type":"disconnect","requestId":16,"connectionId":id})
        )["type"],
        "response"
    );
    assert_eq!(receive(&mut scanner)["type"], "advertisement");
    assert_ne!(connect(&mut phone, 17)["connectionId"], id);
    assert_eq!(
        request(&mut phone, mtu(18, 100))["code"],
        "stale_connection"
    );
    drop(phone);
    assert_eq!(receive(&mut scanner)["type"], "advertisement");
    assert_eq!(connect(&mut scanner, 4)["type"], "response");
}

#[test]
fn reports_model_deadlines_and_closes_oversized_wire_messages() {
    let server = Server::start(json!({
        "port":0,"deadlines":{"handshakeMs":30},"now":1_800_000_000_000_u64
    }))
    .unwrap();
    let mut phone = socket(&server);
    phone.send(Message::Text("not json".into())).unwrap();
    assert_eq!(
        receive(&mut phone),
        json!({"type":"error","requestId":null,"code":"bad_message","message":"the message is not JSON"})
    );
    phone.send(Message::Binary(vec![1].into())).unwrap();
    assert_eq!(receive(&mut phone)["code"], "bad_message");
    assert_eq!(
        request(&mut phone, json!({"type":"scan_stop","requestId":8}))["type"],
        "response"
    );

    let id = connect(&mut phone, 1)["connectionId"].clone();
    server
        .execute("advance_time", json!({"milliseconds":31}))
        .unwrap();
    let lost = receive(&mut phone);
    assert_eq!(lost["type"], "disconnected");
    assert_eq!(lost["connectionId"], id);
    assert!(lost["reason"].as_str().unwrap().contains("account"));

    phone
        .send(Message::text("x".repeat(64 * 1024 + 1)))
        .unwrap();
    assert!(matches!(phone.read(), Err(_) | Ok(Message::Close(_))));
}

#[test]
fn refuses_explicit_port_conflicts_and_stops_with_open_connections() {
    let server = start();
    let port = server.start_line()["port"].as_u64().unwrap();
    assert!(Server::start(json!({"port":port})).is_err());
    assert!(Server::start(json!({"port":port,"lan":true})).is_err());
    let mut client = tcp(&server);
    client.write_all(b"GET /gatt HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n").unwrap();
    let mut buffer = [0; 100];
    let count = client.read(&mut buffer).unwrap();
    assert!(String::from_utf8_lossy(&buffer[..count]).contains("401"));
    let mut invalid_path = tcp(&server);
    invalid_path
        .write_all(b"GET // HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let count = invalid_path.read(&mut buffer).unwrap();
    assert!(String::from_utf8_lossy(&buffer[..count]).contains("401"));
    let mut phone = socket(&server);
    connect(&mut phone, 1);
    drop(server);
    assert!(
        matches!(phone.read(), Ok(Message::Close(Some(frame))) if frame.code == tungstenite::protocol::frame::coding::CloseCode::Away)
    );
    let restarted = Server::start(json!({"port":port, "token":TOKEN})).unwrap();
    assert_eq!(
        http(&restarted, "/api/status", Some(TOKEN), None).status(),
        200
    );
}

#[test]
fn guest_connections_exclude_model_controls_and_retire_old_queues() {
    let (server, incoming) = Server::guest().unwrap();
    assert_eq!(http(&server, "/api/status", None, None).status(), 401);
    let token = server.token();
    for path in ["/api/status", "/api/events", "/api/stream", "/api/command"] {
        let body = (path == "/api/command").then_some(r#"{"method":"press_record"}"#);
        assert_eq!(http(&server, path, Some(&token), body).status(), 404);
    }
    assert!(server.execute("press_record", json!({})).is_err());
    assert!(server.status().is_null());
    assert!(server.events(0).is_empty());

    let mut phone = socket(&server);
    let id = connect(&mut phone, 1)["connectionId"].clone();
    let old = incoming.recv_timeout(DEADLINE).unwrap();
    let write = |request, connection: &Value, data: &[u8]| {
        json!({"type":"write", "requestId":request, "connectionId":connection,
               "service":SERVICE, "characteristic":WRITE, "data":STANDARD.encode(data)})
    };
    assert_eq!(
        request(&mut phone, write(2, &id, &[0; 21]))["code"],
        "mtu_exceeded"
    );
    assert_eq!(
        request(&mut phone, write(3, &id, &[42]))["type"],
        "response"
    );
    assert_eq!(old.writes.recv_timeout(DEADLINE).unwrap(), [42]);
    drop(phone);
    assert!(matches!(
        old.writes.recv_timeout(DEADLINE),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    ));

    let mut phone = socket(&server);
    let new_id = connect(&mut phone, 4)["connectionId"].clone();
    let new = incoming.recv_timeout(DEADLINE).unwrap();
    assert_ne!(id, new_id);
    assert!(old.notifications.try_send(vec![1]).is_err());
    assert_eq!(
        request(&mut phone, write(5, &id, &[1]))["code"],
        "stale_connection"
    );
    assert_eq!(
        request(&mut phone, write(6, &new_id, &[2]))["type"],
        "response"
    );
    assert_eq!(new.writes.recv_timeout(DEADLINE).unwrap(), [2]);
    drop(new);
    let disconnected = receive(&mut phone);
    assert_eq!(disconnected["type"], "disconnected");
    assert_eq!(disconnected["connectionId"], new_id);
    drop(incoming);
    assert_eq!(connect(&mut phone, 7)["code"], "device_unavailable");
}

#[test]
fn guest_reconnect_replaces_an_unclaimed_connection() {
    let (server, incoming) = Server::guest().unwrap();
    let mut phone = socket(&server);
    let id = connect(&mut phone, 1)["connectionId"].clone();
    request(
        &mut phone,
        json!({"type":"disconnect", "requestId":2, "connectionId":id}),
    );
    let new_id = connect(&mut phone, 3)["connectionId"].clone();
    assert!(
        new_id.is_string(),
        "The first connection still occupies the queue"
    );
    let link = incoming.recv_timeout(DEADLINE).unwrap();
    request(
        &mut phone,
        json!({"type":"write","requestId":4,"connectionId":new_id,
        "service":SERVICE,"characteristic":WRITE,"data":STANDARD.encode([9])}),
    );
    assert_eq!(link.writes.recv_timeout(DEADLINE).unwrap(), [9]);
}
