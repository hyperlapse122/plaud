# Protocol feature map

Run a named suite with `scripts/verification/protocol/run.mjs run <suite>`.
The suite result applies only to assertions in its test file. Real device compatibility is NOT TESTED by every suite here.

| Suite    | Coverage                                                                                                                       | Boundaries and gaps                                                                                                                                         |
| -------- | ------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| protocol | Documented frame fields, command payloads, selected replies, events, packet assembly, advertisements, CRC and malformed fields | Other protocol versions and general out-of-order notifications are NOT TESTED. Packet tests include shared encoder and parser paths.                        |
| session  | Authentication, request/reply, notification, list duplication, recording transitions, interrupted download and reconnect       | Simulated connection only. Automatic retries and arbitrary reordered events are NOT TESTED. Timeout recovery is tested with a simulated unanswered command. |
| audio    | Synthetic recording header and conversion behavior                                                                             | A simulated playable container does not establish actual playback on a device.                                                                              |
| library  | Sync, integrity checks, interrupted download, recovery and local organization                                                  | Local files and synthetic source only.                                                                                                                      |
| account  | Mocked account responses and failures                                                                                          | Live account service is NOT TESTED.                                                                                                                         |
| base64   | Encoding round trip and malformed inputs                                                                                       | General data conversion only.                                                                                                                               |

See [frames](frames.md), [sessions](sessions.md), and [recordings](recordings.md) for journeys and proof criteria. The version 20 simulator does not prove compatibility with another version or firmware. Existing tests exercise only selected truncations and packet orderings, not exhaustive fuzzing or property-based generation.

The recovery suite covers simulated radio permissions, retries after handshake loss, reconnection, settings and an interrupted transfer in the shared example model. Run it with `scripts/verification/protocol/run.mjs run recovery`. Require both a successful build and a passing appModel suite. Native permission prompts and firmware behavior remain outside this test.
