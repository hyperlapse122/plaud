#!/usr/bin/env python3
"""Run a quickstart page in an empty directory and check its expected output.

A marker on the line before a code fence gives the block a role:
  <!-- file: relative/path -->  write the block to this path
  <!-- run -->                  execute the block
  <!-- output -->               expect each line of the block in the output
All blocks share one shell, in document order. Unmarked blocks are ignored.
"""

import argparse
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
LANGUAGES = ("kotlin", "swift", "rust")
MARKER = re.compile(r"\s*<!--\s*(.*?)\s*(?:-->\s*)?")
FENCE = re.compile(r"(\s*)(`{3,}|~{3,})")


def read_blocks(text):
    """Return a (role, path, contents) tuple for each marked block."""
    blocks = []
    marker = None
    lines = iter(enumerate(text.splitlines(), 1))
    for number, line in lines:
        fence = FENCE.match(line)
        if marker and not fence:
            sys.exit(f"Line {number - 1}: no code fence follows the marker {marker[0]!r}.")
        if fence:
            indent, ticks = fence.groups()
            contents = []
            for _, line in lines:
                if re.fullmatch(rf"\s*{ticks[0]}{{{len(ticks)},}}\s*", line):
                    break
                contents.append(line[len(indent):] if line.startswith(indent) else line)
            else:
                sys.exit(f"Line {number}: the code fence is not closed.")
            if marker:
                blocks.append((*marker, "".join(line + "\n" for line in contents)))
            marker = None
        elif comment := MARKER.fullmatch(line):
            role, separator, path = comment[1].partition(":")
            path = path.strip()
            if role not in ("file", "run", "output") or (role == "file") != bool(separator):
                sys.exit(f"Line {number}: unknown marker {comment[1]!r}.")
            if role == "file" and (not path or Path(path).is_absolute() or ".." in Path(path).parts):
                sys.exit(f"Line {number}: {path!r} is not a relative path inside the current directory.")
            marker = (role, path)
    if marker:
        sys.exit(f"No code fence follows the marker {marker[0]!r}.")
    return blocks


def run(blocks, expected, work):
    # Copy file contents from here, so that no block can end a heredoc early.
    sources = work / "blocks"
    project = work / "project"
    sources.mkdir()
    project.mkdir()
    script = ""
    for index, (role, path, contents) in enumerate(blocks):
        if role == "run":
            script += contents
        elif role == "file":
            source = sources / str(index)
            source.write_text(contents, encoding="utf-8")
            parent = shlex.quote(str(Path(path).parent))
            script += f"mkdir -p -- {parent}\ncp -- {shlex.quote(str(source))} {shlex.quote(path)}\n"
    session = sources / "session.sh"
    session.write_text(script, encoding="utf-8")
    missing = expected
    # Bash reads the script from a file and stdin is empty, because adb shell consumes stdin.
    with subprocess.Popen(["bash", "-euo", "pipefail", str(session)], cwd=project, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, encoding="utf-8", errors="replace") as shell:
        for line in shell.stdout:
            print(line, end="", flush=True)
            missing = [text for text in missing if text not in line]
    if shell.returncode:
        sys.exit(f"The quickstart failed with exit code {shell.returncode}.")
    if missing:
        sys.exit("Missing from the output:\n" + "\n".join(missing))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("page", metavar="LANGUAGE", help="kotlin, swift, rust, or the path of a page")
    name = parser.parse_args().page
    page = ROOT / f"docs/quickstart/{name}.md" if name in LANGUAGES else Path(name)
    if not page.is_file():
        parser.error(f"{page} does not exist")
    blocks = read_blocks(page.read_text(encoding="utf-8"))
    expected = [line.rstrip() for role, _, contents in blocks if role == "output"
                for line in contents.splitlines() if line.strip()]
    if not expected or not any(role == "run" for role, _, _ in blocks):
        sys.exit(f"{page} needs a run block and an output block.")
    work = Path(tempfile.mkdtemp(prefix="plaud-quickstart-"))
    try:
        run(blocks, expected, work)
    finally:
        # A Gradle daemon can still write here, so leftover files are not an error.
        shutil.rmtree(work, ignore_errors=True)
    print(f"{page.name} works as written.")


if __name__ == "__main__":
    main()
