# Example app for Lynx

A [Lynx](https://lynxjs.org/) app for Android and iOS that uses a Note Pro with [`@hyperlapse122/plaud-lynx`](../../packages/lynx). It is unofficial and not affiliated with Plaud.

It has the functions of the [React Native example](../example-react-native#readme), including the simulated device. The state and the texts of both apps are in [`apps/example-core`](../example-core).

| Folder     | Content                                                              |
| ---------- | -------------------------------------------------------------------- |
| `src`      | The page                                                             |
| `src/host` | The interface between the page and the host apps                     |
| `android`  | Host app in Java: files, encrypted values, playback, dialogs, shares |
| `ios`      | The same host app in Objective-C                                     |

See the [physical verification results](../../docs/verification-results.md) for the Android and iOS runs with a Note Pro and the remaining gaps.

## Run it

```bash
pnpm install
pnpm build:packages
pnpm --filter @plaud/example-lynx android  # emulator or device
pnpm --filter @plaud/example-lynx ios      # opens Xcode
```

Android needs JDK 17 or newer, NDK 28.2.13676358, the Android SDK in `ANDROID_HOME`, and `adb` in the `PATH`. iOS needs Xcode, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and [CocoaPods](https://cocoapods.org/). The host needs iOS 18.4 or later, because earlier versions do not play the Ogg Opus files of the recordings. Xcode asks for your team when you run the app on an iPhone.

Choose **Try with a simulated device** on the first screen. For a real Note Pro, add a [response key](../../docs/account.md) to `.env.local` in the root of the repository before you build:

```ini
PLAUD_RESPONSE_KEY=…
```

The build contains this key, so do not share it. The Note Pro accepts one phone at a time. Close the Plaud app before you connect.

## Notes for your own Lynx app

- The JavaScript engine of Lynx has no `Intl`, `TextEncoder` or `crypto`, and no built-in methods newer than ES2020, such as `at` and `replaceAll`. It also has no `normalize`. The compiler reports only the newer methods, because `tsconfig.json` limits `lib` to ES2020.
- `fetch` works only with the HTTP service of Lynx in the host app. It reports a request that did not reach the server as status 499.
- `android/app/build.gradle` explains the versions that differ from the defaults of Lynx.
