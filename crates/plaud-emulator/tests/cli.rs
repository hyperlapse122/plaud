use std::process::{Command, Output};

#[cfg(unix)]
use {
    serde_json::{json, Value},
    std::{
        io::{BufRead, BufReader, Read},
        process::{Child, ChildStdout, Stdio},
        time::Duration,
    },
    tungstenite::{connect, Message},
};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_plaud"))
}

fn run(args: &[&str]) -> Output {
    cli().args(args).output().unwrap()
}

#[test]
fn reports_usage_errors_and_lists_commands() {
    let help = run(&["--help"]);
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    for expected in ["serve", "send", "status", "firmware", "advance_time"] {
        assert!(help.contains(expected));
    }
    for args in [
        &[][..],
        &["fly"],
        &["serve", "--port", "x"],
        &["serve", "--port", "65536"],
        &["serve", "--battery", "101"],
        &["serve", "--recordings", "1,x"],
        &["serve", "--token", "short"],
        &["serve", "--what"],
        &["send", "fly", "--url", "http://127.0.0.1:1", "--token", "t"],
        &[
            "send",
            "pause",
            "{",
            "--url",
            "http://127.0.0.1:1",
            "--token",
            "t",
        ],
        &["status", "--url", "localhost", "--token", "t"],
        &["status"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("Usage:"));
    }
}

#[test]
fn routes_firmware_errors_to_documentation_without_starting_the_model() {
    for (args, code) in [
        (&["firmware"][..], 2),
        (&["firmware", "--file"][..], 2),
        (&["firmware", "--unknown"][..], 2),
        (
            &["firmware", "--file", "absent-plaud-firmware-test.bin"][..],
            1,
        ),
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(code), "{args:?}");
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr)
            .unwrap()
            .contains("docs/firmware.md"));
    }
}

#[cfg(unix)]
struct Process(Child);

#[cfg(unix)]
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(unix)]
fn serve(args: &[&str]) -> (Process, Value, BufReader<ChildStdout>) {
    let mut process = Process(
        cli()
            .arg("serve")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let mut stdout = BufReader::new(process.0.stdout.take().unwrap());
    let mut line = String::new();
    assert_ne!(stdout.read_line(&mut line).unwrap(), 0);
    let startup = serde_json::from_str(&line).unwrap();
    (process, startup, stdout)
}

#[cfg(unix)]
fn signal(child: &mut Process, name: &str) {
    assert!(Command::new("kill")
        .args(["-s", name, &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    assert!(child.0.wait().unwrap().success());
}

#[cfg(unix)]
#[test]
fn serves_an_unbound_recorder_and_exits_on_sigterm_with_an_open_gatt_connection() {
    let (mut child, start, mut stdout) = serve(&[
        "--port=0",
        "--token=test-token",
        "--battery=40",
        "--recordings=3,4",
        "--unbound",
    ]);
    let port = start["port"].as_u64().unwrap();
    let url = start["url"].as_str().unwrap();
    let http = start["httpUrl"].as_str().unwrap();
    let token = start["token"].as_str().unwrap();
    assert_eq!(
        start,
        json!({
            "url": format!("ws://127.0.0.1:{port}/gatt"),
            "httpUrl": format!("http://127.0.0.1:{port}"),
            "token": "test-token",
            "port": port,
        })
    );
    let status = run(&["status", "--url", http, "--token", token]);
    assert!(status.status.success(), "{:?}", status);
    let status: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(status["bound"], false);
    assert_eq!(status["recordings"].as_array().unwrap().len(), 2);
    assert_eq!(status["battery"]["level"], 40);

    let (mut socket, _) = connect(format!("{url}?token={token}")).unwrap();
    if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
    }
    socket
        .send(Message::text(
            json!({
                "type":"connect","requestId":1,"deviceId":"emulated-note-pro"
            })
            .to_string(),
        ))
        .unwrap();
    let connected: Value = serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(connected["type"], "response");

    let sent = run(&[
        "send",
        "set_battery",
        r#"{"level":12}"#,
        "--url",
        url,
        "--token",
        token,
    ]);
    assert!(sent.status.success(), "{:?}", sent);
    let response: Value = serde_json::from_slice(&sent.stdout).unwrap();
    assert_eq!(response["status"]["battery"]["level"], 12);
    assert_eq!(response["status"]["connection"], "connected");
    let refused = run(&["status", "--url", http, "--token", "wrong-token"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8(refused.stderr).unwrap().contains("401"));

    signal(&mut child, "TERM");
    assert!(matches!(socket.read(), Ok(Message::Close(_))));
    assert_eq!(stdout.read_to_string(&mut String::new()).unwrap(), 0);
}

#[cfg(unix)]
#[test]
fn advertises_lan_urls_and_exits_on_sigint() {
    let (mut child, start, _) = serve(&["--port", "0", "--lan"]);
    assert!(start["token"].as_str().unwrap().len() >= 32);
    for url in start["lanUrls"].as_array().unwrap() {
        let url = url::Url::parse(url.as_str().unwrap()).unwrap();
        assert_eq!(url.scheme(), "ws");
        assert_eq!(url.path(), "/gatt");
        assert!(matches!(url.host(), Some(url::Host::Ipv4(ip)) if !ip.is_loopback()));
    }
    signal(&mut child, "INT");
}
