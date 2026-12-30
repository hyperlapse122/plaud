# Note Pro Hardware Panel

A native macOS utility for the Rust Note Pro model and for the stock firmware on an emulated board. It requires macOS 14 or later and a Swift 6 toolchain.

From the repository root, start the model in one terminal.

```sh
cargo run --locked -p plaud-emulator -- serve
```

Open the panel in another terminal.

```sh
xcrun swift run --package-path tools/HardwarePanel
```

In **Model**, enter the loopback `httpUrl` and token from the server’s startup line, then choose **Connect**. The printed loopback WebSocket `url` also works. The panel accepts `127.0.0.0/8`, `[::1]` and `localhost` (mapped to `127.0.0.1`). It refuses redirects and sends the token only as a bearer header to the chosen loopback origin. The secure field clears when submitted. The panel holds the token in memory while connected and does not log or persist it. If both `PLAUD_PANEL_URL` and `PLAUD_PANEL_TOKEN` are set when the panel starts, it tries that connection automatically.

The Model tab polls `GET /api/status` for recording and hardware state and `GET /api/events?since=…` for button presses and other model events. Use **Start recording**, **Pause**, **Resume**, **Highlight**, **Stop recording**, and **Wake display** to exercise the model. Apply a battery percentage or toggle the charger and USB disk to change model inputs. The screen and labelled indicator show the model’s state, including the display sleep timeout. **Highlight** is available while the recorder is running.

## Run the firmware on the emulated board

[Get the vendor file](../../docs/firmware.md#obtain-the-update-outside-this-project), install Renode 1.17.1 on the PATH of the terminal that opens the panel, and build the CLI with `cargo build --locked -p plaud-emulator`.

1. In **Firmware**, select **Choose firmware file…**.
2. Select **Start**. The panel runs `target/debug/plaud firmware --file PATH --port 0` from the repository root. A boot takes about 15 seconds, or longer on a busy computer.
3. Use the controls. Everything in this tab comes from the [HTTP interface of the board](../../docs/firmware.md#run-a-local-file), which the panel reads about every 400 ms.

| Control | What it does |
| --- | --- |
| **Hold Record** | Holds the button for 1.2 seconds. The firmware starts or stops a recording. |
| **Tap button** | Presses the button for a moment. The firmware lights the display, or marks a moment of the running recording. |
| **Disconnect phone** | Ends the connection of the phone. It is available while a phone is connected. |
| **Battery level** | Changes the battery gauge after **Apply**. The firmware reads the gauge every 30 seconds. |
| **Charger connected** | Connects or removes external power. |

From the keyboard, press Command-R to start the board, Command-Period to stop it, Shift-Command-R for **Hold Record** and Command-T for **Tap button**. To reach the other controls with Tab, turn on **Keyboard navigation** in the Keyboard settings of macOS.

The picture is the 120 by 240 pixel display at twice its size, or four times on a Retina screen. The interface does not report whether the recorder records, so the panel shows that only through the picture and the log.

**Stop**, another firmware file, closing the panel and Control-C in its terminal end the board with SIGTERM. The command finishes a running boot before it stops, so the panel can take that long to quit. If you force the panel to quit, the board keeps running. Stop the remaining `plaud firmware` process with `kill`.

If the board does not start or stops on its own, the tab shows the message of the command. The panel keeps the token of the board in memory. It does not show, log or store it.

## Test the panel

Run the Swift tests from the repository root. The integration run starts its own loopback model and submits a synthetic unsupported file to the firmware CLI.

```sh
xcrun swift test --package-path tools/HardwarePanel
cargo build --locked -p plaud-emulator
PLAUD_PANEL_INTEGRATION=1 xcrun swift test --package-path tools/HardwarePanel
```

A separate, opt-in test starts the board with the [vendor file](../../docs/firmware.md#obtain-the-update-outside-this-project) and uses its controls. It needs Renode 1.17.1 on PATH.

```sh
PLAUD_NOTE_PRO_FIRMWARE="$HOME/plaud-firmware/MFOTA_V1.8.1_20261012024324.bin" \
  xcrun swift test --package-path tools/HardwarePanel --filter operatesTheVendorApplication
```
