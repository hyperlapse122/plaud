#!/usr/bin/env python3
"""Publish the checked Android Maven release to GitHub Packages."""

import argparse
from base64 import b64encode
from hashlib import sha256
import os
from pathlib import Path
import re
import sys
from urllib.error import HTTPError
from urllib.parse import quote
from urllib.request import Request, urlopen


ROOT = Path(__file__).resolve().parents[1]
MAVEN = ROOT / "android/build/maven"
REGISTRY = "https://maven.pkg.github.com/hyperlapse122/plaud"
PACKAGES = (("plaud", "aar"), ("plaud-testing", "aar"), ("plaud-host-testing", "jar"))


def workspace_version():
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    workspace = manifest.partition("[workspace.package]")[2].split("\n[", 1)[0]
    match = re.search(r'^version\s*=\s*"([^"]+)"', workspace, re.MULTILINE)
    if match is None:
        raise ValueError("Cargo workspace version is missing.")
    return match[1]


def release_files(version):
    if not re.fullmatch(r"[0-9][0-9A-Za-z.+-]*", version) or version.endswith("-SNAPSHOT"):
        raise ValueError(f"Expected a Maven release version, got {version!r}.")
    # Fixed-version consumers resolve these files directly, without the local version index.
    files = []
    for artifact, extension in PACKAGES:
        directory = Path("dev/h82/plaud") / artifact / version
        for suffix in (f".{extension}", ".pom", "-sources.jar", ".module"):
            relative = directory / f"{artifact}-{version}{suffix}"
            path = MAVEN / relative
            if not path.is_file() or path.is_symlink():
                raise ValueError(f"Missing checked Maven file {relative} in {MAVEN}.")
            files.append(relative)
    return files


def request(method, relative, authorization, data=None):
    url = f"{REGISTRY}/{quote(relative.as_posix())}"
    req = Request(url, data=data, method=method)
    req.add_unredirected_header("Authorization", authorization)
    if data is not None:
        req.add_header("Content-Type", "application/octet-stream")
    return urlopen(req, timeout=60)


def digest(stream):
    checksum = sha256()
    for chunk in iter(lambda: stream.read(1024 * 1024), b""):
        checksum.update(chunk)
    return checksum.digest()


def already_published(relative, authorization):
    try:
        with request("GET", relative, authorization) as remote:
            remote_digest = digest(remote)
    except HTTPError as error:
        error.close()
        if error.code == 404:
            return False
        raise RuntimeError(f"Could not read {relative} from GitHub Packages (HTTP {error.code}).") from error

    with (MAVEN / relative).open("rb") as local:
        if digest(local) != remote_digest:
            raise RuntimeError(f"GitHub Packages already has different content for {relative}.")
    return True


def publish(relative, authorization):
    try:
        with request("PUT", relative, authorization, (MAVEN / relative).read_bytes()):
            print(f"Uploaded {relative}", flush=True)
    except HTTPError as error:
        error.close()
        if error.code == 409 and already_published(relative, authorization):
            print(f"Already published {relative}", flush=True)
            return
        raise RuntimeError(f"Could not upload {relative} to GitHub Packages (HTTP {error.code}).") from error


def main():
    argparse.ArgumentParser(description=__doc__, epilog="Set GITHUB_ACTOR and GITHUB_TOKEN before running.").parse_args()
    actor = os.environ.get("GITHUB_ACTOR")
    token = os.environ.get("GITHUB_TOKEN")
    if not actor or not token:
        sys.exit("Set GITHUB_ACTOR and GITHUB_TOKEN with write access to GitHub Packages.")
    authorization = "Basic " + b64encode(f"{actor}:{token}".encode()).decode("ascii")

    try:
        version = workspace_version()
        files = release_files(version)
        print(f"Checking Maven release {version} at {REGISTRY}", flush=True)
        missing = []
        for relative in files:
            if already_published(relative, authorization):
                print(f"Already published {relative}", flush=True)
            else:
                missing.append(relative)
        for relative in missing:
            publish(relative, authorization)
    except (OSError, ValueError, RuntimeError) as error:
        sys.exit(str(error))


if __name__ == "__main__":
    main()
