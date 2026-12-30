# Protocol feature map

| Check | Command |
| --- | --- |
| [Wire frames and advertisement](frames.md) | `cargo test --locked -p plaud-protocol` |
| [Sessions and device model](sessions.md) | `cargo test --locked -p plaud-protocol -p plaud-model -p plaud-sdk` |
| [Recording library and playback copy](recordings.md) | `cargo test --locked -p plaud-library` |
| [Emulator and test transports](emulator.md) | `cargo test --locked -p plaud-emulator -p plaud-testing -p plaud-host` |
| Account redirects, status, and stored credentials | `cargo test --locked -p plaud-account` |
| Local firmware file inspection | `cargo test --locked -p plaud-firmware` |

Look up each legacy assertion in the [migration ledger](../../../docs/migration/coverage.md). For native build and behavior checks, see the [verification guide](../../../docs/verification.md).
