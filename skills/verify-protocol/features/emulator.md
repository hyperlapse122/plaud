# Emulator

Run `cargo test --locked -p plaud-emulator -p plaud-testing -p plaud-host`. For a manual smoke check, start a loopback model and keep its startup JSON in the local terminal.

```sh
cargo run --locked -p plaud-emulator --bin plaud -- serve --port 0 --recordings 3,8
```

Use the generated WebSocket URL and token with the native test link. Check that a recording action changes the model state and reaches the connected client. Use `Ctrl+C` to stop the CLI. For an embedded host, call `shutdown()` before releasing it.

Keep real credentials and recordings out of the model. Record socket, HTTP control, and local model results individually. See the [emulator guide](../../../docs/emulator.md) for transport details.
