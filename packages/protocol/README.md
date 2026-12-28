# @hyperlapse122/plaud-protocol

Protocol, recording library and account client for the Plaud Note Pro, without native code. This package is unofficial and not affiliated with Plaud.

| Entry         | Content                                                          |
| ------------- | ---------------------------------------------------------------- |
| `.`           | Session with a device, commands, advertisement, audio decryption |
| `./library`   | A folder of recordings: sync, rename, trash, cleanup             |
| `./account`   | Sign-in and the values that a device wants                       |
| `./simulator` | A simulated Note Pro and a file store in memory                  |

A platform package gives you the Bluetooth connection. This example uses the simulated device:

```ts
import { DeviceCommands, NoteProSession } from "@hyperlapse122/plaud-protocol";
import {
  RecordingLibrary,
  rsaDecryptor,
  syncRecordings,
} from "@hyperlapse122/plaud-protocol/library";
import { SimulatedNotePro, memoryFiles } from "@hyperlapse122/plaud-protocol/simulator";

const device = new SimulatedNotePro();
const { credentials } = SimulatedNotePro;

const session = await NoteProSession.open(device.connect(), credentials);
console.log(await session.call(DeviceCommands.getBattery, []));

const library = await RecordingLibrary.open(memoryFiles(), rsaDecryptor(credentials.privateKeyPem));
await syncRecordings(session.source(), library);
console.log(library.recordings());

await session.close();
```

`SimulatedNotePro` also imitates the battery and the charger, refused recordings, a device without an owner and a transfer of the running recording. For a device in a process of its own, use [`@hyperlapse122/plaud-emulator`](https://github.com/hyperlapse122/plaud/tree/main/packages/emulator).

The [documentation](https://github.com/hyperlapse122/plaud#documentation) describes the protocol, the files and the account.
