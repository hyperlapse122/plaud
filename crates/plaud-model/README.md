# Plaud Note Pro test model

`plaud-model` implements the documented Note Pro behavior for app and protocol
tests. It runs in memory, without Plaud firmware, a radio, or an account
service. A client generates a temporary 2048-bit RSA key pair and uses a
synthetic signature and account. The default account ID is
`simulated-account`. An unbound model binds to the first accepted account ID.

## Bridge API

| Method | Contract |
| --- | --- |
| `Model::new(options)` | Creates a device from a JSON object. Use `{}` or `null` for defaults. |
| `status()` | Returns `name`, `bound`, `connection`, `recording`, `battery`, `usbDisk`, `fault`, `recordings`, and `lastEvent`. |
| `events(since)` | Returns events after the sequence number. The model retains the newest 1,000. |
| `execute(method, params)` | Runs a control from the table below. The result is `null` unless specified. |
| `advertisement()` | Returns the manufacturer data or an empty vector while connected. |
| `connect()`, `connected()`, `disconnect()` | Open, inspect, or close the one allowed GATT link. |
| `drop_link()` | Closes a lost link and records the disconnect without a control event. |
| `write(data)` | Accepts one GATT write. Unreadable packets are acknowledged and logged as `write_ignored`. |
| `drain()` | Processes expired deadlines and returns pending notifications, including up to 16 file data packets. Poll again to continue a transfer. |
| `notification_cut(length, sent)` | Logs a notification that the bridge shortened to fit its ATT MTU. |

The bridge owns characteristic routing, subscriptions, and ATT MTU limits.
When `connected()` becomes false, the `disconnected` event carries the reason.
Events contain sequence numbers, timestamps, command IDs, payload lengths,
and state changes. They omit credentials and recording bytes.

## Options

| Field | Default |
| --- | --- |
| `accountId`, `bound` | `"simulated-account"`, `true` |
| `serial`, `projectCode`, `firmwareVersion` | `"8810000000000001"`, `881`, `67585` |
| `deviceName`, `batteryLevel`, `charging` | `"Plaud Note Pro"`, `82`, `false` |
| `recordingSeconds` | `[12, 95, 34]`, oldest first. Use `[]` for an empty device. |
| `knownPublicKeyPem` | Omit it to request a public key on every connection. Set it to test the device path that already knows the client's key. |
| `deadlines` | None for in-process links. The server supplies `{"handshakeMs":15000,"answerMs":10000}`. In a supplied object, omit a field or set it to `null` to disable that deadline. |
| `now` | Unix milliseconds at construction, with time advancing from a monotonic clock. Supply a number to freeze the clock at that time. |
| `repeatListPackets` | `false`. Set it to `true` to send each list packet twice. |

Use `advance_time` to move a frozen clock or add time to the running clock.
It advances recording duration and session deadlines. `reset` keeps the
current time and the event sequence.

## Controls

| Method | Parameters | Effect |
| --- | --- | --- |
| `press_record` | `{}` | Starts or stops the active recording. |
| `pause`, `resume` | `{}` | Change the recorder state. |
| `set_battery` | `level` | Sets the percent from 0 to 100. |
| `set_charging`, `set_usb_disk` | `on` | Changes charging or USB disk state. |
| `set_fault` | `fault` | Takes `storage_full`, `usb_disk`, `microphone`, `battery_empty`, `updating`, or `null`. |
| `add_recording` | `seconds`, optional `startedAt` in Unix seconds | Adds a finished recording and returns `{"sessionId":…}`. |
| `drop_link`, `restart`, `reset` | `{}` | Lose the link, restart the device, or restore initial device state. |
| `advance_time` | `milliseconds` | Advances the clock by a nonnegative integer. |

The model generates Opus silence in 20 millisecond packets. It stores up to
24 hours of generated audio per recording. A running recording survives a
lost link. A paused recording ends when the link drops. Within the same
recording key, the live bytes already sent form a prefix of the finished
file. After reconnecting with a different RSA key, start a transfer from
offset zero to read the newly encrypted file.

## Tests

Run `cargo test -p plaud-model` from the workspace. The tests use the public
control and GATT APIs to exercise recording controls, account binding and
deadlines, live and finished transfers, and reconnects with a fresh key.
