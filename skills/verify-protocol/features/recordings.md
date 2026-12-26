# Recording and library

## Sub-features

Recording transitions, list assembly, interrupted transfers, synthetic audio container checks, local sync and integrity recovery.

## How to get to it (user POV)

Run `scripts/verification/protocol/run.mjs doctor` from the repository root.

## Driving it with the protocol runner

Run the `session`, `audio` and `library` suites. Each must exit zero and retain its log. The session suite compares downloaded synthetic bytes with the simulator's source. The library suite checks recovery from corruption and interruption.

## Gotchas

The synthetic source is not an independent device oracle. Container checks are not a test of actual playback hardware. No real recording is required.
