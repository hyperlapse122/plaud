# Link

## Sub-features

doctor scan connect reconnect

## How to get to it (user POV)

Wake the bound recorder near the Mac and release any phone connection.

## Driving it with the BLE CLI

Choose one command per run.

```sh
scripts/verification/ble.mjs doctor
scripts/verification/ble.mjs scan
scripts/verification/ble.mjs connect
scripts/verification/ble.mjs reconnect
```

Require powered Bluetooth, a v20 advertisement, then matching target, signature, discovery, subscription and authenticated clock sync. Reconnect requires three complete sessions with confirmed unsubscribe and disconnect. Treat contradictory evidence as FAIL and missing prerequisites as BLOCKED.

## Gotchas

The notify characteristic may lack read. Mark that read N/A. Repeating connections does not measure heap growth.
