# Plaud Note Pro firmware

Plaud documents how to update a connected recorder through its mobile app. As of December 30, 2026, we found no Plaud-authorized source for a standalone Note Pro image for `V67585` or another release. The local CLI checks and fingerprints a file. Boot and native app interaction remain blocked. [Plaud Note Pro firmware update guide](https://support.plaud.ai/hc/en-us/articles/50962920243737-How-do-I-update-the-firmware-for-my-Plaud-Note-Pro).

## Find the installed version and official update

1. Install the Plaud Mobile App for your phone and sign in to your Plaud account. [Official app downloads](https://eu.plaud.ai/pages/app-download).
2. Turn on Bluetooth and connect your Note Pro. If you need to bind it, choose **Add device**, select your model, and match the serial number on the recorder before you connect. [Plaud binding guide](https://support.plaud.ai/hc/en-us/articles/63439108932121-How-to-bind-your-Plaud-device).
3. Open **Device Settings** for the connected Note Pro and read **Firmware version**. Record the displayed version and the model on the device label. Keep the serial number private.
4. If you want to update the physical recorder, transfer any remaining recordings to the app and stop any active recording. Connect the recorder to a power adapter and use a stable internet connection. Tap **Firmware Update** if the app offers it, then keep the app open and the recorder powered until it restarts. The app installs the update on the recorder. **Up to Date** means the app offers no update for that device. [Plaud Note Pro firmware update guide](https://support.plaud.ai/hc/en-us/articles/50962920243737-How-do-I-update-the-firmware-for-my-Plaud-Note-Pro).

Plaud's [version display code](https://github.com/Plaud-AI/plaud-sdk-public/blob/bdd0f1fe74547b8bb5ea1ff88e8ea3faab06a405/android/app/src/main/java/com/plaud/template/managers/DeviceManager.kt#L527-L537) treats codes at or above 65536 as three packed version components. For example, `67585 = 1 × 65536 + 8 × 256 + 1` displays as `V1.8.1`. The SDK keeps the original raw value for protocol and account requests. A display label cannot establish the bytes of a release.

| Version or label | Evidence | Standalone image |
| --- | --- | --- |
| `V67585` / `V1.8.1` | One physical Note Pro reported build `67585` over BLE in the project's December 27, 2026 tests. The advertised build is a 24-bit field. [Hardware results](https://github.com/hyperlapse122/plaud/blob/9d4f2b61d84ff9d38af77fcf827096d342616b98/docs/verification-results.md#evidence-and-limits), [BLE protocol](protocol.md). | No authorized standalone package or vendor digest verified. |
| `V67328` / `V1.7.0` | The prior account client's unit test supplied `V67328` as a request value to a test server. [Account client test](https://github.com/hyperlapse122/plaud/blob/9d4f2b61d84ff9d38af77fcf827096d342616b98/packages/protocol/test/account.test.ts#L118-L126). | A separate [owner report](https://github.com/Shawn-TKD/plaud-direct-pc-research/blob/main/firmware-research/NOTE-PRO-VS-NOTEPIN-S.md) identifies a package by size and hash. Its author supplies no binary. We did not obtain or run it. |
| `V1.3`, `V1.5`, `v1.6` | Plaud names `V1.3` for Adaptive mode, shows `V1.5` in the updater guide, and names `v1.6` for Auto-transfer. [Battery modes](https://support.plaud.ai/hc/en-us/articles/51379256572185-How-do-I-switch-the-battery-mode-of-my-Plaud-Note-Pro), [updater screenshot](https://support.plaud.ai/hc/article_attachments/58668329511193), [file transfer](https://support.plaud.ai/hc/en-us/articles/50947269502105-Transfer-files). | No official image, digest, or mapping to a BLE build verified. |
| `V1.0` | The PN0300 radio test report labels its test sample with hardware and software version `V1.0`. [FCC exhibit HB20250626029E-01, page 6](https://device.report/m/e2504b0f5f55a71662100fb1893b710cc7581abb4e418601d2c3fbf185baf042.pdf#page=6). | No link to a customer release verified. |

## Distribution and authorization

The [Plaud Embedded overview](https://docs.plaud.ai/plaud-embedded/overview) describes a partner integration and currently says enrollment is closed. Its [iOS OTA reference](https://docs.plaud.ai/plaud-embedded/ios-sdk) documents update metadata and pushing a local package to a recorder. The [Android sample](https://github.com/Plaud-AI/plaud-sdk-public/blob/bdd0f1fe74547b8bb5ea1ff88e8ea3faab06a405/android/app/src/main/java/com/plaud/template/managers/DeviceManager.kt#L539-L577) checks for updates for a connected device. None of these pages provides a public standalone file or an offline emulation license. [Section 2.3 of the commercial terms](https://dev.plaud.ai/commercial-terms-of-service) restricts use of the partner SDK with other hardware. This project uses no partner binaries or credentials.

[Plaud Desktop downloads](https://support.plaud.ai/hc/en-us/articles/64176337794073-Download-and-install-Plaud-Desktop) install the desktop app. The [Note Pro transfer guide](https://support.plaud.ai/hc/en-us/articles/50947269502105-Transfer-files) covers recordings. Neither supplies an offline update for the recorder.

## Obtain a standalone image and check it locally

The official update guide gives no way to save the firmware to disk. The app downloads page provides mobile app installers. Plaud's User Agreement prohibits access to its devices or services through unauthorized third-party clients. If you need a standalone image, ask Plaud whether it supplies one for your exact hardware model, revision, and build and whether it permits offline emulation. Ask for the authorized download or export procedure, the full image and any required components, the exact byte sizes, and the manufacturer-supplied SHA-256 values or signature verification instructions. If Plaud cannot supply the file and authorization, stop at the version check. [Plaud support request](https://support.plaud.ai/hc/en-us/requests/new), [Plaud User Agreement](https://www.plaud.ai/pages/user-agreement#MainContent).

If Plaud supplies a file, keep the original bytes in a private directory outside the checkout. Record its official source, permitted use, hardware revision, build, file name, byte size, and expected digest. The Note Pro image format and required companion files are unknown. An over-the-air update can require an existing bootloader or a base release. Use the format and component list that Plaud supplies for your build.

On macOS, run `shasum -a 256` on the local file. On Linux, use `sha256sum`. Compare the result and byte size with Plaud's values for the exact file. If Plaud supplies a signature, follow its published verification procedure. A digest calculated from a local file identifies those bytes. Authenticity requires a trusted vendor reference. If the size or digest differs, discard that copy and return to the authorized source.

Once the `plaud` CLI is built, give it a local path.

```sh
plaud firmware --file "$HOME/plaud-firmware/note-pro.bin"
```

`note-pro.bin` is an example filename. The command opens a regular file read-only and reports the byte count and SHA-256 for an unverified image. It currently exits with an error for every input because there is no verified release or board model. For a missing file, check the path. For a directory or special file, pass the path to a regular file. For an empty or unreadable file, check the copy and its read permissions. If the CLI reports that the file changed, wait for the copy to finish before retrying. Local inspection needs neither a Plaud account nor a network connection. The command performs no download or device update.

The [September 16 owner report](https://github.com/Shawn-TKD/plaud-direct-pc-research/blob/main/firmware-research/NOTE-PRO-VS-NOTEPIN-S.md) lists 7,632,016 bytes and SHA-256 `493afef5c7efe30fefd26c686e4537493ec652001eb8174e8082cf3aceb23a2e` for its Note Pro V1.7.0 update. This hash is a third-party observation. Only an exact match on both fields adds the label to the CLI rejection. The test checks the metadata pair and single-field mismatches without possessing the package. The report does not grant permission to run the package. No entry was added to the executable profile list.

## Hardware and runtime evidence

| Area | Public evidence | What the runtime still needs |
| --- | --- | --- |
| Board and CPU | FCC ID `2BQL2-PN0300` identifies model `PN0300`. Plaud's filing lists `PN0301` through `PN0309` as color variants of the same circuit and module. The public internal-photo exhibit identifies the board and antenna area. [FCC filing index](https://device.report/fccid/2BQL2PN0300), [model declaration](https://manuals.plus/m/607fa008ef4f70fd4c82354de6090dd07c2136e8dc2803e39625621fc7c8efdc.pdf#page=1), [internal photos](https://manuals.plus/m/9245d2f274986e26b4ee95e2a49a5493c864c4ad7bd99b2335f6ff382d92ce5d.pdf). | Confirm the SoC, CPU instruction set, board revision, reset sequence, and any companion processor for the target build. The reviewed material did not establish those details. |
| Memory and storage | Plaud lists 64 GB of local recording storage for Note Pro. [Note and Note Pro comparison](https://support.plaud.ai/hc/en-us/articles/50218478191257-What-is-the-difference-between-Note-and-Note-Pro). | Identify the boot ROM, execution flash, RAM, partition layout, and image load addresses. The advertised storage capacity does not establish any of those values. |
| Audio, controls, and power | Plaud lists four MEMS microphones, a voice pickup sensor, an AMOLED display, a Record button, and a 500 mAh battery. It documents a vibration when recording starts or stops. [Note and Note Pro comparison](https://support.plaud.ai/hc/en-us/articles/50218478191257-What-is-the-difference-between-Note-and-Note-Pro), [recording controls](https://support.plaud.ai/hc/en-us/articles/50947244050201-Start-recording). | Identify and model the registers, buses, interrupt routing, and timing for the peripherals that the firmware initializes and uses. |
| Radio | Plaud documents BLE 5.4 and Wi-Fi Fast Transfer. The FCC report describes the Wi-Fi test mode and antenna. [Note and Note Pro comparison](https://support.plaud.ai/hc/en-us/articles/50218478191257-What-is-the-difference-between-Note-and-Note-Pro), [file transfer](https://support.plaud.ai/hc/en-us/articles/50947269502105-Transfer-files), [FCC exhibit, page 6](https://device.report/m/e2504b0f5f55a71662100fb1893b710cc7581abb4e418601d2c3fbf185baf042.pdf#page=6). | Identify the radio controller and the firmware interface. Then show which firmware layer emits the Bluetooth responses used in app tests. |

### Candidate silicon

The same [owner comparison](https://github.com/Shawn-TKD/plaud-direct-pc-research/blob/main/firmware-research/NOTE-PRO-VS-NOTEPIN-S.md) reports an `RTL8773DO` marker and a separate Wi-Fi component in the V1.7.0 package. These are leads for that release. A marker cannot establish the installed part, revision or hardware connections for V1.8.1. We did not copy a map from the Note, NotePin S or another recorder.

[Realtek's RTL8773D family page](https://www.realmcu.com/en/Products/RTL8773D-Series) lists a Cortex-M4F up to 160 MHz, audio DSPs and 16 MB of integrated flash for the DO-CG part. The page also uses the inconsistent description “ARMv8M mainline”. Neither this description nor the [documentation catalog](https://www.realmcu.com/en/Resources/Documentation/RTL8773D-Series) establishes a Note Pro reset vector, ROM dependencies, memory map or BLE interface. Renode 1.17.1 on the test host has no RTL8773DO board definition. The synthetic test's generic Cortex-M4, PL011 and GPIO addresses are unrelated to those unknowns.

### Runtime choice

The [Renode runtime check](renode.md) exercises a synthetic CPU, GPIO and UART through four native test clients. Renode is a candidate for the recorder. It can load a local executable, compose a board from CPU and peripheral models, and trace execution. Renode 1.17.1 is installed on the development host. The published supported-board list has no Plaud Note Pro entry. The BLE example connects virtual nRF52840 peers. A connection from an Android or iOS app will require a bridge to the actual Note Pro firmware transport. Choose a runtime once the target CPU, boot path, and peripheral interfaces are known. CPU emulation alone cannot provide the recorder's storage, controls, or radio. [Renode machines](https://renode.readthedocs.io/en/latest/basic/machines.html), [platform format](https://renode.readthedocs.io/en/latest/advanced/platform_description_format.html), [supported boards](https://renode.readthedocs.io/en/latest/introduction/supported-boards.html), [BLE simulation](https://renode.readthedocs.io/en/latest/tutorials/ble-simulation.html), [execution tracing](https://renode.readthedocs.io/en/latest/execution-tracing/execution-tracing.html).

The local Even Realities reference pins source URLs and image digests in `knowledge/specs/firmware/README.md`. Its Rust emulator inspects containers in `crates/even-emulator-core/src/firmware.rs` and runs version-specific boards and bridges under `crates/even-emulator-core/src/backend/renode/`. The R1 and G2 guides under `docs/emulator/` tie image load addresses and board models to firmware logs and firmware-generated Bluetooth responses. Plaud can use that evidence pattern once it has a verified image and board. The Even Realities images, SoCs, memory maps, and radio models describe different devices.

## Prove a firmware boot and native app interaction

These checks require a verified image, a supported board model, and a firmware-backed bridge. They are blocked in the current build. The Rust protocol model can exercise app behavior independently.

1. Record the image provenance, exact version, byte size, SHA-256, runtime version, and board revision. Load the image from the specified local path. Record the load addresses and executable ranges.
2. Cold boot and trace execution from reset into those ranges. Require a firmware-generated readiness signal and observe the firmware reading or writing required peripherals. Record boot and peripheral logs.
3. Connect each native example app through its public SDK and the bridge. Discover the recorder, read its firmware version, battery, and storage, and observe replies from the executing firmware. Exercise recording control from the app and a modeled button input. Verify a firmware-generated state event and the transfer and playback of a recording made with a known test audio input.
4. Disconnect, reconnect, and restart the runtime. Check the expected device and app state at each step. While the firmware CPU is halted, send a fresh command and require the response to stop. This checks that the bridge does not answer on behalf of the firmware.
5. Keep a reproducible run record with the commands, boot logs, test results for both platforms, and sanitized protocol frames. Keep manufacturer bytes, real credentials, device identifiers, and personal recordings out of source control and test artifacts.

The package tests use temporary files and public metadata to verify the rejection paths and fingerprint. No manufacturer image was available for local execution.
