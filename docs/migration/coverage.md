# Migration coverage

This is a historical record of the move from the JavaScript SDKs to the native SDK. You do not need it to use the current SDK.

The baseline is Git commit `9d4f2b61d84ff9d38af77fcf827096d342616b98`. [files.tsv](files.tsv) accounts for all 215 paths from its recursive Git tree, including configuration, documentation, licenses, source, tests, and verification tools. [tests.tsv](tests.tsv) accounts for 255 executed test cases. Each parameterized invocation has its own row. When a runner printed the same title for several invocations, the row adds the distinguishing input in brackets.

## Read the ledgers

A file row identifies what happened to an old path.

| Status | Meaning |
| --- | --- |
| `retained` | The path still has its baseline role. |
| `replaced` | The destination takes over the path's main role. Refer to the reason and test ledger for scope differences. |
| `retired` | The migration drops the path and records why. |
| `unverified` | The corresponding behavior, tool, or fixture has no established replacement or proof. |

A test row identifies the old file and case name. A `mapped` row names a native assertion in `path#symbol` form. Check its reason for how the old condition is exercised. An `unverified` row records a specific gap or the implementation area to inspect. A `retired` row covers an intentionally dropped legacy interface or tool. A pipe joins multiple destination paths and `-` means no destination.

## Run the checker

Run with Python 3.9 or newer.

```sh
python3 tools/coverage.py
python3 tools/coverage.py --baseline
```

The default check validates row structure, unique identities, the frozen inventories, referenced paths, and named test symbols. It works in a source archive and uses no Git history. The baseline option also compares the file ledger with the pinned commit's Git tree. To use a separate repository that contains that commit, run `python3 tools/coverage.py --baseline /path/to/repo`. The script exits nonzero on an invalid ledger or unavailable requested Git tree.

The baseline fingerprints use sorted UTF-8 identities joined with tabs and a trailing newline per row. The file identity is the old path. The test identity is the old path and executed case title. Dispositions, destinations, and reasons can change without changing the inventory. Ledger validation measures accounting and reference integrity. See [verification](../verification.md) for running native tests and examples.

## Baseline evidence and open checks

The inventory used `git ls-tree -r` at the pinned commit, JSON reports from Vite+ and Jest, and Node test output attributed to the original tooling files. The workspace totals were protocol 110, emulator 69, React Native adapter 18, browser adapter 5, shared example 29, and React Native screens 5. Tooling totals were commit lint 9, publication scanner 8, and verification journey 2.

The new decoder tests cover incremental Ogg pages and synthetic encrypted audio across arbitrary transport chunks, including segment resets. The model tests cover disabled and configured handshake deadlines, account ownership, event redaction, and transfer recovery. The SDK test for a damaged partial file confirms that deletion stays blocked until the replacement is verified. These results use synthetic input and do not establish that a manufacturer device produces identical bytes.

The SDK cross-bridge tests exercise recording control, download, charging, refusal, reconnect, and live audio over WebSocket. The separate CLI shutdown test requires a prebuilt CLI and is intentionally ignored by the default Cargo run. Run it explicitly with `PLAUD_BINARY="$PWD/target/debug/plaud" cargo test --locked -p plaud-sdk --test cross_bridge cli_sigterm_closes_authenticated_sdk_session -- --ignored` after `cargo build --locked -p plaud-emulator`. The Kotlin and Swift tests exercise recording, local copies, cleanup, and reconnects through the public SDK. Android navigation and Apple audio playback tests add platform coverage. A test's presence is not proof it was executed in a particular environment. See [verification](../verification.md) for execution results and blocked environments. See the [historical results](../verification-results.md) for the earlier physical results and their limits.

## Reconciliation of the 49 previously unverified cases

The [case ledger](tests.tsv) now maps 248 of 255 cases to native assertions. Seven retired cases concern discontinued interfaces or tooling. There are no unassigned test cases. A single baseline case may require several tests, and several cases may share one scenario.

| Baseline area | Cases | Evidence in this revision |
| --- | ---: | --- |
| Shared app model | 19 | Owner restoration and refusal, explicit registration, connection replacement, permission recovery, cancellation, interruption, verified deletion and localization. See [Android owner tests](../../android/app/src/androidTest/kotlin/dev/h82/plaud/example/OwnerSessionTest.kt) and [iOS session tests](../../apple/Example/PlaudExampleTests/SessionTests.swift). |
| Example screens | 5 | Compose sign-in, device choice and failure copy, navigation, recording actions and [SwiftUI deletion confirmation](../../apple/Example/PlaudExampleUITests/NavigationTests.swift). |
| Emulator and protocol session | 3 | Late host discovery, malformed replies and session behavior in the [test transport](../../crates/plaud-testing/tests) and [SDK](../../crates/plaud-sdk/tests). |
| Recording library | 4 | [Deletion outcomes](../../crates/plaud-sdk/tests/deletion.rs) and real filesystem behavior in [library tests](../../crates/plaud-library/tests/library.rs). |
| React Native central, file and radio adapters | 18 | [Android adapter tests](../../android/sdk/src/test/kotlin/dev/h82/plaud) exercise the native BLE boundary. Rust tests use temporary directories and separate macOS volumes for file semantics. |

The [file ledger](files.tsv) has 168 replacements, 14 retained files, 30 retired paths and three unverified physical BLE tools. These last three are the former Mac central, BLE runner and journey. Their hardware workflow is tracked in [issue 16](https://github.com/hyperlapse122/plaud/issues/16). No model result establishes physical radio behavior or manufacturer boot.
