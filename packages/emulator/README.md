# @hyperlapse122/plaud-emulator

An emulated Plaud Note Pro for development and tests. An app can scan, connect, record and download without a device and without Bluetooth. This package is unofficial and not affiliated with Plaud.

The emulator imitates the behavior that the [protocol description](https://github.com/hyperlapse122/plaud/blob/main/docs/protocol.md) has. It runs no firmware of the manufacturer. See [Limits](#limits).

## Install

Configure [GitHub Packages](https://github.com/hyperlapse122/plaud#install) for the scope, and add the package as a development dependency. It needs Node.js 22 or newer.

```sh
pnpm add -D @hyperlapse122/plaud-emulator
```

## Command line

```sh
pnpm exec plaud-emulator serve
```

The command prints one JSON line and runs until SIGINT or SIGTERM:

```text
{"url":"ws://127.0.0.1:47821/gatt","httpUrl":"http://127.0.0.1:47821","token":"<token>","port":47821}
```

| Option                | Meaning                                                                                             |
| --------------------- | --------------------------------------------------------------------------------------------------- |
| `--port <number>`     | Port, or 0 for a free one. Without it: 47821, or a free port when that is taken. A taken port fails |
| `--lan`               | Accept devices of the local network too. The line then has `lanUrls`                                |
| `--token <text>`      | Token of 8 characters at least. Without it, each run has a new one                                  |
| `--battery <percent>` | Battery level                                                                                       |
| `--unbound`           | A device without an account. The first account that connects becomes its owner                      |
| `--recordings <list>` | Seconds of each stored recording, for example `12,95,34`. An empty text gives a device without any  |

Control a running emulator from another terminal. The commands take the `url` or the `httpUrl` of the line.

```sh
pnpm exec plaud-emulator send press_record --url "$URL" --token "$TOKEN"
pnpm exec plaud-emulator send set_battery '{"level":5}' --url "$URL" --token "$TOKEN"
pnpm exec plaud-emulator status --url "$URL" --token "$TOKEN"
```

The exit code is 2 for wrong arguments and 1 for other failures.

## Use it in an app

`createEmulatorRadio` gives a `Radio` of the protocol package. Use it where the app has its Bluetooth radio. The entry `./client` has no Node code and needs only a global `WebSocket`, so it runs in React Native, in browsers and in Node.

```ts
import { createEmulatorRadio } from "@hyperlapse122/plaud-emulator/client";
import { NoteProSession } from "@hyperlapse122/plaud-protocol";
import { SimulatedNotePro } from "@hyperlapse122/plaud-protocol/simulator";

const radio = createEmulatorRadio({ url, token });
const stop = radio.scan(
  async (device) => {
    stop();
    const session = await NoteProSession.open(await device.connect(), SimulatedNotePro.credentials);
    console.log(await session.listRecordings());
    await session.close();
  },
  (problem) => console.log(problem),
);
```

`WebNotePro.open` of `@hyperlapse122/plaud-web` takes the same connection.

- The radio reports `bluetoothOff` when it cannot reach the emulator, and also for a wrong token. A running scan continues when the emulator is back.
- A phone needs `--lan` and an address of `lanUrls`. The Android emulator reaches your computer at `10.0.2.2`, without `--lan`. The iOS simulator uses `127.0.0.1`.
- The address uses `ws` without encryption. Android blocks it unless a debug build sets `usesCleartextTraffic`. iOS needs `NSAllowsLocalNetworking` for App Transport Security and asks the person for access to the local network, with the text of `NSLocalNetworkUsageDescription`. A page over HTTPS cannot open `ws` to another computer.
- Keep the token and `createEmulatorRadio` out of release builds.

### Credentials

The emulator accepts the synthetic values of `SimulatedNotePro.credentials` in `@hyperlapse122/plaud-protocol/simulator`. `startEmulator` returns them as `credentials`. The advertised serial number is `8810000000000001`. No value belongs to a real device or account. Any signature and any key pair work, but the account id must be that of the owner. Do not send values of a real account to the emulator.

## Use it in Node and in tests

```ts
import { withEmulator } from "@hyperlapse122/plaud-emulator/testing";

await withEmulator({ batteryLevel: 40, recordingSeconds: [5] }, async (running) => {
  const radio = running.radio();
  // Connect the code under test to `radio` with `running.credentials`.
  running.emulator.device.pressRecord();
  running.emulator.execute("set_battery", { level: 5 });
});
```

`withEmulator` uses a free port and closes the emulator in each case. `startEmulator(options)` of the main entry returns the same object, and you call its `close()`. The options are those of the command line and of `SimulatedNotePro`. With `now`, a test controls the clock and gets a long recording at once. `deadlines` shortens the times after which the device leaves a phone.

## HTTP API

Each request needs the token, as `Authorization: Bearer <token>` or as `?token=<token>`. A missing or wrong token gives 401. Errors have the form `{"error": "..."}`.

| Endpoint            | Answer                                                                                                                            |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `GET /api/status`   | Name, owner, connection, active recording, battery, USB disk, fault, session ids and the number of the last event                 |
| `GET /api/events`   | `{"events": [...]}` after the number `since`. The log keeps the newest 1000                                                       |
| `GET /api/stream`   | The same events as server-sent events, and then each new one. Takes `since` or the header `Last-Event-ID`                         |
| `POST /api/command` | Runs `{"method": "...", "params": {...}}` and gives `{"result": ..., "status": {...}}`. A wrong command gives 400. 64 KiB at most |

| Method          | Parameters             | Effect                                                                                                          |
| --------------- | ---------------------- | --------------------------------------------------------------------------------------------------------------- |
| `press_record`  |                        | Start a recording, or stop the active one                                                                       |
| `pause`         |                        | Pause the running recording                                                                                     |
| `resume`        |                        | Resume the paused recording                                                                                     |
| `set_battery`   | `level`                | Battery level from 0 to 100                                                                                     |
| `set_charging`  | `on`                   | Connect or remove the charger                                                                                   |
| `set_usb_disk`  | `on`                   | A computer uses the disk: no list and no new recording                                                          |
| `set_fault`     | `fault`                | Refuse to record: `storage_full`, `usb_disk`, `microphone`, `battery_empty`, `updating`, or `null` for no fault |
| `drop_link`     |                        | Lose the phone as if it went out of range                                                                       |
| `add_recording` | `seconds`, `startedAt` | Store a finished recording. `startedAt` is optional and in Unix seconds. The result has the `sessionId`         |
| `restart`       |                        | Restart the device. An active recording ends and is saved                                                       |
| `reset`         |                        | Drop the phone and go back to the state at the start                                                            |

Events have command ids, payload lengths, states and session ids. They have no keys, tokens, account ids or audio.

## WebSocket

`/gatt` carries the bytes of the Bluetooth characteristics and does not interpret them. One socket stands for one phone. Messages are JSON text of 64 KiB at most, and bytes are canonical base64. The entry `./wire` has the types and a parser for both directions.

The app sends these messages, each with a `requestId`, which is an integer from 0:

| Type          | Fields                                                | Response fields       |
| ------------- | ----------------------------------------------------- | --------------------- |
| `scan_start`  |                                                       |                       |
| `scan_stop`   |                                                       |                       |
| `connect`     | `deviceId`                                            | `connectionId`, `mtu` |
| `disconnect`  | `connectionId`                                        |                       |
| `subscribe`   | `connectionId`, `service`, `characteristic`, `enable` |                       |
| `write`       | `connectionId`, `service`, `characteristic`, `data`   |                       |
| `request_mtu` | `connectionId`, `mtu` from 23 to 517                  | `mtu`                 |

The emulator sends these messages:

| Type            | Fields                                              |
| --------------- | --------------------------------------------------- |
| `response`      | `requestId`, `command` and the response fields      |
| `error`         | `requestId` or null, `code`, `message`              |
| `advertisement` | `deviceId`, `manufacturerData` with the company id  |
| `notification`  | `connectionId`, `service`, `characteristic`, `data` |
| `disconnected`  | `connectionId`, `reason`                            |

| Error code               | Meaning                                                |
| ------------------------ | ------------------------------------------------------ |
| `bad_message`            | The message has a wrong form                           |
| `device_unavailable`     | No such device, or a phone is connected to it          |
| `stale_connection`       | The connection ended, or it belongs to another socket  |
| `unknown_characteristic` | The device has no such characteristic for this command |
| `mtu_exceeded`           | A write has more bytes than the MTU minus 3            |
| `internal`               | The emulator failed                                    |

- The device advertises each second while no phone is connected. It takes one phone at a time.
- A connection starts with an MTU of 23. A notification that is too long loses its end, as over the air.
- Notifications start after `subscribe`.
- A socket that closes, or that does not answer a ping within 15 seconds, is a lost link.

## Security

The emulator listens on this computer only. With `--lan`, everybody in the network can reach it, and the token is the only protection. The connection has no encryption, so use it in a network that you trust. The API sends no CORS headers.

## Limits

- The emulator is a model of the documented behavior. It runs no firmware, so a test with it does not prove that a real device behaves the same. Check your app with a device too.
- It knows the commands of the protocol description. Other commands get no answer. It has no transfer over Wi-Fi or USB and no firmware update.
- It replaces the Bluetooth layer. Permissions, pairing dialogs, radio range and the timing of a Bluetooth stack are not a part of it.
- It has no Plaud account and no Plaud server.
- The audio of each recording repeats one melody of 8 seconds.
- Some details are assumptions, because the description does not have them: the 10 seconds that the device waits for the answer to event 138, the end of a live transfer at a pause, a saved recording after a restart, and the silent loss of packets that the device cannot read.

## License

[Apache License 2.0](https://github.com/hyperlapse122/plaud/blob/main/LICENSE)
