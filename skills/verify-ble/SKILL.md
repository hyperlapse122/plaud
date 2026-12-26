---
name: verify-ble
description: Verify Note Pro v20 on a Mac using direct CoreBluetooth, without a phone. Use for real GATT, SDK session, recorder and transfer changes.
---

# Launch

From the root on macOS with Xcode, pinned Node and pnpm, run:

```sh
pnpm install --frozen-lockfile
pnpm --dir packages/protocol build
scripts/verification/native/build.sh
scripts/verification/ble.mjs doctor
```

# Doctor

Require PASS doctor. Allow Bluetooth for the invoking host in Privacy & Security and turn it on. Close other clients before scanning. The CLI reserves ~/.plaud-verification-lock while active. Never drive the phone at the same time.

For authenticated commands use an existing owner session. Set PLAUD_RESPONSE_KEY in ignored .env.local and set PLAUD_CONFIG_DIR there to the absolute path of a private directory outside Git. It needs device-ids.json with sn and uid, session.json with base_url and session.access_token and session.uid, and e2ee-keys.json with publicKeyPem and privateKeyPem. Keep files owner-only. Refresh an expired session through normal account login. Never paste values into logs. Install ffmpeg for audio.

# Drive

Run `scripts/verification/ble.mjs smoke` for the read-only feature journey with normal clock sync. Choose commands in [the map](features/README.md). Run `scripts/verification/ble.mjs full` for a new short recording, download, decode and repeated connections. Run button separately with an operator. Only a unique bound v20 advertisement matching the local serial is eligible. No raw commands or existing recording selectors are accepted.

# Evidence

Read the timestamped .verification/ble-*.json and terminal summary. Exit 0 means the requested journey passed, 2 a missing prerequisite, 1 a failure. Keep partial checks. No PASS for later steps after a failure. Compare the firmware and first missing check against docs/verification.md. A successful scan without a matching target cannot prove connection. Check the device is awake and other clients disconnected, then retry scan. For a lost link check the recorder before retrying. A rejected handshake alone cannot distinguish a radio loss from the wrong account.

# Cleanup

The CLI closes the session, observes unsubscribe and disconnect, stops its child and releases its lock. Verify those checks after an authenticated run and confirm the JSON remains. If interrupted, check for a live helper and an active test recording. Stop only your test recording using its button. Remove an empty stale lock with rmdir only after confirming no driver is alive. Leave device files untouched.

# Helpers

The build script compiles a local Swift central. The CLI adapts its JSON lines to BleConnection and runs the shared journey. Extend journey.mjs and the map together. Run node --test scripts/verification/journey.test.mjs after building the protocol to test the journey with synthetic audio.
