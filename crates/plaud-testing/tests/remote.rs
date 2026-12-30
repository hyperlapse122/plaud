use std::{
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

use plaud_testing::{Bridge, ScanObserver, TestLink};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::{accept, Message, WebSocket};

type Peer = WebSocket<TcpStream>;

fn serve(script: impl FnOnce(Peer) + Send + 'static) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/gatt", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let deadline = Some(Duration::from_secs(2));
        stream.set_read_timeout(deadline).unwrap();
        stream.set_write_timeout(deadline).unwrap();
        script(accept(stream).unwrap());
    });
    (url, worker)
}

fn receive(peer: &mut Peer) -> Value {
    serde_json::from_str(peer.read().unwrap().to_text().unwrap()).unwrap()
}

fn request(peer: &mut Peer, command: &str) -> Value {
    let request = receive(peer);
    assert_eq!(request["type"], command);
    request["requestId"].clone()
}

fn send(peer: &mut Peer, message: Value) {
    peer.send(Message::text(message.to_string())).unwrap();
}

fn connect(peer: &mut Peer) {
    let id = request(peer, "connect");
    send(
        peer,
        json!({"type":"response","requestId":id,"command":"connect","connectionId":"1","mtu":23}),
    );
}

#[test]
fn rejects_damaged_server_messages() {
    for (message, expected) in [
        (
            json!({"type":"response","requestId":1,"command":"read"}),
            "invalid GATT response",
        ),
        (
            json!({"type":"response","requestId":1,"command":"connect","mtu":23}),
            "did not provide a connection ID",
        ),
        (
            json!({"type":"error","requestId":1,"code":"other","message":""}),
            "invalid GATT response",
        ),
        (
            json!({"type":"error","requestId":1,"code":"internal"}),
            "invalid GATT response",
        ),
        (
            json!({"type":"notification","connectionId":"1","service":"00001910-0000-1000-8000-00805f9b34fb","characteristic":"00002bb0-0000-1000-8000-00805f9b34fb","data":"*"}),
            "invalid GATT notification",
        ),
    ] {
        let (url, worker) = serve(move |mut peer| {
            if message["type"] == "notification" {
                connect(&mut peer);
                request(&mut peer, "request_mtu");
            } else {
                assert_eq!(request(&mut peer, "connect"), 1);
            }
            send(&mut peer, message);
        });
        let error = TestLink::remote(url, "token".into())
            .err()
            .expect("accepted damaged message");
        worker.join().unwrap();
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[test]
fn disconnect_interrupts_an_unanswered_write_and_bounds_teardown() {
    let (started, pending) = std::sync::mpsc::channel();
    let (url, worker) = serve(move |mut peer| {
        connect(&mut peer);
        for command in ["request_mtu", "subscribe"] {
            let id = request(&mut peer, command);
            send(
                &mut peer,
                json!({"type":"response","requestId":id,"command":command,"mtu":517}),
            );
        }
        request(&mut peer, "write");
        started.send(()).unwrap();
        request(&mut peer, "disconnect");
        // Withhold both replies. The client must close the socket on its own.
        match peer.read() {
            Ok(Message::Close(_)) => {}
            Err(tokio_tungstenite::tungstenite::Error::Protocol(
                tokio_tungstenite::tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
            )) => {}
            result => panic!("expected the link to close, got {result:?}"),
        }
    });
    let link = TestLink::remote(url, "token".into()).unwrap();
    thread::scope(|scope| {
        let write = scope.spawn(|| link.write(vec![1]));
        pending.recv_timeout(Duration::from_secs(2)).unwrap();
        link.disconnect();
        assert!(!write.join().unwrap());
    });
    drop(link);
    worker.join().unwrap();
}

/// Opens a link to a device whose clock shows one second, then runs `script`.
fn clocked(script: impl FnOnce(&mut Peer) + Send + 'static) -> (TestLink, thread::JoinHandle<()>) {
    let (url, worker) = serve(move |mut peer| {
        let id = request(&mut peer, "connect");
        send(
            &mut peer,
            json!({
                "type":"response","requestId":id,"command":"connect",
                "connectionId":"1","mtu":23,"timeMs":1000
            }),
        );
        for command in ["request_mtu", "subscribe"] {
            let id = request(&mut peer, command);
            send(
                &mut peer,
                json!({"type":"response","requestId":id,"command":command,"mtu":517}),
            );
        }
        script(&mut peer);
        while peer.read().is_ok() {}
    });
    (TestLink::remote(url, "token".into()).unwrap(), worker)
}

fn tick(peer: &mut Peer, time: u64) {
    send(
        peer,
        json!({"type":"clock","connectionId":"1","timeMs":time}),
    );
}

#[test]
fn a_slow_clock_extends_the_wait_for_a_notification() {
    let (link, worker) = clocked(|peer| {
        // The reply takes 90 ms of the device and more than twice as long in real time.
        for time in [1030, 1060, 1090] {
            thread::sleep(Duration::from_millis(80));
            tick(peer, time);
        }
        send(
            peer,
            json!({
                "type":"notification","connectionId":"1","data":"Bwg=",
                "service":"00001910-0000-1000-8000-00805f9b34fb",
                "characteristic":"00002bb0-0000-1000-8000-00805f9b34fb"
            }),
        );
    });
    assert_eq!(link.elapsed_ms(), 1000);
    assert_eq!(link.receive(100), Some(vec![7, 8]));
    assert_eq!(link.elapsed_ms(), 1090);
    link.disconnect();
    worker.join().unwrap();
}

#[test]
fn a_clock_that_passes_the_limit_ends_the_wait() {
    let (ticks, advances) = std::sync::mpsc::channel();
    let (link, worker) = clocked(move |peer| {
        while let Ok(time) = advances.recv_timeout(Duration::from_secs(10)) {
            tick(peer, time);
        }
    });
    let start_wait = std::sync::Barrier::new(2);
    thread::scope(|scope| {
        let receiver = scope.spawn(|| {
            start_wait.wait();
            link.receive(600_000)
        });
        start_wait.wait();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !receiver.is_finished() && std::time::Instant::now() < deadline {
            let next_tick = link.elapsed_ms() + 600_000;
            ticks.send(next_tick).unwrap();
            while link.elapsed_ms() < next_tick && std::time::Instant::now() < deadline {
                thread::yield_now();
            }
        }
        drop(ticks);
        if !receiver.is_finished() {
            link.disconnect();
        }
        assert_eq!(receiver.join().unwrap(), None);
    });
    link.disconnect();
    worker.join().unwrap();
}

#[test]
fn a_peer_close_ends_the_wait_with_empty_bytes() {
    let (link, worker) = clocked(|peer| peer.close(None).unwrap());
    assert_eq!(link.receive(600_000), Some(Vec::new()));
    link.disconnect();
    worker.join().unwrap();
}

struct ScanEvents(std::sync::mpsc::Sender<()>);

impl ScanObserver for ScanEvents {
    fn unavailable(&self) {
        self.0.send(()).unwrap();
    }
}

#[test]
fn scan_finds_a_late_emulator_at_the_original_endpoint() {
    let first = plaud_host::Emulator::new(r#"{"port":0}"#.into()).unwrap();
    let url = first.url();
    let token = first.token();
    let port = reqwest::Url::parse(&url).unwrap().port().unwrap();
    first.shutdown();

    let bridge = Bridge::new(url, token.clone()).unwrap();
    let (events, problems) = std::sync::mpsc::channel();
    let scan = thread::spawn(move || bridge.scan(5000, Box::new(ScanEvents(events))));
    problems.recv_timeout(Duration::from_secs(2)).unwrap();
    let _host = plaud_host::Emulator::new(json!({"port":port,"token":token}).to_string()).unwrap();
    let data = scan.join().unwrap().unwrap();
    assert_eq!(&data[11..19], &[0x88, 0x10, 0, 0, 0, 0, 0, 1]);
    assert_eq!(problems.try_iter().count(), 0);
}

#[test]
fn scan_reports_an_unreachable_host_once_and_times_out() {
    let first = plaud_host::Emulator::new(r#"{"port":0}"#.into()).unwrap();
    let bridge = Bridge::new(first.url(), first.token()).unwrap();
    first.shutdown();
    let (events, problems) = std::sync::mpsc::channel();
    let error = bridge.scan(350, Box::new(ScanEvents(events))).unwrap_err();
    assert_eq!(error.to_string(), "emulator scan timed out");
    assert_eq!(problems.try_iter().count(), 1);
}
