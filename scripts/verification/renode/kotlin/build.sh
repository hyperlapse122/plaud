#!/bin/sh
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(CDPATH= cd -- "$script_dir/../../../.." && pwd)

cd "$repo_root"
export CARGO_TARGET_DIR="$repo_root/target"
cargo build --locked -p plaud-testing -p plaud-bindgen
case "$(uname -s)" in
    Darwin) extension=dylib ;;
    Linux) extension=so ;;
    *) echo "Use macOS or Linux for the JVM probe." >&2; exit 1 ;;
esac
target/debug/plaud-bindgen generate --metadata-no-deps --no-format \
    --crate plaud_testing --language kotlin --out-dir target/verification/renode/kotlin \
    "target/debug/libplaud_testing.$extension"
# Regenerate this two-file probe as a unit. Incremental compilation can retain
# declarations from the previous external UniFFI source after an API change.
"$repo_root/android/gradlew" -p "$script_dir" -Pkotlin.incremental=false installDist

printf '%s\n' "$script_dir/build/install/renode-gatt-probe/bin/renode-gatt-probe"
