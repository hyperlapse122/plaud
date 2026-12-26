# Mobile feature map

Run the same journey for React Native Android, React Native iOS, Lynx Android and Lynx iOS. A PASS requires a recorded action and resulting physical-device state. The helper accepts the feature key with `report <key>`.

| Feature     | User journey                                                                               | Pass criterion                                                         |
| ----------- | ------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------- |
| permissions | Deny Bluetooth, retry, allow it in settings                                                | App explains the denial and can search after permission is restored    |
| connection  | [Sign in, search, select the registered Note Pro, disconnect and reconnect](connection.md) | Connected state appears after each successful connection               |
| device      | [Open Device and read battery, storage and firmware](device.md)                            | Values arrive from the connected device and remain coherent on refresh |
| recording   | [Record, Pause, Resume, Stop](recording.md)                                                | Each displayed state changes in response and a new recording appears   |
| button      | Start and stop a new recording with the physical button                                    | App observes corresponding states and new recording                    |
| files       | [Open only a recording created for the run, Download and Play](files.md)                   | Download completes, copy is available and audio plays intelligibly     |
| recovery    | Interrupt a test download or connection, reconnect and retry                               | Transfer or session recovers and the new file remains playable         |
| lifecycle   | [Background, foreground, restart app, reconnect](lifecycle.md)                             | State returns without a crash and agrees with the device               |

## How to get to it (user POV)

Sign in on the welcome screen, select a previously registered device, then use the Recordings, Device and Settings tabs. Verify settings only when the original value is known and can be restored. Recording deletion, account unlinking and firmware updates are outside this run.

## Driving it with the device panel

Open the physical target with T3 device tools, launch the installed app and take a snapshot. Select labels from the current snapshot. The labels include **Record**, **Pause**, **Resume**, **Stop**, **Download**, **Play**, **Connect** and **Disconnect**. After each action capture the resulting visible state and any safe side effect. Ask the owner to push the Note Pro button for the button journey.

## Gotchas

The examples require a response key and account login for a real device. A simulated run proves only the simulator. Downloads can include private recordings, so use the protection described in the skill and choose only a run-created item. A UI screenshot can contain a serial or account details and must be sanitized. Neither installation nor a generic unsigned build proves device behavior.
