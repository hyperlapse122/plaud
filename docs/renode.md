# Renode runtime

The firmware crate has a local Renode process runner. Its compiled profile list is empty because the Note Pro board, boot path and an authorized release have not been verified. Consequently, every Plaud file is rejected by `plaud firmware --file` before Renode starts. There is no automatic substitution with the model. See [firmware preparation](firmware.md) for the evidence and the unresolved requirements.

A future profile must describe a verified board and load address and identify its exact authorized file by byte length and SHA-256. The runner stages that file into a private temporary directory and checks the staged bytes again before starting Renode. It uses its own fixed monitor commands and board description. It does not accept monitor scripts from callers. The directory is removed when the process exits normally or is dropped. Abrupt process termination can leave temporary files, so use a private system temporary directory.

## Synthetic runtime check

The opt-in test below requires a locally installed `renode` command. It creates a disposable Cortex-M test program and board entirely in a temporary directory. The program writes a GPIO direction register, and the test checks the register and program counter after advancing virtual time. It then stops the process and repeats the check in a fresh process to test isolation and cleanup.

```sh
cargo test --locked -p plaud-firmware synthetic_cpu_changes_gpio_and_restarts_in_isolation -- --ignored
```

This exercises Renode process control and a synthetic peripheral. It does not establish that a Plaud file loads or boots, that Renode models the Note Pro board, or that the SDK can communicate with manufacturer code. A firmware-backed BLE bridge and boot evidence remain outstanding.
