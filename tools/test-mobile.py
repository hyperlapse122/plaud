#!/usr/bin/env python3
"""Run native project tests against a fresh, loopback-only Note Pro model.

With --firmware, run only the session of an owner against the application of a
local V67585 file. Put the account, the response key and the serial number of
the recorder in files, and set PLAUD_EMAIL_FILE, PLAUD_PASSWORD_FILE,
PLAUD_RESPONSE_KEY_FILE and PLAUD_SERIAL_FILE to their paths.
"""

import argparse
import json
import os
from pathlib import Path
import re
import selectors
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
OWNER = {"email": "PLAUD_EMAIL_FILE", "password": "PLAUD_PASSWORD_FILE", "key": "PLAUD_RESPONSE_KEY_FILE"}
# Android tests can read this folder of the emulator.
DEVICE_FOLDER = "/data/local/tmp/plaud-owner"


def secret(variable):
    path = os.environ.get(variable)
    if not path or not Path(path).is_file():
        sys.exit(f"Set {variable} to the path of a file.")
    return Path(path).read_text().strip()


def run(command, env, private):
    with subprocess.Popen(command, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, errors="replace") as test:
        for line in test.stdout:
            for value in private:
                line = line.replace(value, "[redacted]")
            print(line, end="", flush=True)
        if test.wait():
            sys.exit("The mobile test runner returned a failure.")


def android_owner(gradle, env, private):
    adb = shutil.which("adb") or sys.exit("adb is not on PATH.")
    shell = [adb, "-s", env["ANDROID_SERIAL"], "shell"]
    prefix = "ORG_GRADLE_PROJECT_android.testInstrumentationRunnerArguments."
    env[prefix + "ownerFiles"] = DEVICE_FOLDER
    env[prefix + "class"] = "dev.h82.plaud.example.FirmwareOwnerTest"
    try:
        subprocess.run(shell + [f"mkdir -p {DEVICE_FOLDER}"], env=env, check=True)
        for name, variable in OWNER.items():
            subprocess.run(shell + [f"cat > {DEVICE_FOLDER}/{name} && chmod 644 {DEVICE_FOLDER}/{name}"],
                           env=env, check=True, input=secret(variable), text=True)
        run(gradle + ["android", ":app:connectedDebugAndroidTest"], env, private)
    finally:
        subprocess.run(shell + [f"rm -rf {DEVICE_FOLDER}"], env=env, check=False)


def suite(platform, device, model, private=()):
    env = os.environ.copy()
    token = model["token"]
    url = model["url"]
    owner = bool(private)
    private = [token, *private]
    if platform == "android":
        if not re.fullmatch("emulator-[0-9]+", device):
            sys.exit("Choose an Android emulator serial.")
        env["ANDROID_SERIAL"] = device
        prefix = "ORG_GRADLE_PROJECT_android.testInstrumentationRunnerArguments."
        env[prefix + "gattUrl"] = url.replace("127.0.0.1", "10.0.2.2")
        env[prefix + "gattToken"] = token
        gradle = ["android/gradlew", "-Pandroid.injected.device.serial=" + device, "-p"]
        if owner:
            android_owner(gradle, env, private)
            return
        run(gradle + ["android", ":testing:connectedDebugAndroidTest", ":app:connectedDebugAndroidTest"], env, private)
        run(gradle + ["android/consumer", "connectedDebugAndroidTest"], env, private)
    else:
        if not re.fullmatch("[0-9a-fA-F-]{36}", device):
            sys.exit("Choose an iOS Simulator UDID.")
        env.update(TEST_RUNNER_PLAUD_TEST_GATT_URL=url, TEST_RUNNER_PLAUD_TEST_TOKEN=token)
        only = []
        if owner:
            # A simulator reads the files of the Mac.
            env.update({"TEST_RUNNER_" + variable: str(Path(env[variable]).resolve()) for variable in OWNER.values()})
            only = ["-only-testing:PlaudExampleTests/FirmwareOwnerTests"]
        location = env.get("SIMLOCK_IOS_DEVICE_SET")
        simulator_set = ["-DVTSimulatorSetLocation=" + location] if location else []
        run(["xcodebuild", *simulator_set, "-project", "apple/Example/PlaudExample.xcodeproj",
             "-scheme", "PlaudExample", "-destination", f"platform=iOS Simulator,id={device}",
             "-destination-timeout", "15", "-derivedDataPath", str(ROOT / "target/DerivedData"),
             "-parallel-testing-enabled", "NO", *only, "test"], env, private)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("platform", choices=("android", "ios"))
    parser.add_argument("device", help="Android emulator serial or iOS Simulator UDID")
    parser.add_argument("--recordings", default="3,8", help="Comma-separated durations in seconds for the host model")
    parser.add_argument("--firmware", type=Path, help="Local V67585 file. Runs only the session of an owner")
    args = parser.parse_args()
    binary = ROOT / "target/debug/plaud"
    if not binary.is_file():
        sys.exit("Run cargo build --locked -p plaud-emulator first.")
    command, private, limit = [binary, "serve", "--port", "0", "--recordings", args.recordings], [], 10
    if args.firmware:
        serial = secret("PLAUD_SERIAL_FILE")
        private = [serial, serial.lower(), *(secret(variable) for variable in OWNER.values())]
        command, limit = [binary, "firmware", "--file", args.firmware, "--serial", serial, "--port", "0"], 200
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True) as server:
        try:
            with selectors.DefaultSelector() as ready:
                ready.register(server.stdout, selectors.EVENT_READ)
                if not ready.select(timeout=limit):
                    sys.exit("The test server did not report a listening address.")
            line = server.stdout.readline()
            if not line:
                sys.exit("The test server stopped before accepting connections.")
            suite(args.platform, args.device, json.loads(line), private)
        finally:
            server.terminate()
            try:
                server.wait(timeout=5)
            except subprocess.TimeoutExpired:
                server.kill()


if __name__ == "__main__":
    main()
