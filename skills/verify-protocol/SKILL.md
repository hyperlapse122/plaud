---
name: verify-protocol
description: Run the Rust Plaud protocol, recording library, device model, and emulator tests.
---

# Rust protocol verification

Run from the repository root with the Rust toolchain available.

```sh
cargo test --locked --workspace
python3 tools/coverage.py
```

Use the [feature map](features/README.md) to select a smaller suite. Run the suite closest to the change first, then rerun the workspace. Record the commit, command, exit status, and exact test names. The coverage checker validates the migration ledgers and destination paths. Run the tests separately to establish behavior.

A passing assertion applies to the behavior it exercises. The device model and client share protocol helpers, so pair model tests with independent fixed fixtures when checking wire layout. A model pass leaves physical compatibility open. Use [verify-ble](../verify-ble/SKILL.md) for physical Bluetooth.

Keep local evidence under the ignored `.verification/` directory. Use synthetic credentials and test recordings in software suites. Record failure, missing prerequisites, and cases that were skipped or untested separately.
