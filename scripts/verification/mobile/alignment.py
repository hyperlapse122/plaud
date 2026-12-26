#!/usr/bin/env python3
"""Inspect ARM64 ELF load alignment without extracting the APK."""
import argparse
import json
from pathlib import Path
from struct import unpack_from
from zipfile import ZipFile

parser = argparse.ArgumentParser()
parser.add_argument("--app", choices=("react-native", "lynx"))
selected = parser.parse_args().app
results = []
for app in ([selected] if selected else ("react-native", "lynx")):
    apk = Path(f"apps/example-{app}/android/app/build/outputs/apk/debug/app-debug.apk")
    failures = []
    checked = 0
    if apk.exists():
        with ZipFile(apk) as archive:
            for name in archive.namelist():
                if not name.startswith("lib/arm64-v8a/") or not name.endswith(".so"):
                    continue
                data = archive.read(name)
                if data[:6] != b"\x7fELF\x02\x01":
                    raise ValueError("Expected a little-endian ELF64 library")
                offset = unpack_from("<Q", data, 32)[0]
                size, count = unpack_from("<HH", data, 54)
                loads = [
                    unpack_from("<Q", data, pos + 48)[0]
                    for pos in range(offset, offset + size * count, size)
                    if unpack_from("<I", data, pos)[0] == 1
                ]
                if not loads or min(loads) < 16384:
                    failures.append(Path(name).name)
                checked += 1
    status = "FAIL" if failures else "PASS" if checked else "BLOCKED"
    results.append(dict(environment=app + "-android", feature="ARM64 ELF load alignment",
                        status=status, evidence=f"{checked} libraries examined",
                        reason=", ".join(failures) or ("No ARM64 libraries" if not checked else "")))
    print(app, status, checked, *failures)
Path(".verification").mkdir(exist_ok=True)
output = f"alignment-{selected}.json" if selected else "alignment.json"
(Path(".verification") / output).write_text(json.dumps(dict(results=results), indent=2))
raise SystemExit(int(any(result["status"] != "PASS" for result in results)))
