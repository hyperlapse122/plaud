# Transfer

## Sub-features

download full

## How to get to it (user POV)

Use download to create and transfer one new recording. Use full to add smoke and reconnect.

## Driving it with the BLE CLI

Choose one command per run.

```sh
scripts/verification/ble.mjs download
scripts/verification/ble.mjs full
```

Require contiguous chunks up to the listed size, successful decryption, valid Ogg checksums, positive duration and decoded PCM from ffmpeg. Treat contradictory evidence as FAIL and missing prerequisites as BLOCKED.

## Gotchas

Audio stays in memory. Missing ffmpeg blocks playback. Do not retry by choosing a pre-existing file.
