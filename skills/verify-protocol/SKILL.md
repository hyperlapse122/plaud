---
name: verify-protocol
description: Verify Plaud Note Pro protocol, simulated sessions, recordings and library behavior without hardware or network access.
---

# Verify the protocol

Run at the repository root. This skill runs independently of the BLE and mobile verification skills.

## Launch

Install the repository's pinned Node and pnpm versions from `package.json`, then run `pnpm install --frozen-lockfile`. The tests use synthetic credentials and the in-process simulator. No device, account or network access is needed after dependency installation.

## Doctor

Run `scripts/verification/protocol/run.mjs doctor`. It checks Node, pnpm and the installed Vite+ executable. A nonzero exit means the environment is not ready. Install dependencies and rerun. Do not interpret a doctor success as a feature pass.

## Drive

Run `scripts/verification/protocol/run.mjs run all` for all suites. To select one suite, replace `all` with `protocol`, `session`, `audio`, `library`, `account`, `base64`, `recovery`, or `emulator`. The feature index in [features/README.md](features/README.md) maps suites to assertions and gaps. The command returns nonzero when a selected suite fails. Fix the cause and repeat the same suite, then run `all` before reporting regression results.

The emulator suite builds the protocol, web and emulator packages. It runs sessions over a WebSocket of this computer and starts the command line as a process of its own. The recovery suite builds the protocol and tests the shared app model against a simulated radio. Restore the mobile verification patch first. The simulator and SDK share packet and command helpers. A simulated pass proves the behavior covered by assertions but cannot establish real-device compatibility. Fixed frames in `protocol.test.ts` are specified independently from the simulator and check selected documented layouts. They are not captured device traffic. Check actual Note Pro behavior separately.

## Evidence

Each run writes `.verification/protocol/<UTC timestamp>/result.json`, `summary.md`, and a log for each selected suite. Keep these ignored local files after cleanup. A suite is PASS only when its own process exits zero. A failed process is FAIL. A feature without a corresponding assertion is NOT TESTED even if the containing suite passes. A suite pass does not imply every feature named in the map passed. A device-dependent case is BLOCKED when its device or prerequisites are missing, and N/A only when it does not apply. Do not store device identifiers, credentials, recordings or raw Bluetooth logs in this directory.

## Diagnosis and recovery

Read the failing suite log and assertion. Check the relevant test and protocol documentation. Reproduce with the individual suite, fix the defect, then rerun that suite and `all`. If `doctor` fails, install the pinned toolchain and dependencies. If pnpm cannot start or a test is interrupted, that suite is not a pass. A prior run remains available for comparison.

## Cleanup

All test processes finish before the script returns. The simulator is in-process, and tests close their sessions or exit with the process. The emulator suite listens on free ports of this computer and ends its processes. No external service is started. Keep the evidence directory intact. Remove only scratch files created by a test when investigating an interrupted run.

## Maintenance

Update the feature map and tests when commands, supported firmware or expected behavior change. Use `$pstack:maintain-verification-skill` to revisit the map. The existing CI `pnpm test` runs these protocol tests on Ubuntu without hardware. The runner can also be invoked directly in CI after dependency installation.
