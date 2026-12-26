# @hyperlapse122/plaud-react-native

Bluetooth and file access for [`@hyperlapse122/plaud-protocol`](https://github.com/hyperlapse122/plaud/tree/main/packages/protocol) in React Native. This package is unofficial and not affiliated with Plaud.

| Entry          | Content                                                                        |
| -------------- | ------------------------------------------------------------------------------ |
| `.`            | `createReactNativeRadio` finds devices. `RnBleCentral` connects to a known one |
| `./expo-files` | `expoFiles` keeps a recording library in a folder of `expo-file-system`        |

## Install

Set up [GitHub Packages](https://github.com/hyperlapse122/plaud#install) first.

```bash
npm install @hyperlapse122/plaud-protocol @hyperlapse122/plaud-react-native react-native-ble-plx
npx expo install expo-file-system # only for ./expo-files
```

`react-native-ble-plx` contains native code, so Expo Go cannot run it. Its [documentation](https://github.com/dotintent/react-native-ble-plx#configuration--installation) lists the permissions. In an Expo project, add its config plugin:

```json
[
  "react-native-ble-plx",
  { "neverForLocation": true, "bluetoothAlwaysPermission": "Connects to your Note Pro." }
]
```

## Use

```ts
import { DeviceCommands, NoteProSession } from "@hyperlapse122/plaud-protocol";
import { createReactNativeRadio } from "@hyperlapse122/plaud-react-native";

const stop = createReactNativeRadio().scan(
  async (device) => {
    stop();
    // The account document explains where the credentials come from.
    const session = await NoteProSession.open(await device.connect(), credentials);
    console.log(await session.call(DeviceCommands.getBattery, []));
    await session.close();
  },
  (problem) => console.warn(problem),
);
```

`scan` asks for the Bluetooth permission. It reports `bluetoothOff`, `bluetoothDenied` or `bluetoothMissing` when it cannot search, and starts by itself when Bluetooth comes on.

The [example app](https://github.com/hyperlapse122/plaud/tree/main/apps/example-react-native) uses every part. [Account](https://github.com/hyperlapse122/plaud/blob/main/docs/account.md) describes the credentials.
