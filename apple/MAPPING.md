# Native iOS route mapping

This is a historical record of the move from the Expo app. The routes below map the previous Expo screens to their SwiftUI destinations. The example supports English and Korean in the native string resources.

| Expo route | SwiftUI view | Actions and states |
| --- | --- | --- |
| `/welcome` | [WelcomeView](Example/PlaudExample/OnboardingViews.swift) | Choose account sign-in or start the local simulation. |
| `/sign-in` | [SignInView](Example/PlaudExample/OnboardingViews.swift) | Enter email, password, and an authorized response key, toggle password visibility, submit, retry a failed sign-in, and finish at device selection. |
| `/choose-device` | [ChooseDeviceView](Example/PlaudExample/OnboardingViews.swift) | Find nearby Note Pro units, recover Bluetooth access, retry discovery, approve registration, choose a recorder, and sign out. |
| `/` | [RecordingsView](Example/PlaudExample/RecordingsView.swift) | Reconnect, refresh, start, pause, resume, stop, display recorder button events and time, start and stop continuous live listening, browse the library, download all, and stop a transfer. |
| `/recording/[id]` | [RecordingView](Example/PlaudExample/RecordingView.swift) | Review recording facts, download or resume, observe progress, play and pause, seek, skip 15 seconds, change playback speed, share the Ogg file, rename, move to trash, or confirm single-item device deletion. |
| `/device` | [DeviceView](Example/PlaudExample/DeviceView.swift) | Connect, disconnect, retry, refresh, read serial, battery, storage, and firmware version, rename the recorder, change battery mode and beacon, pair or reset Find My, and set USB disk mode. |
| `/settings` | [SettingsView](Example/PlaudExample/SettingsView.swift) | Toggle automatic download, open trash, confirm cleanup of verified copies, check the available firmware version, leave the simulation, forget a recorder, or sign out. |
| `/trash` | [TrashView](Example/PlaudExample/SettingsView.swift) | Restore individual recordings or confirm permanent removal of copies on the phone. |
| `/rename` | [RenameView](Example/PlaudExample/RecordingView.swift) | Edit the recorder name or a recording title. Save or cancel the draft. Clear a title to display the date. |

## Runtime boundaries

- [AppModel](Example/PlaudExample/AppModel.swift) serializes blocking SDK calls. A separate task reads progress and can cancel a download. The app requests time to finish or stop a transfer when it moves to the background.
- [Credentials](Example/PlaudExample/Credentials.swift) stores the opaque Rust account data in the Keychain. The Rust library scopes the on-disk recordings to the account.
- [BluetoothRadio](Sources/Plaud/BluetoothRadio.swift) owns the CoreBluetooth central and its delegate callbacks. [BluetoothGatt](Sources/Plaud/BluetoothGatt.swift) passes notifications and acknowledged writes to the Rust client.
- [OggPlayback](Example/PlaudExample/OggPlayback.swift) repackages Ogg Opus into a temporary CAF file on systems that cannot open Ogg directly. Live listening plays each complete Ogg batch in order. Core Audio decodes the Opus packets. Sharing uses the SDK's original Ogg playback file.
- The cleanup action calls the SDK's verified-only deletion. Confirmed single-item deletion without a verified copy passes the reviewed recording size back to the SDK. The SDK checks that the original still matches before it deletes it.
