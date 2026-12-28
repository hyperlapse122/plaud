# @hyperlapse122/plaud-protocol

## 0.2.0

### Minor Changes

- ebab74b: Drop Lynx support. `@hyperlapse122/plaud-lynx` gets no more releases and is removed from the registry. `cleanTitle` now needs an engine with `String.prototype.normalize`.
- ebab74b: Add an emulator of the Note Pro with a command line, an HTTP API, a WebSocket for raw Bluetooth data and a radio for apps and tests. The simulated device of the protocol package now has an advertisement, an owner that the first account can become, a charger, refusals to record, deadlines, a restart after the Find My reset, and transfers of the running recording. `encodeNoteProAdvertisement` writes manufacturer data.
- b64928a: Add a Web Bluetooth client for Note Pro recording controls, Ogg downloads and live playback. The protocol package now supports incremental Ogg decoding and cancellable recording transfers.

## 0.1.0

### Minor Changes

- 51767cf: Add the protocol, the recording library, the account client, the simulated device, and Bluetooth access for React Native and Lynx.

### Patch Changes

- 73b5b6e: Reject truncated state, stop and file packets. Keep the original recording intact and extract its first Ogg stream for playback on Android.

## 0.1.0-next.0

### Minor Changes

- 51767cf: Add the protocol, the recording library, the account client, the simulated device, and Bluetooth access for React Native and Lynx.
