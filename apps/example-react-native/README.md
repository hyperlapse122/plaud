# Example app for React Native

An Expo app for Android and iOS that uses a Note Pro with [`@hyperlapse122/plaud-react-native`](../../packages/react-native). It is unofficial and not affiliated with Plaud.

| Area             | Functions                                                                                                       |
| ---------------- | --------------------------------------------------------------------------------------------------------------- |
| Account          | Sign in with a Plaud account, sign out. The keys are in the encrypted storage of the phone, the password is not |
| Connection       | Find a Note Pro, register one that has no owner, connect again after a lost link                                |
| Recording        | Start, pause, resume and stop. The app follows a recording that the button of the device started                |
| Files            | Download that continues after an interruption, playback, rename, share, trash with restore                      |
| Device storage   | Delete one recording, or all recordings that have a verified copy on the phone                                  |
| Device settings  | Name, battery mode, Find My, beacon, USB disk, battery, storage and firmware version                            |
| Simulated device | Each screen works without a Note Pro and without an account                                                     |

The app uploads no recording and installs no firmware. The state and the texts are in [`apps/example-core`](../example-core), which the Lynx example also uses.

## Run it

The app contains native modules, so Expo Go cannot run it.

```bash
pnpm install
pnpm build:packages
pnpm --filter @plaud/example-react-native ios      # simulator
pnpm --filter @plaud/example-react-native android  # emulator or device
```

Choose **Try with a simulated device** on the first screen. For a real Note Pro, add a [response key](../../docs/account.md) to `.env.local` in the root of the repository before you build:

```ini
PLAUD_RESPONSE_KEY=…
```

The build contains this key, so do not share it. The Note Pro accepts one phone at a time. Close the Plaud app before you connect.

Expo generates `ios/` and `android/` from `app.config.ts`, and Git ignores both. Playback on an iPhone needs iOS 18.4 or later, because earlier versions do not play Ogg Opus. To run on an iPhone, open `ios/PlaudExample.xcworkspace` in Xcode and select your team.
