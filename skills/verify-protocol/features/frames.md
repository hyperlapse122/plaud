# Wire frames

Run `cargo test --locked -p plaud-protocol`. When validating a parser change, find the assertions for the affected fields and packet lengths. Compare fixed fixtures with the [protocol reference](../../../docs/protocol.md).

Require the expected fields from independent state and stop reply bytes. Check manufacturer data for both Note Pro project codes and protocol 20. Check rejection of truncated frames, file payloads, and completion markers. Record any assertion absent from the suite as unverified. A round trip against the model can miss a wire error shared by the encoder and decoder.
