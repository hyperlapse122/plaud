# Plaud Note Pro firmware

An account-authorized update query for model 881 returned a **V67585 (V1.8.1) full OTA package** on December 30, 2026. The [manual download and hashes](#obtain-the-update-outside-this-project) identify the external input. [Renode](renode.md#v67585-board) boots its application on a board that we wrote, with a replacement for the ROM of the chip. [Plaud's consumer guide](https://support.plaud.ai/hc/en-us/articles/50962920243737-How-do-I-update-the-firmware-for-my-Plaud-Note-Pro) covers installation on a connected recorder.

## Find the installed version and official update

1. Install the Plaud Mobile App for your phone and sign in to your Plaud account. [Official app downloads](https://eu.plaud.ai/pages/app-download).
2. Turn on Bluetooth and connect your Note Pro. If you need to bind it, choose **Add device**, select your model, and match the serial number on the recorder before you connect. [Plaud binding guide](https://support.plaud.ai/hc/en-us/articles/63439108932121-How-to-bind-your-Plaud-device).
3. Open **Device Settings** for the connected Note Pro and read **Firmware version**. Record the displayed version and the model on the device label. Keep the serial number private.
4. If you want to update the physical recorder, transfer any remaining recordings to the app and stop any active recording. Connect the recorder to a power adapter and use a stable internet connection. Tap **Firmware Update** if the app offers it, then keep the app open and the recorder powered until it restarts. The app installs the update on the recorder. **Up to Date** means the app offers no update for that device. [Plaud Note Pro firmware update guide](https://support.plaud.ai/hc/en-us/articles/50962920243737-How-do-I-update-the-firmware-for-my-Plaud-Note-Pro).

Plaud's [version display code](https://github.com/Plaud-AI/plaud-sdk-public/blob/bdd0f1fe74547b8bb5ea1ff88e8ea3faab06a405/android/app/src/main/java/com/plaud/template/managers/DeviceManager.kt#L527-L537) treats codes at or above 65536 as three packed version components. For example, `67585 = 1 × 65536 + 8 × 256 + 1` displays as `V1.8.1`. The SDK keeps the original raw value for protocol and account requests. A display label cannot establish the bytes of a release.

| Version or label | Evidence | Standalone image |
| --- | --- | --- |
| `V67585` / `V1.8.1` | One physical Note Pro reported build `67585` over BLE in the project's December 27, 2026 tests. The advertised build is a 24-bit field. [Hardware results](https://github.com/hyperlapse122/plaud/blob/9d4f2b61d84ff9d38af77fcf827096d342616b98/docs/verification-results.md#evidence-and-limits), [BLE protocol](protocol.md). | Account query returned a full OTA file. The service MD5 matched. See the local SHA-256 below. |
| `V67328` / `V1.7.0` | The prior account client's unit test supplied `V67328` as a request value to a test server. [Account client test](https://github.com/hyperlapse122/plaud/blob/9d4f2b61d84ff9d38af77fcf827096d342616b98/packages/protocol/test/account.test.ts#L118-L126). | A separate [owner report](https://github.com/Shawn-TKD/plaud-direct-pc-research/blob/main/firmware-research/NOTE-PRO-VS-NOTEPIN-S.md) identifies a package by size and hash. Its author supplies no binary. We did not obtain or run it. |
| `V1.3`, `V1.5`, `v1.6` | Plaud names `V1.3` for Adaptive mode, shows `V1.5` in the updater guide, and names `v1.6` for Auto-transfer. [Battery modes](https://support.plaud.ai/hc/en-us/articles/51379256572185-How-do-I-switch-the-battery-mode-of-my-Plaud-Note-Pro), [updater screenshot](https://support.plaud.ai/hc/article_attachments/58668329511193), [file transfer](https://support.plaud.ai/hc/en-us/articles/50947269502105-Transfer-files). | No official image, digest, or mapping to a BLE build verified. |
| `V1.0` | The PN0300 radio test report labels its test sample with hardware and software version `V1.0`. [FCC exhibit HB20250626029E-01, page 6](https://device.report/m/e2504b0f5f55a71662100fb1893b710cc7581abb4e418601d2c3fbf185baf042.pdf#page=6). | No link to a customer release verified. |

## Distribution and authorization

The [Plaud Embedded overview](https://docs.plaud.ai/plaud-embedded/overview) describes a partner integration and currently says enrollment is closed. Its [iOS OTA reference](https://docs.plaud.ai/plaud-embedded/ios-sdk) documents update metadata and pushing a local package to a recorder. The [Android OTA reference](https://docs.plaud.ai/plaud-embedded/android-sdk#firmware-update-ota) separates the version query, the download with an MD5 check and the installation. Approved integrations can receive a local file in the download callback. This is an update package for the connected recorder. It contains no reset ROM. Plaud warns that installing the update erases recordings. The [Android sample](https://github.com/Plaud-AI/plaud-sdk-public/blob/bdd0f1fe74547b8bb5ea1ff88e8ea3faab06a405/android/app/src/main/java/com/plaud/template/managers/DeviceManager.kt#L539-L577) checks for updates for a connected device. These pages do not grant an offline emulation license or specify how to boot this OTA on a virtual board. [Section 2.3 of the commercial terms](https://dev.plaud.ai/commercial-terms-of-service) restricts use of the partner SDK with other hardware. This project uses no partner binaries or credentials.

[Plaud Desktop downloads](https://support.plaud.ai/hc/en-us/articles/64176337794073-Download-and-install-Plaud-Desktop) install the desktop app. The [Note Pro transfer guide](https://support.plaud.ai/hc/en-us/articles/50947269502105-Transfer-files) covers recordings. Neither supplies an offline update for the recorder.

## Obtain the update outside this project

Check your authorization with Plaud before using an update outside the supported device workflow. The [User Agreement](https://www.plaud.ai/pages/user-agreement#MainContent) restricts access via unauthorized clients. A download entitlement does not establish permission to execute the package on another platform. Contact [Plaud support](https://support.plaud.ai/hc/en-us/requests/new) if you need an authorized export, execution rights, hardware revision information or a bootable development image.

1. In a Plaud-authorized account or partner workflow, sign in as the owner and confirm that the connected recorder is a Note Pro. The observation below is for model code `881`. Do not apply its URL or hashes to a different model.
2. Use the authorized version check with the installed version. [Account metadata](account.md#read-only-firmware-checks) describes the observed request. The service can return a download URL even when the current version equals the offered version. The consumer app may only show that it is up to date.
3. If your authorized client offers a file, use its download action or open the exact HTTPS URL returned for your device. In the observed run the service supplied [MFOTA_V1.8.1_20261012024324.bin](https://ota.plaud.ai/bins/MFOTA_V1.8.1_20261012024324.bin). On December 30, 2026 an independent HTTPS request to this vendor link required no credentials and returned HTTP 200 with the same byte count and SHA-256. The account session was used to discover the URL. Access, expiry and availability may change. If access is denied or the URL has changed, repeat the authorized check or contact support. Do not guess URLs or reuse someone else's session.
4. Save the unchanged file outside the checkout, for example in `$HOME/plaud-firmware/`. Keep it out of archives, CI, backups shared with the project and test reports. Stop before installing anything on a recorder. No installation was necessary to verify this download. The Plaud CLI, SDK, examples, build and CI never fetch an update.

### Observed release and integrity

| Field | Source and value |
| --- | --- |
| Version query | Account region `api-apne1.plaud.ai`, model `881`, current and offered build `V67585`. This particular request returned no newer build. |
| Release metadata | ID `1660`, numeric version `67585`, package type `full`, strategy `normal`, release start `2026-10-20T09:24:00` as reported, timezone unspecified. |
| Byte length | 7,641,888 measured locally |
| MD5 | `ada2362ddf6f14c35c525a41204c6eee` from the account response's `bin_md5`, independently matched against the file |
| SHA-256 | `3edbafceb83f395bd202a13530b3ebbac2f41da7b03b58db1ac6377a01a6569c` computed locally, independently reproduced during the migration |

The MD5 check reproduces Plaud's transfer check. The SHA-256 identifies the observed file. Neither establishes a manufacturer signature. The service label `full` describes the update. The chip ROM and the state that a factory stores in each recorder are absent.

### Run a local file

Install [Renode](https://renode.io/) (tested with 1.17.1) on PATH. Keep the unmodified `.bin` outside the checkout. From the repository root, run these commands on macOS. On Linux use `md5sum` and `sha256sum` for the two digest commands.

```sh
cargo build --locked -p plaud-emulator
file="$HOME/plaud-firmware/MFOTA_V1.8.1_20261012024324.bin"
md5 -q "$file"
shasum -a 256 "$file"
target/debug/plaud firmware --file "$file"
```

After about 15 seconds the command prints the same startup line as [`plaud serve`](emulator.md#run-the-model) and runs until SIGINT or SIGTERM. It uses only the network of this computer unless you pass `--lan`.

| Option | Behavior |
| --- | --- |
| `--serial <digits>` | Serial number of the recorder, 16 hexadecimal digits that start with 881. The default is `8810000000000001`. |
| `--unbound` | Start without an owner. The display shows the pairing code, and the button does not record. |
| `--sound <path>` | Ogg Opus file for the microphones. Create one with `ffmpeg -i input.wav -ac 1 -ar 48000 -c:a libopus -b:a 32k -vbr off -frame_duration 20 sound.ogg`. |
| `--card <path>` | Keep the storage in this file between runs. The command creates the file, and accepts an existing one only if a recorder wrote it and no other board uses it. It is a sparse file with an apparent size of 62.5 GB. |
| `--port`, `--lan`, `--token` | The same as for the model. |

Control the recorder from another terminal, or from the **Firmware** tab of the [hardware panel](../tools/HardwarePanel/README.md) on macOS. `GET /api/screen` returns the picture as a BMP file of 120 by 240 pixels. It has the orientation of the panel, so the text lies on its side. Take the three values from the startup line.

```sh
URL=… HTTP_URL=… TOKEN=…
target/debug/plaud send press_record --url "$URL" --token "$TOKEN"
target/debug/plaud send press_highlight --url "$URL" --token "$TOKEN"
target/debug/plaud send set_charging '{"on":true}' --url "$URL" --token "$TOKEN"
target/debug/plaud status --url "$URL" --token "$TOKEN"
curl -H "Authorization: Bearer $TOKEN" "$HTTP_URL/api/screen" -o screen.bmp
```

| Method | What it does to the board |
| --- | --- |
| `press_record` | Holds the button for 1.2 seconds. The application starts or stops a recording. |
| `press_highlight`, `wake_display` | Presses the button for 0.1 seconds. The application lights the display, or marks a moment of the running recording. |
| `set_battery` | Changes the reading of the battery gauge. The application reads it every 30 seconds. |
| `set_charging` | Connects or removes external power. |
| `drop_link` | Ends the connection of the phone. |

`plaud status` returns the state of the display, the number of commands to the vibration motor and the last log lines. Lines that start with `app` come from the application, and lines that start with `rom:` come from our ROM.

For a missing or empty input, check the path, permissions and completion of the external download. If the size or digest differs, stop and check the offered release and the vendor metadata again. A different version needs its own board. If Renode does not start, check that it is on PATH.

### Connect as the owner

The application accepts a phone only with a signature of its serial number, which the account service makes for the owner. If you own a Note Pro, this test signs in to your account and connects the SDK to the emulated recorder under the serial number of yours. It records from the SDK and with the button, listens live, downloads a recording, deletes it, renames the recorder, reconnects and signs out. All of this happens on the emulated recorder. The test changes nothing on your physical recorder and registers no device. The [account guide](account.md) explains the response key.

Put each value in a file that only you can read. Do not commit the files or share the output of a failed run.

```sh
PLAUD_NOTE_PRO_FIRMWARE="$file" PLAUD_EMAIL_FILE=… PLAUD_PASSWORD_FILE=… \
PLAUD_RESPONSE_KEY_FILE=… PLAUD_SERIAL_FILE=… \
  cargo test --locked -p plaud-sdk --test firmware the_owner -- --ignored
```

The example apps run a similar session. Set the same four variables, start an Android emulator or an iOS simulator, and prepare the [mobile build](verification.md#mobile-tests-and-observed-screens). The runner starts the board, and each app signs in with your account and connects as it does to a physical recorder. Only its radio is replaced. The runner removes the four values from its output. An `.xcresult` bundle can still contain them, so delete it.

```sh
python3 tools/test-mobile.py android "$ANDROID_SERIAL" --firmware "$file"
python3 tools/test-mobile.py ios "$SIMULATOR_UDID" --firmware "$file"
```

The [September 16 owner report](https://github.com/Shawn-TKD/plaud-direct-pc-research/blob/main/firmware-research/NOTE-PRO-VS-NOTEPIN-S.md) lists 7,632,016 bytes and SHA-256 `493afef5c7efe30fefd26c686e4537493ec652001eb8174e8082cf3aceb23a2e` for its Note Pro V1.7.0 update. This hash is a third-party observation. Only an exact match on both fields adds the label to the CLI rejection. The test checks the metadata pair and single-field mismatches without possessing the package. The report does not grant permission to run the package. No entry was added to the executable profile list.

## Hardware and runtime evidence

| Area | Public evidence | What the runtime still needs |
| --- | --- | --- |
| Board and CPU | FCC ID `2BQL2-PN0300` identifies model `PN0300`. Plaud's filing lists `PN0301` through `PN0309` as color variants of the same circuit and module. The public internal-photo exhibit identifies the board and antenna area. [FCC filing index](https://device.report/fccid/2BQL2PN0300), [model declaration](https://manuals.plus/m/607fa008ef4f70fd4c82354de6090dd07c2136e8dc2803e39625621fc7c8efdc.pdf#page=1), [internal photos](https://manuals.plus/m/9245d2f274986e26b4ee95e2a49a5493c864c4ad7bd99b2335f6ff382d92ce5d.pdf). | The application runs as RTL8773D code on a Cortex-M4F. The board revision is unconfirmed. |
| Memory and storage | Plaud lists 64 GB of local recording storage for Note Pro. [Note and Note Pro comparison](https://support.plaud.ai/hc/en-us/articles/50218478191257-What-is-the-difference-between-Note-and-Note-Pro). | The [V67585 board](renode.md#v67585-board) maps the flash, RAM and storage that the application uses. Our ROM replaces the one on the chip. |
| Audio, controls, and power | Plaud lists four MEMS microphones, a voice pickup sensor, an AMOLED display, a Record button, and a 500 mAh battery. It documents a vibration when recording starts or stops. [Note and Note Pro comparison](https://support.plaud.ai/hc/en-us/articles/50218478191257-What-is-the-difference-between-Note-and-Note-Pro), [recording controls](https://support.plaud.ai/hc/en-us/articles/50947244050201-Start-recording). | The display, button, motor, battery and charger are modeled. The audio processors only pass on sound that was encoded in advance. |
| Radio | Plaud documents BLE 5.4 and Wi-Fi Fast Transfer. The FCC report describes the Wi-Fi test mode and antenna. [Note and Note Pro comparison](https://support.plaud.ai/hc/en-us/articles/50218478191257-What-is-the-difference-between-Note-and-Note-Pro), [file transfer](https://support.plaud.ai/hc/en-us/articles/50947269502105-Transfer-files), [FCC exhibit, page 6](https://device.report/m/e2504b0f5f55a71662100fb1893b710cc7581abb4e418601d2c3fbf185baf042.pdf#page=6). | The application writes the advertisement and every GATT reply. Our ROM carries them to the host. Wi-Fi is absent. |

### Candidate silicon

The same [owner comparison](https://github.com/Shawn-TKD/plaud-direct-pc-research/blob/main/firmware-research/NOTE-PRO-VS-NOTEPIN-S.md) reports an `RTL8773DO` marker and a separate Wi-Fi component in the V1.7.0 package. The local V1.8.1 file also contains the text markers `RTL8773DO`, `MFOTA`, `V1.8.1` and `FreeRTOS`. The file does not start with an ELF header. These observations narrow the hardware search but cannot establish the installed chip, its revision, a memory map or the board wiring. We did not copy a map from the Note, NotePin S or another recorder.

[Realtek's RTL8773D family page](https://www.realmcu.com/en/Products/RTL8773D-Series) lists a Cortex-M4F up to 160 MHz, audio DSPs and 16 MB of integrated flash for the DO-CG part. The page also uses the inconsistent description “ARMv8M mainline”. Neither this description nor the [documentation catalog](https://www.realmcu.com/en/Resources/Documentation/RTL8773D-Series) establishes a Note Pro reset vector, ROM dependencies, memory map or BLE interface. Renode 1.17.1 on the test host has no RTL8773DO board definition. Our board uses a Cortex-M4F and the flash map documented by Realtek.

### Runtime choice

The [Renode runtime check](renode.md) exercises a synthetic CPU, GPIO and UART through four native test clients. We chose Renode for the V67585 board too. It can load a local executable, compose a board from CPU and peripheral models, and trace execution. Renode 1.17.1 is installed on the development host. The published supported-board list has no Plaud Note Pro entry. The BLE example connects virtual nRF52840 peers. Our board has no radio, so the ROM passes GATT events to the [test bridge](emulator.md#websocket-transport). [Renode machines](https://renode.readthedocs.io/en/latest/basic/machines.html), [platform format](https://renode.readthedocs.io/en/latest/advanced/platform_description_format.html), [supported boards](https://renode.readthedocs.io/en/latest/introduction/supported-boards.html), [BLE simulation](https://renode.readthedocs.io/en/latest/tutorials/ble-simulation.html), [execution tracing](https://renode.readthedocs.io/en/latest/execution-tracing/execution-tracing.html).

The local Even Realities reference pins source URLs and image digests in `knowledge/specs/firmware/README.md`. Its Rust emulator inspects containers in `crates/even-emulator-core/src/firmware.rs` and runs version-specific boards and bridges under `crates/even-emulator-core/src/backend/renode/`. The R1 and G2 guides under `docs/emulator/` tie image load addresses and board models to firmware logs and firmware-generated Bluetooth responses. The V67585 board follows that evidence pattern. The Even Realities images, SoCs, memory maps, and radio models describe different devices.

## Acceptance checks

Run the checks with the local file. They need Renode and no account.

```sh
export PLAUD_NOTE_PRO_FIRMWARE="$file"
cargo test --locked -p plaud-firmware --test note_pro -- --ignored
cargo test --locked -p plaud-firmware --lib halted -- --ignored
cargo test --locked -p plaud-sdk --test firmware the_application_closes -- --ignored
```

| Check | Result on December 30, 2026 |
| --- | --- |
| Cold boot to an advertisement with the stored serial number | Passed |
| Display, button, charger and vibration | Passed. Pictures inspected by eye, changes checked by tests. |
| Recording started and stopped with the button, sound stored in a file | Passed |
| Disconnect, new advertisement | Passed. Our ROM and the host refuse a second phone, not the application. |
| Signature check, malformed and wrong signature | Passed. The application refused both. |
| Silence while the processor is halted | Passed |
| Restart keeps the serial number and the storage | Passed |
| Two recordings one after the other | Passed. A separate run made 45 recordings in one session without a stop. |
| Session of an owner: status, live listening, recording, pause, button, list, download, playable copy, deletion, name, charger and reconnect | Passed through the Rust SDK with the [owner's account](#connect-as-the-owner). |
| Session of an owner in the example apps: sign-in, choice of the recorder, recording, live listening, pause, button, automatic download, deletion, name, charger, lost connection, reconnect and sign-out | Passed on the Android emulator and the iOS simulator. |

Keep manufacturer bytes, real credentials, device identifiers and personal recordings out of source control and test artifacts.
