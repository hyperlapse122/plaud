#!/usr/bin/env python3
"""Validate Conventional Commit messages for pull requests and CI."""

import argparse
import os
import re
import subprocess
import sys
import unicodedata


TYPES = {"build", "chore", "ci", "docs", "feat", "fix", "perf", "refactor", "revert", "style", "test"}
HEADER = re.compile(r"([a-z]+)(?:\(([^()\r\n]+)\))?!?: (\S.*)")
FOOTER = re.compile(r"(?:\*\s+)?BREAKING[ -]CHANGE:|[\w-]+(?::\s+|\s+#).+", re.I | re.ASCII)
QUOTED = re.compile(r"""`[^`]*`|"[^"]*"|(?<!\w)'[^']*'(?!\w)""")
LONG_LINE_EXCEPTION = re.compile(r"\bhttps?://\S+|^[\w-]+:\s.*<[^<>\s@]+@[^<>\s@]+>\s*$")


class ArgumentParser(argparse.ArgumentParser):
    def error(self, message):
        super().error("Invalid arguments. See --help for usage.")


def utf16_length(text):
    return len(text.encode("utf-16-le")) // 2


def violations(message):
    lines = message.splitlines()
    header = lines[0] if lines else ""
    match = HEADER.fullmatch(header)
    if not match or match[1] not in TYPES or (match[2] is not None and not match[2].strip()):
        yield "Use a conventional type and a subject. Example: fix(api): handle empty input"
        return
    if header != header.strip():
        yield "Remove whitespace at the end of the header."
    if utf16_length(header) > 100:
        yield "Keep the header within 100 characters."
    if match[3].rstrip().endswith("."):
        yield "Remove the period at the end of the subject."
    subject = match[3].lstrip()
    start = unicodedata.category(subject[0])
    if start in {"Lu", "Ll", "Lt"}:
        unquoted = QUOTED.sub("", subject).strip()
        if not unquoted or unicodedata.category(unquoted[0]) in {"Lu", "Lt"}:
            yield "Start the subject in lowercase."
    footer = next((index for index, line in enumerate(lines[1:], 1) if FOOTER.match(line)), None)
    if (len(lines) > 1 and lines[1]) or (footer is not None and lines[footer - 1]):
        yield "Separate the header, body, and footers with a blank line."
    if any(utf16_length(line) > 100 and not LONG_LINE_EXCEPTION.search(line) for line in lines[1:]):
        yield "Keep body and footer lines within 100 characters."


def git(*args):
    return subprocess.run(
        ["git", "--no-replace-objects", *args], check=True,
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        env={**os.environ, "GIT_NO_LAZY_FETCH": "1", "GIT_OPTIONAL_LOCKS": "0"},
    ).stdout.decode("utf-8", errors="replace")


def messages(revisions):
    if not revisions:
        yield "Standard input", sys.stdin.read()
        return
    base, head = (
        git("rev-parse", "--verify", "--end-of-options", f"{ref}^{{commit}}").strip()
        for ref in revisions
    )
    for commit in git("rev-list", f"{base}..{head}").splitlines():
        yield f"Commit {commit}", git("show", "-s", "--format=%B", commit)


def main():
    parser = ArgumentParser(
        description="Check a Conventional Commit message from standard input or check a Git range.",
        allow_abbrev=False,
    )
    parser.add_argument("--range", nargs=2, metavar=("BASE", "HEAD"),
                        help="check every commit in BASE..HEAD")
    args = parser.parse_args()
    failed = False
    try:
        for label, message in messages(args.range):
            for violation in violations(message):
                print(f"{label}: {violation}", file=sys.stderr)
                failed = True
    except (OSError, subprocess.CalledProcessError):
        print("Git could not read the commit range. Check that both revisions are available.", file=sys.stderr)
        return 2
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
