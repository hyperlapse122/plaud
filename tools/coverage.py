#!/usr/bin/env python3
"""Validate the pinned migration ledgers without running the mapped tests."""

import argparse
import csv
import hashlib
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
from collections import Counter

ROOT = Path(__file__).resolve().parent.parent
BASELINE = "9d4f2b61d84ff9d38af77fcf827096d342616b98"
FILE_COLUMNS = ("baseline_path", "status", "destination", "reason")
TEST_COLUMNS = ("baseline_path", "case", "status", "destination", "reason")
FILE_IDS = "f5a25359178ecdc3b95efc96b0d6dac74a6018cdc1f4eb07217305364fe47b01"
TEST_IDS = "20d1f3951223ff698afaae1e2b86c558065a4c16b30e952631bf89b476f13172"


def read_ledger(filename, columns, key_width, statuses, fingerprint, errors):
    ledger = ROOT / "docs" / "migration" / filename
    entries = {}
    with ledger.open(encoding="utf-8", newline="") as stream:
        rows = csv.reader(stream, delimiter="\t", strict=True)
        if tuple(next(rows, ())) != columns:
            errors.append(f"{filename} has an invalid header")
            return entries
        for row in rows:
            location = f"{filename}:{rows.line_num}"
            if len(row) != len(columns) or any(
                not value.strip() or value != value.strip()
                or any(char in value for char in "\t\r\n")
                for value in row
            ):
                errors.append(f"{location} has an invalid row")
                continue
            key = tuple(row[:key_width])
            if key in entries:
                errors.append(f"{location} repeats {key}")
                continue
            status, destination, reason = row[key_width:]
            entries[key] = (status, destination, reason)
            if status not in statuses:
                errors.append(f"{location} has unknown status {status!r}")
                continue
            if status == "retired":
                if destination != "-":
                    errors.append(f"{location} must use '-' for a retired destination")
            elif destination == "-":
                if status != "unverified":
                    errors.append(f"{location} is missing a destination")
            else:
                for reference in destination.split("|"):
                    check_destination(reference, status, location, errors)
    inventory = "".join("\t".join(key) + "\n" for key in sorted(entries))
    if hashlib.sha256(inventory.encode()).hexdigest() != fingerprint:
        errors.append(f"{filename} IDs differ from the pinned baseline inventory")
    return entries


def check_destination(reference, status, location, errors):
    path, separator, symbol = reference.partition("#")
    relative = PurePosixPath(path)
    if not relative.parts or relative.is_absolute() or ".." in relative.parts or path != relative.as_posix():
        errors.append(f"{location} has an invalid destination {reference!r}")
        return
    target = ROOT / relative
    if not target.resolve().is_relative_to(ROOT) or not target.exists():
        errors.append(f"{location} points to a missing destination {path!r}")
        return
    if status == "mapped":
        if (not separator or not symbol.isidentifier() or not target.is_file()
                or not re.search(
                    rf"(?m)^\s*(?:async +)?(?:fn|def|fun|func) +{re.escape(symbol)}\s*\(",
                    target.read_text(encoding="utf-8"),
                )):
            errors.append(f"{location} points to an unknown test symbol {reference!r}")
    elif separator:
        errors.append(f"{location} uses a symbol for status {status!r}")


def compare_git(repo, files, errors):
    command = [
        "git", "--no-replace-objects", "-C", str(repo),
        "ls-tree", "--full-tree", "-r", "-z", "--name-only", BASELINE,
    ]
    result = subprocess.run(
        command, capture_output=True, check=False,
        env={**os.environ, "GIT_NO_LAZY_FETCH": "1"},
    )
    if result.returncode:
        detail = result.stderr.decode(errors="replace").strip()
        errors.append(f"Could not read the pinned Git tree in {repo}. {detail}")
        return
    baseline_paths = set(result.stdout.decode().rstrip("\0").split("\0"))
    ledger_paths = {path for path, in files}
    errors.extend(f"Missing baseline path {path}" for path in sorted(baseline_paths - ledger_paths))
    errors.extend(f"Unexpected baseline path {path}" for path in sorted(ledger_paths - baseline_paths))


def main():
    parser = argparse.ArgumentParser(
        description="Check migration ledgers and destination paths against the pinned inventory.",
        allow_abbrev=False,
    )
    parser.add_argument(
        "--baseline", type=Path, metavar="REPO", nargs="?", const=ROOT,
        help="also compare with the pinned Git tree in REPO, or in this checkout when omitted",
    )
    args = parser.parse_args()
    errors = []
    try:
        files = read_ledger(
            "files.tsv", FILE_COLUMNS, 1,
            {"retained", "replaced", "retired", "unverified"}, FILE_IDS, errors,
        )
        tests = read_ledger(
            "tests.tsv", TEST_COLUMNS, 2,
            {"mapped", "retired", "unverified"}, TEST_IDS, errors,
        )
        for path in sorted({path for path, _ in tests} - {path for path, in files}):
            errors.append(f"Test file is missing from files.tsv: {path}")
        if args.baseline is not None:
            compare_git(args.baseline, files, errors)
    except (OSError, UnicodeError, csv.Error) as error:
        errors.append(str(error))

    if errors:
        for error in dict.fromkeys(errors):
            print(error, file=sys.stderr)
        return 1
    for label, entries in (("Baseline paths", files), ("Baseline test cases", tests)):
        counts = Counter(entry[0] for entry in entries.values())
        summary = ", ".join(f"{count} {status}" for status, count in sorted(counts.items()))
        print(f"{label}: {len(entries)} ({summary})")
    if args.baseline is not None:
        print(f"Git tree matched {BASELINE}")
    print("Ledger validation passed. Test execution is a separate check.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
