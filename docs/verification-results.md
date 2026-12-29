# Historical verification results

The physical matrix records the legacy TypeScript and React Native run on December 27, 2026 KST. The Mac column refers to the former standalone CoreBluetooth probe. For the Rust workspace and native examples, run the [current verification guide](verification.md). Migration case mappings and gaps are in the [coverage ledger](migration/coverage.md).

## Legacy workspace baseline

The December 29 migration inventory reran 236 workspace cases and 19 Node tooling cases from commit `9d4f2b61d84ff9d38af77fcf827096d342616b98`. All 255 cases passed after building the imported workspace packages and making the installed commit linter available on `PATH`. An initial run before those builds failed to resolve the protocol package. A direct tooling run without the installed linter on `PATH` failed to start the linter. Jest emitted React `act` warnings while its five cases passed.

## Legacy physical and simulated matrix

| Feature                                                  | simulated  | mac        | react-native-android | react-native-ios |
| -------------------------------------------------------- | ---------- | ---------- | -------------------- | ---------------- |
| Physical build, installation and launch                  | N/A        | N/A        | PASS                 | PASS             |
| Advertisement recognition                                | PASS       | PASS       | PASS                 | PASS             |
| Account authentication and session                       | PASS       | PASS       | PASS                 | PASS             |
| GATT discovery and notify subscription observed directly | N/A        | PASS       | N/A                  | N/A              |
| Direct read of notify characteristic                     | N/A        | N/A        | N/A                  | N/A              |
| State and battery                                        | PASS       | PASS       | PASS                 | PASS             |
| Firmware and storage                                     | PASS       | PASS       | PASS                 | PASS             |
| Settings write and readback                              | PASS       | NOT TESTED | NOT TESTED           | NOT TESTED       |
| Record, pause, resume, stop                              | PASS       | PASS       | PASS                 | PASS             |
| External button start and stop events                    | PASS       | PASS       | NOT TESTED           | NOT TESTED       |
| List and new recording                                   | PASS       | PASS       | PASS                 | PASS             |
| Download                                                 | PASS       | PASS       | PASS                 | PASS             |
| Explicit offset, size and checksum proof                 | PASS       | PASS       | NOT TESTED           | NOT TESTED       |
| PCM decode or advancing playback                         | N/A        | PASS       | PASS                 | PASS             |
| Disconnect                                               | PASS       | PASS       | PASS                 | PASS             |
| Explicit reconnect cycle                                 | PASS       | PASS       | PASS                 | NOT TESTED       |
| Relaunch restores account and session                    | PASS       | N/A        | PASS                 | PASS             |
| Permission denial and recovery                           | NOT TESTED | NOT TESTED | NOT TESTED           | NOT TESTED       |
| Interrupted download recovery                            | PASS       | NOT TESTED | NOT TESTED           | NOT TESTED       |
| Unexpected link loss and recovery                        | PASS       | NOT TESTED | NOT TESTED           | NOT TESTED       |
| Unanswered request and later success                     | PASS       | NOT TESTED | NOT TESTED           | NOT TESTED       |
| Malformed and repeated packets                           | PASS       | N/A        | N/A                  | N/A              |
| Background and foreground                                | N/A        | N/A        | NOT TESTED           | NOT TESTED       |
| Heap leak profiling                                      | NOT TESTED | NOT TESTED | NOT TESTED           | NOT TESTED       |
| Accessibility tree automation                            | N/A        | N/A        | PASS                 | BLOCKED          |
| Other firmware compatibility                             | N/A        | BLOCKED    | BLOCKED              | BLOCKED          |
| ARM64 ELF load alignment                                 | N/A        | N/A        | PASS                 | N/A              |
| Previously downloaded multi-stream playback              | N/A        | N/A        | NOT TESTED           | NOT TESTED       |
| Deletion, unbinding and reset                            | NOT TESTED | N/A        | N/A                  | N/A              |

## Evidence and limits

Run on 2026-12-27 KST with one bound Note Pro reporting V67585 and protocol 20. Each mobile column represents one physical phone and the actual example app. The owner entered credentials. Automatic downloads were temporarily disabled at startup. No destructive commands were part of the hardware journeys. Playback means observed position advance or decoded PCM. Nobody rated audio quality. The direct link's notify characteristic did not expose read capability.

The simulated column includes the protocol suites, the shared app model and the Mac read journey over SimulatedNotePro. The protocol suites passed 86 assertions at the test-case level. The shared model passed 29 tests covering stored credentials, interrupted handshakes, link recovery, settings and transfers. Fixed byte vectors cover state, stop and truncated file packets independently of the simulator. The simulator and client still share key and command helpers. These checks establish no compatibility beyond the observed target.

The ignored local evidence includes protocol/2026-12-26T16-03-02.333Z/result.json, ble-1798300888351.json for the full Mac run, ble-1798299180854.json for paired button pushes, and observations.json for reviewed screen transitions under .verification. The matrix generator produced matrix.json and matrix.md. The Mac run verified advertisement and handshake agreement, three authenticated connections with subscription teardown, contiguous file chunks, checksum validation, removal of a secondary stream and decoding with ffmpeg. An earlier scan missed the sleeping or occupied recorder. Discovery succeeded after the owner prepared it. The precise cause was not established.

- React Native Android showed the active, paused and resumed states and an eight-second row after stop. A fresh download showed both copies. The position advanced from zero to three seconds. The driver confirmed Disconnect, Connect and Connected again. Evidence includes mobile/react-native-android-1798300742651.json and mobile/react-native-android-1798300821414.json.
- React Native iOS reached search after rebuilding with a response key. The owner helped select the device. The app displayed V67585, battery and storage, then a new eleven-second row after a complete recorder cycle. In the final build a three-second download showed both copies and advanced to two seconds. A separate owner-confirmed recording was stopped at the owner's request and left on the recorder.

## Legacy findings

The SDK accepted state and stop replies shorter than the fields it read. Missing bytes became zero. The legacy fix set minimum sizes of 16 and 13. The simulator lacked the final state byte. The legacy parser changed from returning empty or short chunks to returning null on truncated file packets. The physical recorder accepted the stricter checks. No contradictory documented wire value was established.

The original iOS Expo Release configuration omitted the key when Expo replaced the environment object. The legacy fix read the local file directly with `parseEnv`. The rebuilt manifest matched the configured value without exposing it.

Android failed on previously generated multi-stream files with a native prepare error or an Opus decoder error. The legacy library fix validated the entire container and kept the first logical stream for new playback copies. It preserved originals and recognized previously verified copies. The final Mac file actually contained a secondary stream. Fresh copies played on both platforms. The regression used different test files on different decoders. Old local copies were not migrated. The legacy workflow cleared Metro’s cache after changes to compiled packages.

The physical runs did not cover every recovery or settings path. Mobile UI evidence does not establish byte-for-byte identity, full duration playback or resource stability. Missing accessibility coverage means a manual or visual step was necessary. Earlier failed driver attempts remain separate from subsequent observations.
