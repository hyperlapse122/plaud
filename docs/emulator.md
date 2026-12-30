# Plaud Note Pro emulator

The emulator is a development tool that you run from a clone of this repository. You do not need it to [install the SDK](../README.md#install-the-sdk).

Use the Rust model to exercise recording, device controls, and the GATT protocol without a physical recorder. The advertised serial is `8810000000000001`. Use synthetic account values with the model.

The [local firmware command](firmware.md) is separate. It boots a local V67585 file in Renode and offers the same transport. A rejected file never starts a model. The [synthetic CPU tests](renode.md#reproduce-the-execution-checks) use a separate GATT listener with no model or HTTP controls.

## Run the model

Build and run from the repository root.

```sh
cargo run -p plaud-emulator -- serve
```

The `plaud` binary prints one JSON line and runs until SIGINT or SIGTERM.

```json
{"url":"ws://127.0.0.1:47821/gatt","httpUrl":"http://127.0.0.1:47821","token":"<token>","port":47821}
```

| Option | Behavior |
| --- | --- |
| `--port <number>` | Use port 47821 by default. If the default is in use, pick an available port. Pass `0` to always pick an available port. An explicitly requested busy port returns an error. |
| `--lan` | Listen on the local IPv4 network and include `lanUrls` in the startup line. |
| `--token <text>` | Use a token of at least eight characters. The default is a random token per run. |
| `--battery <percent>` | Set the initial battery level from 0 to 100. |
| `--unbound` | Start with an unbound device. The first accepted account becomes its owner. |
| `--recordings <list>` | Set the duration in seconds of each stored recording, for example `12,95,34`. Pass an empty value for a device with no recordings. |

Copy `url` or `httpUrl` and the token from the startup line. Use them to control the model from another terminal.

```sh
plaud send press_record --url "$URL" --token "$TOKEN"
plaud send press_highlight --url "$URL" --token "$TOKEN"
plaud send wake_display --url "$URL" --token "$TOKEN"
plaud send set_battery '{"level":12}' --url "$URL" --token "$TOKEN"
plaud status --url "$URL" --token "$TOKEN"
```

The CLI exits with code 2 for invalid arguments and code 1 for runtime failures.

### Interact with the recorder

On macOS, launch the [hardware panel](../tools/HardwarePanel/README.md) from the repository root with `xcrun swift run --package-path tools/HardwarePanel`. In **Model**, enter the printed loopback URL and token. Use the same endpoint for a mobile SDK session. Press Record, add a highlight, then pause and resume. Watch the elapsed time, display indicator, vibration count and events. Changing the charging or USB state wakes the display. Read the [hardware model](hardware-model.md) for documented behavior and timing assumptions. The indicator represents a display cue. There is no confirmed separate LED on the Note Pro.

The **Firmware** tab boots a local file with `plaud firmware`. It shows the picture that the application draws and sends the button, battery and charger inputs to its board. The two tabs never share a recorder.

## Drive the model from a test

Start the server on a free port. Pass its WebSocket URL and token to a GATT client. Use `status()`, `events(since)`, and `execute(method, params)` to drive and inspect the same model synchronously. Dropping the server closes the listener and its connections. Pass `now` as Unix milliseconds to start with a fixed clock, then use `advance_time` to move it. Set `deadlines.handshakeMs` or `deadlines.answerMs` to exercise link timeouts.

```rust
use plaud_emulator::Server;
use serde_json::json;

let server = Server::start(json!({"port": 0, "recordingSeconds": [5]}))?;
server.execute("set_battery", json!({"level": 12}))?;
assert_eq!(server.status()["battery"]["level"], 12);
```

## HTTP and server-sent events

Send `Authorization: Bearer <token>` or add `?token=<token>`. If a request supplies multiple tokens, all must match. Missing or invalid tokens return 401. Errors have the form `{"error":"..."}`.

| Endpoint | Response |
| --- | --- |
| `GET /api/status` | Device name, binding and connection state, active recording, battery, USB disk, fault, [hardware state](hardware-model.md#status-contract), stored session IDs, and latest event number. |
| `GET /api/events?since=<seq>` | `{"events":[...]}` with events after the supplied sequence number. The log retains the newest 1,000 events. |
| `GET /api/stream?since=<seq>` | Replay followed by live server-sent events. The `Last-Event-ID` header takes precedence over `since`. |
| `POST /api/command` | Accepts `{"method":"…","params":{…}}` up to 64 KiB. Returns `{"result":…,"status":{…}}`. Invalid commands and parameters return 400. |

| Method | Parameters | Effect |
| --- | --- | --- |
| `press_record` | | Start a recording or finish the active recording. |
| `press_highlight` | | Add a marker and one haptic pulse during active capture. Reject while idle or paused. |
| `wake_display` | | Wake the display without changing the recording. |
| `pause` | | Pause the active recording. |
| `resume` | | Resume the paused recording. |
| `set_battery` | `level` | Set the battery level from 0 to 100. |
| `set_charging` | `on` | Connect or remove the charger. |
| `set_usb_disk` | `on` | Give a computer control of the disk, which disables listing and starting recordings. |
| `set_fault` | `fault` | Refuse new recordings with `storage_full`, `usb_disk`, `microphone`, `battery_empty`, or `updating`. Pass `null` to clear the fault. |
| `drop_link` | | Drop the active GATT connection. |
| `add_recording` | `seconds`, optional `startedAt` | Store a finished recording. `startedAt` is in Unix seconds. The result contains the `sessionId`. |
| `restart` | | Save the active recording and restart the device. |
| `reset` | | Drop the connection and restore the initial device state. |
| `advance_time` | `milliseconds` | Advance the model clock. |

## WebSocket transport

Connect to `/gatt` with the same token. Each WebSocket stands for one phone. The model accepts one active GATT connection. Messages are JSON text of up to 64 KiB. Byte fields use canonical base64.

Each request carries a nonnegative integer `requestId`. A reply carries the same ID. The response to a request that cannot be read has a null ID.

| Request type | Additional fields |
| --- | --- |
| `scan_start`, `scan_stop` | |
| `connect` | `deviceId` from an advertisement. The response includes `connectionId` and `mtu`. |
| `disconnect` | `connectionId` |
| `request_mtu` | `connectionId` and `mtu` from 23 to 517. The response includes the chosen MTU. |
| `subscribe` | `connectionId`, `service`, `characteristic`, and boolean `enable`. |
| `write` | `connectionId`, `service`, `characteristic`, and `data`. |

| Server message type | Fields |
| --- | --- |
| `response` | `requestId`, `command`, and any command-specific fields. |
| `error` | `requestId`, `code`, and `message`. |
| `advertisement` | `deviceId` and `manufacturerData` starting with the company ID. |
| `notification` | `connectionId`, `service`, `characteristic`, and `data`. |
| `disconnected` | `connectionId` and `reason`. |
| `clock` | `connectionId` and `timeMs`, the time of the board. |

`plaud firmware` also adds `timeMs` to the response to `connect` and to `/api/status`. The board runs slower than real time on a busy host, so measure your limits with this clock. The model lives in real time and sends no `clock` messages.

The model advertises every second while it is available. A connection starts with an MTU of 23. Writes can carry at most MTU minus three bytes. Oversized notifications are truncated to that same limit. Notifications require a subscription. A closed socket or a ping unanswered for 15 seconds drops the link. See the [protocol reference](protocol.md) for the service and characteristic UUIDs.

Error codes are `bad_message`, `device_unavailable`, `stale_connection`, `unknown_characteristic`, `mtu_exceeded`, and `internal`.

## Local network and firmware

The server defaults to loopback. Use `--lan` only on a network you trust. HTTP and WebSocket traffic are unencrypted. The API sends no CORS headers. Use `10.0.2.2` to reach the host loopback from an Android emulator, or `127.0.0.1` from an iOS simulator.

The model exercises the documented BLE protocol with synthetic state and audio. Use a physical recorder to verify device behavior, Bluetooth permissions, pairing, or radio timing.

To run a local file of the manufacturer, use [`plaud firmware --file PATH`](firmware.md#run-a-local-file). It serves the same endpoints and adds `GET /api/screen`. Its event log stays empty.
