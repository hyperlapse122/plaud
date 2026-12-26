# @hyperlapse122/plaud-lynx

Bluetooth access for [`@hyperlapse122/plaud-protocol`](https://github.com/hyperlapse122/plaud/tree/main/packages/protocol) in [Lynx](https://lynxjs.org/). This package is unofficial and not affiliated with Plaud.

It contains a native module for Android (Java) and iOS (Objective-C), and the TypeScript code that uses it. `createLynxRadio` finds devices. `LynxBleCentral` connects to a known one.

See the [physical verification results](../../docs/verification-results.md) for the Android and iOS runs with a Note Pro and the remaining gaps.

## Install

Set up [GitHub Packages](https://github.com/hyperlapse122/plaud#install) first.

```bash
npm install @hyperlapse122/plaud-protocol @hyperlapse122/plaud-lynx
```

The module needs Lynx 4.3. Add it to your host app and register it there.

### Android

The module needs Android 6 (API level 23) and declares its Bluetooth permissions itself.

```groovy
// settings.gradle
include ':plaud-lynx'
project(':plaud-lynx').projectDir = file('../node_modules/@hyperlapse122/plaud-lynx/android')

// app/build.gradle
dependencies {
  implementation project(':plaud-lynx')
}
```

```java
LynxEnv.inst().registerModule(PlaudBleModule.NAME, PlaudBleModule.class);
```

### iOS

The module needs iOS 13. Add `NSBluetoothAlwaysUsageDescription` to `Info.plist`.

```ruby
pod 'PlaudBle', :path => '../node_modules/@hyperlapse122/plaud-lynx'
```

```objc
[config registerModule:PlaudBle.class];
```

## Use

```ts
import { DeviceCommands, NoteProSession } from "@hyperlapse122/plaud-protocol";
import { createLynxRadio } from "@hyperlapse122/plaud-lynx";

const stop = createLynxRadio(NativeModules.PlaudBle).scan(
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

Native modules exist only on the background thread of a Lynx page, so call the package from there.

The [example app](https://github.com/hyperlapse122/plaud/tree/main/apps/example-lynx) contains a host for each platform and keeps a recording library in files. [Account](https://github.com/hyperlapse122/plaud/blob/main/docs/account.md) describes the credentials.
