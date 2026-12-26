# Verify a Note Pro change

Run the skills from the checkout root. Read each feature map before driving the target. P means a software oracle exists or can be built. B means a Mac can observe the device directly. Each mobile column means a physical build can exercise the feature. A dash marks an absent surface. These are capabilities, not results.

| Behavior and wire IDs                                   | P         | B         | RN Android | RN iOS   | Lynx Android | Lynx iOS |
| ------------------------------------------------------- | --------- | --------- | ---------- | -------- | ------------ | -------- |
| Manufacturer data, projects 881/883, v20 filter         | yes       | yes       | yes        | yes      | yes          | yes      |
| Bluetooth permission, GATT, native lifecycle            | -         | yes       | yes        | yes      | yes          | yes      |
| Account region, key pair, signature, registration check | mock      | signature | yes        | yes      | yes          | yes      |
| New binding, sign-out, forget, Find My reset 128        | fake only | excluded  | excluded   | excluded | excluded     | excluded |
| Exchange, handshake 1, clock 4, state 3                 | yes       | yes       | yes        | yes      | yes          | yes      |
| Battery 9, storage 6, name 108                          | yes       | yes       | yes        | yes      | yes          | yes      |
| Setting 8, battery mode 32, beacon 49, Find My 27       | yes       | read      | yes        | yes      | yes          | yes      |
| USB 103, rename 107, firmware lookup                    | yes       | -         | yes        | yes      | yes          | yes      |
| Record 20, pause 21, resume 22, stop 23                 | yes       | yes       | yes        | yes      | yes          | yes      |
| Push 9, 20–23, keepalive 138, event 19                  | synthetic | observe   | indirect   | indirect | indirect     | indirect |
| List 26, range 28, end 29, cancel 29/30                 | yes       | yes       | yes        | yes      | yes          | yes      |
| Device trash 30/31, local trash and purge               | fake only | excluded  | excluded   | excluded | excluded     | excluded |
| Decryption, Ogg CRC, duration, decoding                 | bytes     | yes       | yes        | yes      | yes          | yes      |
| Library sync, resume, local titles, sharing             | partial   | -         | yes        | yes      | yes          | yes      |
| Reconnect, interrupted recording, timeouts              | yes       | yes       | yes        | yes      | yes          | yes      |
| OS background, relaunch, permission recovery            | -         | -         | yes        | yes      | yes          | yes      |
| Invalid packets, reordered and repeated frames          | yes       | -         | -          | -        | -            | -        |

The protocol owns framing, keys, commands, session queues, simulator, account client and file library. The example model owns connection retries, recorder state, capability gates and sync. React Native uses its central and Expo files. Lynx crosses a native bridge. Check each platform separately. A UI label cannot prove an individual wire exchange. For commands without controls use the session tests or the Mac command map. Never exercise destructive paths on hardware.

Use one recorder at a time. Disable automatic download before connection. Stop on a registration prompt. Compare the same action and postcondition across targets. A missing notification before parsing points to transport. A valid reply with a wrong decoded field points to the codec. A correct field with a stale screen points to the app or bridge. Record firmware and repeat on the same version before attributing a discrepancy to firmware. Preserve only synthetic fixtures.

Edit the project skills in [skills](../skills). [agents.toml](../agents.toml) declares each local source with `path:`. Run `mise install` at the repository root after cloning. Its postinstall hook installs the project skills and runs `pnpm install --frozen-lockfile`. After editing a skill or its feature map, refresh only the skills and check the installation.

```sh
mise exec -- dotagents --project install
mise exec -- dotagents --project doctor
```

Codex reads the installed copies in `.agents/skills`. Claude Code uses the generated `.claude/skills` link to that directory. Keep generated files out of Git. Use `--project` to leave global settings unchanged.

Invoke `$verify`, `$verify-ble` or `$verify-protocol` in Codex and `/verify`, `/verify-ble` or `/verify-protocol` in Claude Code. After changes to commands, tests or labels update the affected map and rerun the named journey. Use $pstack:maintain-verification-skill to audit coverage.

## Compare runs

Run `scripts/verification/matrix.mjs` with explicit JSON files in chronological order. It accepts protocol result.json, BLE reports, mobile screen checks and reviewed observations. Each reviewed file has a results array with environment, feature, status and evidence or reason. Use the same feature name only for equivalent assertions. A suite result is evidence for the suite alone. Missing combinations stay NOT TESTED. The latest row wins and a changed verdict retains its predecessor in .verification/matrix.json. Read .verification/matrix.md alongside the evidence.

For example, after running the protocol and BLE skills in a fresh checkout, run `scripts/verification/matrix.mjs .verification/protocol/*/result.json .verification/ble-*.json`. Select only the current run when the folder contains older evidence. Avoid host doctor reports as inputs. See the [physical run](verification-results.md) for the reviewed comparison.

## Why CoreBluetooth

Swift owns the central manager, characteristics and asynchronous delegate callbacks. The Node adapter serializes operations over private pipes. Notifications travel independently of command acknowledgments. The TypeScript SDK owns advertisement validation, account authentication, encrypted sessions, command matching and file reconstruction. The helper is a development app bundle so the Mac can display a Bluetooth purpose string. No mobile runtime or published dependency is required. Direct reads are conditional on the characteristic properties. Connection attempts and native operations have bounded deadlines.
