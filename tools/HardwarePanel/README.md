# Note Pro Hardware Panel

A native macOS utility for the Rust Note Pro model and local firmware startup diagnostics. It requires macOS 14 or later and a Swift 6 toolchain.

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

In **Firmware**, choose a local image and select **Run local firmware**. The panel runs `target/debug/plaud firmware --file PATH` from the repository root. It captures the command’s exit status and combined output, and shows bank checkpoints when the CLI reports them. The panel exposes no firmware device controls at the current stop address. A checkpoint does not establish display, indicator, input, radio or USB operation. Selecting this tab never changes the model connection.

Run the Swift tests from the repository root. The integration run starts its own loopback model and submits a synthetic unsupported file to the firmware CLI.

```sh
xcrun swift test --package-path tools/HardwarePanel
cargo build --locked -p plaud-emulator
PLAUD_PANEL_INTEGRATION=1 xcrun swift test --package-path tools/HardwarePanel
```

For a separate, opt-in [V67585 startup check](../../docs/renode.md#v67585-application-startup), install Renode 1.17.1 and [obtain the vendor file manually](../../docs/firmware.md#obtain-the-update-outside-this-project). This checks that the panel reports both unmapped fetches and the CLI failure. It does not test recorder readiness.

```sh
PLAUD_NOTE_PRO_FIRMWARE="$HOME/plaud-firmware/MFOTA_V1.8.1_20261012024324.bin" \
  xcrun swift test --package-path tools/HardwarePanel --filter reportsBothV67585
```
