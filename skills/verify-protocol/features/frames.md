# Frames and commands

## Sub-features

Command payloads, selected response fields, events, packet reassembly, advertisements and truncated response rejection.

## How to get to it (user POV)

Run `scripts/verification/protocol/run.mjs doctor` from the repository root.

## Driving it with the protocol runner

Run `scripts/verification/protocol/run.mjs run protocol`. PASS requires a zero exit and passing assertions in the saved log. The fixed documented state and recording-stop frames must decode as expected and truncated frames must be rejected.

## Gotchas

The simulator shares helpers with the implementation. Fixed frames cover only selected layouts. Unsupported versions and general malformed frames are not comprehensively tested.
