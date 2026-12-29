use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

#[cfg(test)]
mod probe;

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

/// Each entry is compiled into this crate after its board and source have been verified.
pub(crate) struct Profile {
    pub bytes: u64,
    pub sha256: &'static str,
    board: &'static str,
    load_address: u32,
}

struct RunDirectory(PathBuf);

impl RunDirectory {
    fn new() -> Result<Self, String> {
        for _ in 0..100 {
            let index = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("plaud-renode-{}-{index}", std::process::id()));
            let mut builder = DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!("Could not create the runtime directory. {error}"))
                }
            }
        }
        Err("Could not allocate a runtime directory.".into())
    }
}

impl Drop for RunDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Runtime {
    process: Child,
    input: ChildStdin,
    output: Receiver<String>,
    serial: u64,
    _directory: RunDirectory,
}

impl Runtime {
    fn start(input: &Path, expected: &Profile) -> Result<Self, String> {
        let directory = RunDirectory::new()?;
        fs::write(directory.0.join("board.repl"), expected.board)
            .map_err(|error| format!("Could not prepare the board. {error}"))?;
        let copy = directory.0.join("firmware.bin");
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK);
        }
        let file = options
            .open(input)
            .map_err(|error| format!("Could not open the local file. {error}"))?;
        super::check_file(&file.metadata().map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        let mut staged = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&copy)
            .map_err(|error| format!("Could not stage the local file. {error}"))?;
        std::io::copy(
            &mut file.take(expected.bytes.saturating_add(1)),
            &mut staged,
        )
        .map_err(|error| format!("Could not stage the local file. {error}"))?;
        drop(staged);
        let fingerprint = super::fingerprint(&copy).map_err(|error| error.to_string())?;
        if fingerprint.bytes != expected.bytes || fingerprint.sha256 != expected.sha256 {
            return Err("The local file changed while it was being prepared.".into());
        }
        let mut process = Command::new("renode")
            .args(["--console", "--disable-gui", "--plain"])
            .current_dir(&directory.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not start Renode. {error}"))?;
        let input = process.stdin.take().ok_or("Renode input is unavailable.")?;
        let stdout = process
            .stdout
            .take()
            .ok_or("Renode output is unavailable.")?;
        let stderr = process
            .stderr
            .take()
            .ok_or("Renode diagnostics are unavailable.")?;
        let (sender, output) = mpsc::channel();
        for reader in [Box::new(stdout) as Box<dyn Read + Send>, Box::new(stderr)] {
            let sender = sender.clone();
            thread::spawn(move || {
                for line in BufReader::new(reader).lines().map_while(Result::ok) {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut runtime = Self {
            process,
            input,
            output,
            serial: 0,
            _directory: directory,
        };
        runtime.command("mach create")?;
        runtime.command("machine LoadPlatformDescription @board.repl")?;
        runtime.command(&format!(
            "sysbus LoadBinary @firmware.bin 0x{:X}",
            expected.load_address
        ))?;
        Ok(runtime)
    }

    fn command(&mut self, command: &str) -> Result<Vec<String>, String> {
        self.serial += 1;
        let marker = format!("PLAUD_RENODE_COMMAND_{}", self.serial);
        writeln!(self.input, "{command}\necho \"{marker}\"")
            .and_then(|_| self.input.flush())
            .map_err(|error| format!("Could not send a command to Renode. {error}"))?;
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let mut lines = Vec::new();
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let line = self
                .output
                .recv_timeout(remaining)
                .map_err(|_| "Renode did not complete its command within 15 seconds.".to_owned())?;
            if line.trim() == marker {
                break;
            }
            if lines.len() >= 10000 {
                return Err("Renode produced too much output.".into());
            }
            lines.push(line);
        }
        if lines
            .iter()
            .any(|line| line.contains("There was an error") || line.contains("[ERROR]"))
        {
            return Err(format!(
                "Renode rejected its board or command. {}",
                lines.join(" ")
            ));
        }
        Ok(lines)
    }

    fn stop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn run_verified(path: &Path, profile: &Profile) -> Result<(), String> {
    let mut runtime = Runtime::start(path, profile)?;
    runtime.command("start")?;
    let status = loop {
        if let Some(status) = runtime
            .process
            .try_wait()
            .map_err(|error| format!("Renode stopped unexpectedly. {error}"))?
        {
            break status;
        }
        if let Ok(line) = runtime.output.recv_timeout(Duration::from_secs(1)) {
            println!("{line}");
        }
    };
    if !status.success() {
        return Err(format!("Renode stopped with {status}."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    const BOARD: &str = r#"nvic: IRQControllers.NVIC @ sysbus 0xE000E000
    -> cpu@0
cpu: CPU.CortexM @ sysbus
    cpuType: "cortex-m4"
    nvic: nvic
flash: Memory.MappedMemory @ sysbus 0x0
    size: 0x1000
ram: Memory.MappedMemory @ sysbus 0x20000000
    size: 0x1000
gpio0: GPIOPort.NRF52840_GPIO @ sysbus 0x50000500
"#;

    #[test]
    fn changed_file_is_rejected_before_starting_the_runtime() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("input.bin");
        fs::write(&file, b"changed").unwrap();
        let profile = Profile {
            bytes: 7,
            sha256: "not-the-file-digest",
            board: BOARD,
            load_address: 0,
        };
        match Runtime::start(&file, &profile) {
            Ok(_) => panic!("A changed file was accepted"),
            Err(error) => assert!(error.contains("changed while it was being prepared")),
        }
    }

    #[test]
    #[ignore = "requires a local Renode installation"]
    fn synthetic_cpu_changes_gpio_and_restarts_in_isolation() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("synthetic.bin");
        let mut bytes = vec![0; 0x10c];
        for (offset, word) in [
            (0, 0x20001000u32),
            (4, 0x101),
            (0x100, 0x4901202a),
            (0x104, 0xe7fe6008),
            (0x108, 0x50000514),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        fs::write(&file, &bytes).unwrap();
        let digest: &'static str =
            Box::leak(format!("{:x}", Sha256::digest(&bytes)).into_boxed_str());
        let profile = Profile {
            bytes: bytes.len() as u64,
            sha256: digest,
            board: BOARD,
            load_address: 0,
        };
        for _ in 0..2 {
            let mut runtime = Runtime::start(&file, &profile).unwrap();
            let before = runtime
                .command("sysbus ReadDoubleWord 0x50000514")
                .unwrap()
                .join("\n");
            assert!(before.contains("0x00000000"), "{before}");
            runtime.command("emulation RunFor \"0.001\"").unwrap();
            let after = runtime
                .command("sysbus ReadDoubleWord 0x50000514")
                .unwrap()
                .join("\n");
            assert!(after.contains("0x0000002A"), "{after}");
            let pc = runtime.command("cpu PC").unwrap().join("\n");
            assert!(pc.contains("0x106"), "{pc}");
            let directory = runtime._directory.0.clone();
            runtime.stop();
            drop(runtime);
            assert!(!directory.exists());
        }

        match Runtime::start(
            &file,
            &Profile {
                board: "bad: Bogus.Bad @ sysbus 0",
                ..profile
            },
        ) {
            Ok(_) => panic!("An invalid board was accepted"),
            Err(error) => assert!(error.contains("Renode rejected"), "{error}"),
        }
    }
}
