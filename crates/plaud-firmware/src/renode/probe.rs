//! A test-owned UART peripheral loop. No device protocol or model runs here.

use super::*;
use plaud_emulator::{GuestConnection, Server};
use plaud_testing::TestLink;

const BOARD: &str = include_str!("probe.repl");
const PROBE: Profile = Profile {
    bytes: 304,
    sha256: "01a86826d2378abef25c691d64d61fb111a2868cb7dc98abf5ba6fefa4ba72ff",
};
const TIMEOUT: Duration = Duration::from_secs(10);

fn assemble(dir: &Path) -> PathBuf {
    let libdir = Command::new("rustc")
        .args(["--print", "target-libdir"])
        .output()
        .unwrap();
    assert!(libdir.status.success());
    let linker = Path::new(std::str::from_utf8(&libdir.stdout).unwrap().trim())
        .parent()
        .unwrap()
        .join("bin/rust-lld");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/renode/probe.s");
    let mut assembler = if cfg!(target_os = "macos") {
        let mut command = Command::new("xcrun");
        command.arg("clang");
        command
    } else {
        Command::new("clang")
    };
    assert!(assembler
        .current_dir(dir)
        .args(["-target", "thumbv7em-none-eabi", "-mcpu=cortex-m4", "-c"])
        .arg(source)
        .args(["-o", "probe.o"])
        .status()
        .unwrap()
        .success());
    assert!(Command::new(linker)
        .current_dir(dir)
        .args([
            "-flavor",
            "gnu",
            "--oformat=binary",
            "--image-base=0",
            "-Ttext=0",
            "-e",
            "boot",
            "probe.o",
            "-o",
            "probe.bin"
        ])
        .status()
        .unwrap()
        .success());
    let file = dir.join("probe.bin");
    let reason = crate::Recorder::boot(&file, Default::default())
        .err()
        .unwrap();
    assert!(
        reason.contains("Unverified") && reason.contains(PROBE.sha256),
        "{reason}"
    );
    file
}

struct Probe {
    runtime: Runtime,
    tx: fs::File,
}

impl Probe {
    fn boot(file: &Path) -> Self {
        let mut runtime = super::tests::start(file, &PROBE, BOARD).unwrap();
        // Renode resolves relative output paths under the installation directory.
        let path = runtime.directory.0.canonicalize().unwrap().join("tx.raw");
        let name = path.to_str().unwrap();
        assert!(name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)));
        runtime
            .command(&format!("uart CreateFileBackend @{name} true"))
            .unwrap();
        let tx = fs::File::open(path).unwrap();
        let mut probe = Self { runtime, tx };
        probe.advance();
        let pc = probe.register("cpu PC");
        assert!(
            (0x110..=0x116).contains(&pc),
            "PC outside the UART poll loop: {pc:#x}"
        );
        assert_eq!(probe.counter(), 0);
        eprintln!(
            "Synthetic Cortex-M4: {} bytes, SHA-256 {}, PC {pc:#x}, GPIO 0",
            PROBE.bytes, PROBE.sha256
        );
        probe
    }

    fn register(&mut self, command: &str) -> u32 {
        let lines = self.runtime.command(command).unwrap();
        let values: Vec<_> = lines
            .iter()
            .filter_map(|line| u32::from_str_radix(line.trim().strip_prefix("0x")?, 16).ok())
            .collect();
        assert_eq!(values.len(), 1, "{lines:?}");
        values[0]
    }

    fn counter(&mut self) -> u32 {
        self.register("sysbus ReadDoubleWord 0x50000514")
    }

    fn halt(&mut self, halted: bool) {
        self.runtime
            .command(&format!("cpu IsHalted {halted}"))
            .unwrap();
        let state = self.runtime.command("cpu IsHalted").unwrap();
        assert!(
            state
                .iter()
                .any(|s| s.trim() == if halted { "True" } else { "False" }),
            "{state:?}"
        );
    }

    fn input(&mut self, link: &GuestConnection, expected: u8) {
        let bytes = link.writes.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(bytes, [expected]);
        self.runtime
            .command(&format!("uart WriteChar 0x{:02x}", bytes[0]))
            .unwrap();
    }

    fn advance(&mut self) {
        self.runtime.command("emulation RunFor \"0.001\"").unwrap();
    }

    fn forward(&mut self, link: &GuestConnection) -> Option<[u8; 2]> {
        self.advance();
        let mut bytes = Vec::new();
        Read::by_ref(&mut self.tx)
            .take(3)
            .read_to_end(&mut bytes)
            .unwrap();
        if bytes.is_empty() {
            return None;
        }
        let response = bytes
            .as_slice()
            .try_into()
            .expect("incomplete or extra UART output");
        link.notifications.try_send(bytes).unwrap();
        Some(response)
    }
}

