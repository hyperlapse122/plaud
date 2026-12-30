# Rust quickstart

Build a command-line program that opens a Plaud client in an empty directory and checks that it has no saved recorder. The program works offline. It needs no Plaud account and no recorder.

## Prerequisites

- macOS or Linux.
- Stable [Rust with Cargo](https://www.rust-lang.org/tools/install) and Git.
- A C compiler. On macOS, run `xcode-select --install`. On Linux, install GCC or Clang.

The first build downloads the Plaud repository and the dependencies.

## Create the project

<!-- run -->
```sh
cargo new plaud-quickstart
cd plaud-quickstart
```

Replace `Cargo.toml` with this file. Cargo finds the `plaud-sdk` crate inside the Git repository.

<!-- file: Cargo.toml -->
```toml
[package]
name = "plaud-quickstart"
version = "0.1.0"
edition = "2021"

[dependencies]
plaud-sdk = { git = "https://github.com/hyperlapse122/plaud", tag = "v0.4.0" }
```

Replace `src/main.rs` with this file.

<!-- file: src/main.rs -->
```rust
use plaud_sdk::PlaudClient;

fn main() -> std::io::Result<()> {
    let directory = std::env::temp_dir().join("plaud-quickstart");
    std::fs::create_dir_all(&directory)?;

    let client = PlaudClient::new(directory.to_string_lossy().into_owned());
    let recorder = client.saved_serial().unwrap_or("none".into());
    println!("Plaud SDK loaded. Saved recorder: {recorder}");
    Ok(())
}
```

## Run it

<!-- run -->
```sh
cargo run
```

The last line of the output confirms that the SDK loaded:

<!-- output -->
```text
Plaud SDK loaded. Saved recorder: none
```

## Update the SDK

A Git tag is an exact version, so `cargo update` does not move to a newer release. Change `tag` to a [published release](https://github.com/hyperlapse122/plaud/releases) and build again.

`plaud-sdk` is the only public crate. The other crates in the repository are internal, including `plaud-testing` and `plaud-host`, and they can change in any release.

## Connect a recorder

The Rust SDK has no Bluetooth adapter. To reach a recorder from Rust, implement the `Gatt` trait over your own Bluetooth connection and pass it to `PlaudClient::connect`. You also need a physical Note Pro and [an authorized account](../account.md). The [Kotlin](kotlin.md) and [Swift](swift.md) SDKs include an adapter.
