"""Prepare a single workspace release with Knope."""

from pathlib import Path
import re
import subprocess
import sys
import tomllib

version, = sys.argv[1:]
old = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
if not re.fullmatch(r"\d+\.\d+\.\d+(-next\.\d+)?", version) or version == old:
    sys.exit("Supply a new version such as 0.4.0 or 0.4.0-next.0.")
subprocess.run(["knope", "prepare", "--override-version", version], check=True)
if tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"] != version:
    sys.exit("Knope did not update the workspace. Check .changeset/.")
for file in (
    "README.md",
    "android/consumer/build.gradle.kts",
    "android/host-consumer/build.gradle.kts",
    "docs/quickstart/kotlin.md",
    "docs/quickstart/rust.md",
    "docs/quickstart/swift.md",
):
    path = Path(file)
    source = path.read_text()
    if old not in source:
        sys.exit(f"Missing version {old} in {file}")
    path.write_text(source.replace(old, version))
subprocess.run(["cargo", "metadata", "--format-version", "1"], stdout=subprocess.DEVNULL, check=True)
