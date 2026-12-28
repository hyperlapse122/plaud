# Emulator

## Sub-features

Scan and advertisement, the raw data WebSocket, the HTTP API, access with a token, the command line and the radio for apps.

## How to get to it (user POV)

Run `scripts/verification/protocol/run.mjs doctor` from the repository root.

## Driving it with the protocol runner

Run `scripts/verification/protocol/run.mjs run emulator`. PASS requires successful builds of the protocol, web and emulator packages, a zero exit and passing assertions in the saved log. The tests open real sockets on free local ports and start `dist/cli.js` as a process.

## Gotchas

The emulator uses the simulator of the protocol package. A pass proves the behavior of `docs/protocol.md` over a socket, not that of a device or of a Bluetooth stack.
