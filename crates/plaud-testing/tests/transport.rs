use plaud_host::Emulator;
use plaud_testing::{Bridge, TestLink};
use serde_json::{json, Value};

const SIGNATURE_PACKET: [u8; 5] = [0x10, 0xfe, 1, 0, 0];
const SIGNATURE_ACCEPTED: [u8; 3] = [0x11, 0xfe, 0];

fn json_value(text: String) -> Value {
    serde_json::from_str(&text).unwrap()
}

fn expect_packet(link: &TestLink) {
    assert!(link.write(SIGNATURE_PACKET.to_vec()));
    assert_eq!(link.receive(2_000), Some(SIGNATURE_ACCEPTED.to_vec()));
}

#[test]
fn local_packets_and_simulated_deadline() {
    let link = TestLink::local(
        r#"{"recordingSeconds":[3,8],"nowMs":1700000000000,"deadlines":{"handshakeMs":15000}}"#
            .into(),
    )
    .unwrap();
    assert_eq!(link.receive(0), None);
    expect_packet(&link);
    assert_eq!(
        json_value(link.command("advance_time".into(), r#"{"milliseconds":14999}"#.into())),
        Value::Null
    );
    assert_eq!(link.receive(1), None);
    assert_eq!(
        json_value(link.command("advance_time".into(), r#"{"milliseconds":1}"#.into())),
        Value::Null
    );
    assert_eq!(link.receive(0), Some(Vec::new()));
    assert!(!link.write(SIGNATURE_PACKET.to_vec()));
    link.disconnect();
    assert_eq!(link.receive(0), Some(Vec::new()));
}

#[test]
fn local_wall_clock_runs_and_can_advance() {
    let link = TestLink::local(r#"{"deadlines":{"handshakeMs":20}}"#.into()).unwrap();
    assert_eq!(link.receive(2_000), Some(Vec::new()));

    let link = TestLink::local("{}".into()).unwrap();
    assert_eq!(
        json_value(link.command("advance_time".into(), r#"{"milliseconds":15000}"#.into())),
        Value::Null
    );
    assert_eq!(link.receive(0), None);
    expect_packet(&link);
}

#[test]
fn remote_packets_and_authenticated_control_share_one_device() {
    let host = Emulator::new(r#"{"port":0,"now":1700000000000}"#.into()).unwrap();
    let unauthorized = Bridge::new(host.url(), "wrong-token".into()).unwrap();
    assert_eq!(
        json_value(unauthorized.command("set_battery".into(), r#"{"level":5}"#.into())),
        json!({"error": "the emulator HTTP request returned 401"})
    );
    assert!(TestLink::remote(host.url(), "wrong-token".into()).is_err());

    let bridge = Bridge::new(host.url(), host.token()).unwrap();
    assert_eq!(json_value(bridge.status())["battery"]["level"], 82);
    let link = TestLink::remote(host.url(), host.token()).unwrap();
    let status = json_value(bridge.status());
    let since = status["lastEvent"].as_u64().unwrap();
    assert_eq!(status["connection"], "connected");
    assert_eq!(link.receive(0), None);
    expect_packet(&link);

    assert_eq!(
        json_value(bridge.command("set_battery".into(), r#"{"level":57}"#.into())),
        Value::Null
    );
    assert_eq!(json_value(host.status())["battery"]["level"], 57);
    let entries = json_value(bridge.events(since));
    let entries = entries.as_array().unwrap();
    assert!(entries
        .iter()
        .all(|event| event["seq"].as_u64().unwrap() > since));
    assert!(entries
        .iter()
        .any(|event| event["kind"] == "control" && event["method"] == "set_battery"));

    assert_eq!(
        json_value(bridge.command("drop_link".into(), "{}".into())),
        Value::Null
    );
    assert_eq!(link.receive(2_000), Some(Vec::new()));
    assert!(!link.write(SIGNATURE_PACKET.to_vec()));
    assert_eq!(json_value(bridge.status())["connection"], "none");

    let replacement = TestLink::remote(host.url(), host.token()).unwrap();
    drop(replacement);
    assert_eq!(json_value(bridge.status())["connection"], "none");
    let link = TestLink::remote(host.url(), host.token()).unwrap();
    host.shutdown();
    assert_eq!(link.receive(2_000), Some(Vec::new()));
    link.disconnect();
}
