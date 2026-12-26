# Status

## Sub-features

device-info recordings smoke

## How to get to it (user POV)

Start with an idle recorder. Choose smoke to read status and list together.

## Driving it with the BLE CLI

Choose one command per run.

```sh
scripts/verification/ble.mjs device-info
scripts/verification/ble.mjs recordings
scripts/verification/ble.mjs smoke
```

Require an active-state reply, battery at most 100, free space within capacity, a name and matching setting IDs. Require unique list IDs. Treat contradictory evidence as FAIL and missing prerequisites as BLOCKED.

## Gotchas

An empty list is valid. A busy recorder blocks listing. Settings are read only.
