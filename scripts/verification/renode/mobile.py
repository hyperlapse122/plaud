#!/usr/bin/env python3
"""Run one opt-in mobile test against the synthetic guest's private endpoint."""

import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]


def main():
    env = os.environ.copy()
    ios = env.get("PLAUD_RENODE_IOS")
    android = env.get("PLAUD_RENODE_ANDROID")
    url = input()
    token = input()
    challenge = input()
    if ios and not android and re.fullmatch(r"[a-fA-F0-9-]{36}", ios):
        env.update(TEST_RUNNER_PLAUD_RENODE_URL=url, TEST_RUNNER_PLAUD_RENODE_TOKEN=token,
                   TEST_RUNNER_PLAUD_RENODE_CHALLENGE=challenge)
        location = env.get("SIMLOCK_IOS_DEVICE_SET")
        extra = ["-DVTSimulatorSetLocation=" + location] if location else []
        command = [
            "xcodebuild", *extra, "-project", "apple/Example/PlaudExample.xcodeproj",
            "-scheme", "PlaudExample", "-destination", f"platform=iOS Simulator,id={ios}",
            "-destination-timeout", "20", "-derivedDataPath", str(ROOT / "target/DerivedData"),
            "-parallel-testing-enabled", "NO",
            "-only-testing:PlaudExampleTests/BridgeAndPlaybackTests/testRenodeGuestUART",
            "test-without-building",
        ]
    elif android and not ios and re.fullmatch(r"emulator-[0-9]+", android):
        env["ANDROID_SERIAL"] = android
        prefix = "ORG_GRADLE_PROJECT_android.testInstrumentationRunnerArguments."
        env[prefix + "class"] = "dev.h82.plaud.testing.RecorderIntegrationTest#renodeGuestUART"
        env[prefix + "renodeUrl"] = url.replace("127.0.0.1", "10.0.2.2")
        env[prefix + "renodeToken"] = token
        env[prefix + "renodeChallenge"] = challenge
        command = ["android/gradlew", "-p", "android", "-Pandroid.injected.device.serial=" + android,
                   ":testing:connectedDebugAndroidTest"]
    else:
        sys.exit("Set either PLAUD_RENODE_IOS or PLAUD_RENODE_ANDROID to a simulator or emulator ID.")

    with subprocess.Popen(command, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, errors="replace") as runner:
        for line in runner.stdout:
            print(line.replace(token, "[redacted]"), end="", flush=True)
        sys.exit(runner.wait())


if __name__ == "__main__":
    main()
