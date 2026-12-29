# Sessions

Run `cargo test --locked -p plaud-protocol -p plaud-model -p plaud-sdk`.

For connection and recovery changes, exercise a fresh session, a bounded timeout followed by a working request, and an unexpected link loss followed by a fresh GATT connection. For recording changes, check start, pause, resume, stop, and unsolicited button events. For transfer changes, check range continuity, cancellation, and a second transfer after the first ends.

Record which assertions the run exercised. Leave reordered packets, concurrent requests, and late responses open where the run lacks a specific assertion.
