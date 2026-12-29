#!/usr/bin/env python3
"""Run native project tests against a fresh, loopback-only Note Pro model."""

import argparse
import json
import os
from pathlib import Path
import re
import selectors
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def run(command, env, token):
    with subprocess.Popen(command, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, errors="replace") as test:
        for line in test.stdout:
            print(line.replace(token, "[redacted]"), end="", flush=True)
        if test.wait():
            sys.exit("The mobile test runner returned a failure.")


def suite(platform, device, model):
    env = os.environ.copy()
    token = model["token"]
    url = model["url"]
    if platform == "android":
        if not re.fullmatch("emulator-[0-9]+", device):
            sys.exit("Choose an Android emulator serial.")
        env["ANDROID_SERIAL"] = device
        prefix = "ORG_GRADLE_PROJECT_android.testInstrumentationRunnerArguments."
        env[prefix + "gattUrl"] = url.replace("127.0.0.1", "10.0.2.2")
        env[prefix + "gattToken"] = token
        gradle = ["android/gradlew", "-Pandroid.injected.device.serial=" + device, "-p"]
        run(gradle + ["android", ":testing:connectedDebugAndroidTest", ":app:connectedDebugAndroidTest"], env, token)
        run(gradle + ["android/consumer", "connectedDebugAndroidTest"], env, token)
    else:
        if not re.fullmatch("[0-9a-fA-F-]{36}", device):
            sys.exit("Choose an iOS Simulator UDID.")
        env.update(TEST_RUNNER_PLAUD_TEST_GATT_URL=url, TEST_RUNNER_PLAUD_TEST_TOKEN=token)
        location = env.get("SIMLOCK_IOS_DEVICE_SET")
        simulator_set = ["-DVTSimulatorSetLocation=" + location] if location else []
        run(["xcodebuild", *simulator_set, "-project", "apple/Example/PlaudExample.xcodeproj",
             "-scheme", "PlaudExample", "-destination", f"platform=iOS Simulator,id={device}",
             "-destination-timeout", "15", "-derivedDataPath", str(ROOT / "target/DerivedData"),
             "-parallel-testing-enabled", "NO", "test"], env, token)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=("android", "ios"))
    parser.add_argument("device", help="Android emulator serial or iOS Simulator UDID")
    parser.add_argument("--recordings", default="3,8", help="Comma-separated durations in seconds for the host model")
    args = parser.parse_args()
    binary = ROOT / "target/debug/plaud"
    if not binary.is_file():
        sys.exit("Run cargo build --locked -p plaud-emulator first.")
    with subprocess.Popen([binary, "serve", "--port", "0", "--recordings", args.recordings], stdout=subprocess.PIPE, text=True) as server:
        try:
            with selectors.DefaultSelector() as ready:
                ready.register(server.stdout, selectors.EVENT_READ)
                if not ready.select(timeout=10):
                    sys.exit("The test server did not report a listening address.")
            line = server.stdout.readline()
            if not line:
                sys.exit("The test server stopped before accepting connections.")
            suite(args.platform, args.device, json.loads(line))
        finally:
            server.terminate()
            try:
                server.wait(timeout=5)
            except subprocess.TimeoutExpired:
                server.kill()


if __name__ == "__main__":
    main()
