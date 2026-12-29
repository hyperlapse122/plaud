use std::net::{SocketAddr, TcpStream};

use plaud_host::Emulator;
use serde_json::Value;

fn value(text: String) -> Value {
    serde_json::from_str(&text).unwrap()
}

fn address(emulator: &Emulator) -> SocketAddr {
    let url = emulator.url();
    url.strip_prefix("ws://")
        .unwrap()
        .strip_suffix("/gatt")
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn host_controls_and_stops_a_listening_emulator() {
    let emulator = Emulator::new(r#"{"port":0,"recordingSeconds":[3,8]}"#.into()).unwrap();
    let addr = address(&emulator);
    assert!(addr.ip().is_loopback());
    assert!(TcpStream::connect(addr).is_ok());
    assert!(!emulator.token().is_empty());
    assert_eq!(
        value(emulator.status())["recordings"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let started = value(emulator.status())["lastEvent"].as_u64().unwrap();
    assert_eq!(
        emulator
            .command("press_record".into(), "{}".into())
            .unwrap(),
        "null"
    );
    assert_eq!(value(emulator.status())["recording"]["state"], "recording");
    let events = value(emulator.events(started));
    assert!(events.as_array().unwrap().iter().any(|event| {
        event["seq"].as_u64().unwrap() > started && event["method"] == "press_record"
    }));
    assert!(emulator
        .command("pause".into(), "invalid JSON".into())
        .is_err());
    assert!(emulator.command("unknown".into(), "{}".into()).is_err());

    emulator.shutdown();
    emulator.shutdown();
    assert!(TcpStream::connect(addr).is_err());
}

#[test]
fn dropping_a_host_releases_its_listener() {
    let emulator = Emulator::new(r#"{"port":0}"#.into()).unwrap();
    let addr = address(&emulator);
    assert!(TcpStream::connect(addr).is_ok());
    drop(emulator);
    assert!(TcpStream::connect(addr).is_err());
}