fn challenge() -> [u8; 2] {
    let mut bytes = [0; 2];
    getrandom::fill(&mut bytes).unwrap();
    if bytes[0] == bytes[1] {
        bytes[1] ^= 1;
    }
    bytes
}

#[test]
#[ignore = "requires Renode, Clang and rust-lld"]
fn guest_uart_stops_with_cpu_and_survives_reconnection() {
    let dir = tempfile::tempdir().unwrap();
    let file = assemble(dir.path());
    for _ in 0..2 {
        let mut board = Probe::boot(&file);
        let (server, incoming) = Server::guest().unwrap();
        assert!(TestLink::remote(server.url(), "wrong-token".into()).is_err());
        for (index, byte) in challenge().into_iter().enumerate() {
            let phone = TestLink::remote(server.url(), server.token()).unwrap();
            let link = incoming.recv_timeout(TIMEOUT).unwrap();
            board.halt(true);
            assert!(phone.write(vec![byte]));
            board.input(&link, byte);
            assert_eq!(board.forward(&link), None);
            assert_eq!(board.counter(), index as u32);
            assert_eq!(phone.receive(150), None);
            board.halt(false);
            let uart = board.forward(&link).unwrap();
            let reply = phone.receive(3000).unwrap();
            assert_eq!(uart, [index as u8 + 1, byte ^ 0xa5]);
            assert_eq!(reply, uart);
            assert_eq!(board.counter(), index as u32 + 1);
            eprintln!(
                "TX {byte:02x}, halted: no output, resumed: RX {reply:02x?}, GPIO {}",
                board.counter()
            );
            phone.disconnect();
            assert!(matches!(
                link.writes.recv_timeout(TIMEOUT),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ));
            assert!(link.notifications.try_send(vec![0]).is_err());
        }
        let path = board.runtime.directory.0.clone();
        drop(board);
        assert!(!path.exists());
    }
}

struct NativeClient(Child);

impl Drop for NativeClient {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "requires PLAUD_RENODE_CLIENT, Renode, Clang and rust-lld"]
fn native_test_link_exchanges_uart_bytes() {
    let executable = std::env::var_os("PLAUD_RENODE_CLIENT")
        .expect("Build the Kotlin or Swift probe first. See docs/renode.md.");
    let dir = tempfile::tempdir().unwrap();
    let mut board = Probe::boot(&assemble(dir.path()));
    let (server, incoming) = Server::guest().unwrap();
    let mut client = NativeClient(
        Command::new(executable)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let challenge = challenge();
    writeln!(
        client.0.stdin.take().unwrap(),
        "{}\n{}\n{}",
        server.url(),
        server.token(),
        u16::from_be_bytes(challenge)
    )
    .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    let link = loop {
        match incoming.recv_timeout(Duration::from_millis(100)) {
            Ok(link) => break link,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("Guest server stopped"),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(status) = client.0.try_wait().unwrap() {
                    panic!("Native client exited before connecting with {status}");
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "No guest connection within 120 seconds"
                );
            }
        }
    };
    for (index, byte) in challenge.into_iter().enumerate() {
        let count = index as u32 + 1;
        board.halt(true);
        board.input(&link, byte);
        assert_eq!(board.forward(&link), None);
        assert_eq!(board.counter(), count - 1);
        board.halt(false);
        let reply = board.forward(&link).unwrap();
        assert_eq!(reply, [count as u8, byte ^ 0xa5]);
        assert_eq!(board.counter(), count);
        eprintln!(
            "Native TX {byte:02x}, halted UART silent, resumed RX {reply:02x?}, GPIO {count}"
        );
    }
    assert!(matches!(
        link.writes.recv_timeout(TIMEOUT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(status) = client.0.try_wait().unwrap() {
            assert!(status.success(), "Native client exited with {status}");
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Native client did not exit"
        );
        thread::park_timeout(Duration::from_millis(50));
    }
}
