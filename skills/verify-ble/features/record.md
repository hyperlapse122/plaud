# Record

## Sub-features

recording button

## How to get to it (user POV)

With no active recording, choose recording for commands or button to operate the recorder yourself.

## Driving it with the BLE CLI

Choose one command per run.

```sh
scripts/verification/ble.mjs recording
scripts/verification/ble.mjs button
```

Require a fresh ID, active state, matching pause and resume acknowledgments, stop, idle and a new nonempty list entry. For button require matching start and end pushes and idle. Treat contradictory evidence as FAIL and missing prerequisites as BLOCKED.

## Gotchas

Stop the physical recording within the displayed deadline. Never stop a pre-existing recording.
