#!/usr/bin/env python3
"""Build the replacement ROM of the Renode board, or check the committed copy."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "crates/plaud-firmware/rom"
COMMITTED = ROOT / "crates/plaud-firmware/src/renode/note_pro.thumb"
TARGET = "thumbv7em-none-eabi"


def build():
    # Flags from outside would make the result depend on the machine.
    environment = {name: value for name, value in os.environ.items() if "RUSTFLAGS" not in name}
    subprocess.run(
        ["cargo", "rustc", "--release", "--locked", "--target-dir", "target", "--", "-Clink-arg=--oformat=binary"],
        cwd=SOURCE,
        env=environment,
        check=True,
    )
    return (SOURCE / "target" / TARGET / "release/plaud-note-pro-rom").read_bytes()


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, epilog=f"Needs the Rust target: rustup target add {TARGET}"
    )
    parser.add_argument("--check", action="store_true", help="fail when the committed copy differs from the source")
    args = parser.parse_args()
    built = build()
    if args.check:
        if built != COMMITTED.read_bytes():
            sys.exit("The committed ROM differs from its source. Run tools/rom.py.")
        return
    COMMITTED.write_bytes(built)


if __name__ == "__main__":
    main()
