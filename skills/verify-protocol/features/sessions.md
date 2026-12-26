# Session lifecycle

## Sub-features

Authentication, matching replies, timeout recovery, notifications, duplicate list packets and reconnect.

## How to get to it (user POV)

Run `scripts/verification/protocol/run.mjs doctor` from the repository root.

## Driving it with the protocol runner

Run `scripts/verification/protocol/run.mjs run session`. PASS requires all selected suite assertions to pass and the runner to exit zero. The saved session log records the assertions.

## Gotchas

This uses a simulated device and synthetic credentials. Automatic retries and general reordered events have no dedicated assertions. The unknown command used in the timeout test is sent only to the simulator.
