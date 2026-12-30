use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

pub(crate) mod note_pro;
#[cfg(test)]
mod probe;

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

/// The only file that a board accepts. Board definitions and digests are compiled in.
pub(crate) struct Profile {
    pub bytes: u64,
    pub sha256: &'static str,
}

pub(crate) struct RunDirectory(pub(crate) PathBuf);

impl RunDirectory {
    pub(crate) fn new() -> Result<Self, String> {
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

pub(crate) struct Runtime {
    process: Child,
    input: ChildStdin,
    output: Receiver<String>,
    serial: u64,
    directory: RunDirectory,
}

impl Runtime {
    /// Checks and stages the file, then starts Renode without a machine.
    fn launch(input: &Path, expected: &Profile) -> Result<Self, String> {
        let directory = RunDirectory::new()?;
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
            // Renode leaves files behind when it stops, so they go away with the directory.
            .env("TMPDIR", &directory.0)
            .env("TEMP", &directory.0)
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
        Ok(Self {
            process,
            input,
            output,
            serial: 0,
            directory,
        })
    }

    /// Writes a file that the monitor can load by its name.
    fn stage(&self, name: &str, contents: &[u8]) -> Result<(), String> {
        fs::write(self.directory.0.join(name), contents)
            .map_err(|error| format!("Could not prepare {name}. {error}"))
    }

    fn create_machine(&mut self, board: &str) -> Result<(), String> {
        self.stage("board.repl", board.as_bytes())?;
        self.command("mach create")?;
        self.command("machine LoadPlatformDescription @board.repl")?;
        Ok(())
    }

    pub(crate) fn command(&mut self, command: &str) -> Result<Vec<String>, String> {
        self.command_within(command, Duration::from_secs(15))
    }

    fn command_within(&mut self, command: &str, limit: Duration) -> Result<Vec<String>, String> {
        self.serial += 1;
        let marker = format!("PLAUD_RENODE_COMMAND_{}", self.serial);
        writeln!(self.input, "{command}\necho \"{marker}\"")
            .and_then(|_| self.input.flush())
            .map_err(|error| format!("Could not send a command to Renode. {error}"))?;
        let deadline = std::time::Instant::now() + limit;
        let mut lines = Vec::new();
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let line = self
                .output
                .recv_timeout(remaining)
                .map_err(|error| match error {
                    RecvTimeoutError::Timeout => format!(
                        "Renode did not complete its command within {} seconds.",
                        limit.as_secs()
                    ),
                    RecvTimeoutError::Disconnected => {
                        format!("Renode stopped. {}", lines.join(" "))
                    }
                })?;
            if line.trim() == marker {
                break;
            }
            if lines.len() >= 10000 {
                return Err("Renode produced too much output.".into());
            }
            lines.push(line);
        }
        const FAILURES: [&str; 3] = ["There was an error", "[ERROR]", "No such command or device"];
        if lines
            .iter()
            .any(|line| FAILURES.iter().any(|failure| line.contains(failure)))
        {
            return Err(format!(
                "Renode rejected its board or command. {}",
                lines.join(" ")
            ));
        }
        Ok(lines)
    }

    pub(crate) fn stop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    pub(super) fn start(input: &Path, expected: &Profile, board: &str) -> Result<Runtime, String> {
        let mut runtime = Runtime::launch(input, expected)?;
        runtime.create_machine(board)?;
        runtime.command("sysbus LoadBinary @firmware.bin 0x0")?;
        Ok(runtime)
    }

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
        };
        match start(&file, &profile, BOARD) {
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
        };
        for _ in 0..2 {
            let mut runtime = start(&file, &profile, BOARD).unwrap();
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
            let directory = runtime.directory.0.clone();
            runtime.stop();
            drop(runtime);
            assert!(!directory.exists());
        }

        match start(&file, &profile, "bad: Bogus.Bad @ sysbus 0") {
            Ok(_) => panic!("An invalid board was accepted"),
            Err(error) => assert!(error.contains("Renode rejected"), "{error}"),
        }
    }
}
