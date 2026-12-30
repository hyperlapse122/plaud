"""Exercise the public and commit checks through their command-line interfaces."""

from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile


SCRIPTS = Path(__file__).resolve().parent
CANARY = ("Canary", "Check", "Public")[::-1]
VALUE = "12-ab-34"
CREDENTIAL = "gh" + "p_" + "A1" * 18
PEM = ("-----BEGIN " + "OPENSSH PRIVATE KEY-----\n") + "A" * 80 + "\n-----END " + "OPENSSH PRIVATE KEY-----"
ELF = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00\xb7\x00" + bytes(44)
MACHO = bytes.fromhex("cffaedfe") + bytes(8) + b"\x06" + bytes(19)
CLASS = bytes.fromhex("cafebabe0000003d0001")
OBJECT = MACHO[:12] + b"\x01" + MACHO[13:]


def static_archive(name, contents):
    header = f"{name:<16}{0:<12}{0:<6}{0:<6}{644:<8}{len(contents):<10}`\n".encode()
    return b"!<arch>\n" + header + contents + (b"\n" if len(contents) % 2 else b"")


def run(script, *arguments, data=b"", cwd=None):
    if isinstance(data, str):
        data = data.encode()
    return subprocess.run(
        [sys.executable, "-B", str(SCRIPTS / script), *arguments],
        input=data, capture_output=True, cwd=cwd, env={**os.environ, "PUBLIC_CHECK_VALUES": VALUE},
    )


def check(*arguments, **kwargs):
    return run("public-check.py", *arguments, **kwargs)


def archive_bytes(entries):
    output = BytesIO()
    with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in entries.items():
            archive.writestr(name, data)
    return output.getvalue()


class PublicCheckTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)

    def outcome(self, result, code, expected=None):
        output = (result.stdout + result.stderr).decode()
        self.assertEqual(result.returncode, code, output)
        self.assertNotIn(VALUE, output)
        self.assertNotIn(CREDENTIAL, output)
        self.assertNotIn(" ".join(CANARY), output)
        self.assertNotIn(PEM, output)
        if expected:
            self.assertIn(expected, output)

    def git(self, *args):
        return subprocess.run(
            ["git", "-c", "user.name=Test", "-c", "user.email=test@example.com",
             "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", *args],
            capture_output=True, cwd=self.folder, check=True,
            env={**os.environ, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull},
        ).stdout.decode().strip()

    def test_text_and_hash_modes(self):
        cases = [
            ("Connect to the device.", 0, None),
            (" ".join(CANARY), 1, "blocked term"),
            ("const " + "".join(CANARY) + " = 1", 1, "blocked term"),
            ("\n".join(CANARY), 1, "blocked term"),
            (VALUE, 1, "blocked value"),
            (CREDENTIAL, 1, "credential"),
            (PEM, 1, "private key"),
        ]
        for index, (data, code, finding) in enumerate(cases):
            with self.subTest(case=index):
                self.outcome(check("--text", data=data), code, finding)
        expected = sha256(("plaud:" + " ".join(CANARY).lower()).encode()).hexdigest()
        result = check("--hash", data=" ".join(CANARY))
        self.assertEqual(result.returncode, 0)
        self.assertEqual(result.stdout.decode().strip(), expected)

    def test_index_and_history_use_all_paths_and_messages(self):
        self.git("init", "-q")
        source = self.folder / "source.txt"
        source.write_text("ordinary data")
        self.git("add", ".")
        self.git("commit", "-qm", "feat: add text")
        source.write_text(VALUE)
        self.outcome(check(cwd=self.folder), 0)
        self.outcome(check("--staged", cwd=self.folder), 0)

        # Both paths point to the same blob. Its second path has a prohibited file type.
        forbidden = self.folder / (CREDENTIAL + ".dfu")
        source.rename(forbidden)
        forbidden.write_text("ordinary data")
        self.git("add", "-A")
        self.outcome(check("--staged", cwd=self.folder), 1, "firmware is excluded")
        self.git("commit", "-qm", "feat: rename text", "-m", "\n".join(CANARY))
        forbidden.unlink()
        self.git("add", "-A")
        self.git("commit", "-qm", "fix: remove file")
        self.outcome(check(cwd=self.folder), 0)
        self.outcome(check("--history", cwd=self.folder), 1, "firmware is excluded")
        self.outcome(check("--history", cwd=self.folder), 1, "blocked term")

    def test_tar_packages(self):
        artifact = self.folder / "source.crate"
        for files, expected in (
            ({"package/src/lib.rs": b"pub fn run() {}"}, None),
            ({"package/update.bin": b"text"}, "blocked file type"),
            ({"package/blob": b"\0"}, "binary file without a review"),
            ({"package/.env.local": b"text"}, "local configuration file"),
            ({"package/signing.key": b"text"}, "blocked file type"),
            ({"package/firmware/update": b"text"}, "firmware is excluded"),
            ({"package/" + VALUE: b"text"}, "blocked value"),
            ({"package/../../outside.txt": b"text"}, "unsafe archive entry path"),
        ):
            with self.subTest(finding=expected):
                with tarfile.open(artifact, "w:gz") as package:
                    for name, data in files.items():
                        member = tarfile.TarInfo(name)
                        member.size = len(data)
                        package.addfile(member, BytesIO(data))
                self.outcome(check("--archive", str(artifact)), 1 if expected else 0, expected)

    def test_release_artifacts_keep_checking_their_members(self):
        fixture = {
            "android.aar": {
                "AndroidManifest.xml": b"<manifest />",
                "jni/arm64-v8a/libplaud_sdk.so": ELF,
                "jni/arm64-v8a/libplaud_testing.so": ELF,
                "classes.jar": archive_bytes({"dev/h82/Plaud.class": CLASS}),
            },
            "host.jar": {
                "darwin-aarch64/libplaud_host.dylib": MACHO,
                "linux-x86-64/libplaud_host.so": ELF,
                "META-INF/plaud.kotlin_module": bytes.fromhex("0000000100000002"),
                "dev/h82/Host.class": CLASS,
            },
            "swift.zip": {
                "PlaudFFI.xcframework/Info.plist": b"<plist />",
                "PlaudFFI.xcframework/ios-arm64/libplaud_sdk.a": static_archive("plaud.o", OBJECT),
            },
        }
        for name, files in fixture.items():
            with self.subTest(artifact=name):
                artifact = self.folder / name
                artifact.write_bytes(archive_bytes(files))
                self.outcome(check("--archive", str(artifact)), 0)
                artifact.write_bytes(archive_bytes({**files, "assets/recorder.fw": b"plain data"}))
                self.outcome(check("--archive", str(artifact)), 1, "firmware is excluded")
                artifact.write_bytes(archive_bytes({
                    **files, "nested.jar": archive_bytes({"assets/payload.ota": b"plain data"}),
                }))
                self.outcome(check("--archive", str(artifact)), 1, "firmware is excluded")

    def test_update_digest_requires_an_exact_match_even_without_a_filename(self):
        scanner = runpy.run_path(str(SCRIPTS / "public-check.py"))
        fixture = b"synthetic update for the digest check"
        scanner["OTA_SHA256"][len(fixture)] = sha256(fixture).hexdigest()
        self.assertTrue(scanner["firmware_content"](fixture))
        self.assertFalse(scanner["firmware_content"](fixture[:-1] + b"!"))
        self.assertFalse(scanner["firmware_content"](fixture[:-1]))

    def test_firmware_signature_is_checked_in_an_allowed_native_location(self):
        artifact = self.folder / "android.aar"
        suffix = bytes(8) + b"UFD\x10" + bytes(4)
        artifact.write_bytes(archive_bytes({"jni/arm64-v8a/libplaud_sdk.so": ELF + suffix}))
        self.outcome(check("--archive", str(artifact)), 1, "firmware is excluded")

    def test_allowed_native_binary_is_scanned_for_sensitive_text(self):
        artifact = self.folder / "android.aar"
        text = ("\x00".join(CANARY) + "\x00").encode()
        artifact.write_bytes(archive_bytes({"jni/arm64-v8a/libplaud_sdk.so": ELF + text}))
        self.outcome(check("--archive", str(artifact)), 1, "blocked term")
        artifact.write_bytes(archive_bytes({"jni/arm64-v8a/libplaud_sdk.so": ELF + CREDENTIAL.encode()}))
        self.outcome(check("--archive", str(artifact)), 1, "credential")

    def test_native_exceptions_require_the_expected_name_location_and_format(self):
        artifact = self.folder / "android.aar"
        for name, data in (
            ("assets/libplaud_sdk.so", ELF),
            ("jni/arm64-v8a/libfirmware.so", ELF),
            ("jni/arm64-v8a/libplaud_sdk.so", bytes(64)),
            ("jni/x86/libplaud_sdk.so", ELF),
        ):
            with self.subTest(location=name):
                artifact.write_bytes(archive_bytes({name: data}))
                self.outcome(check("--archive", str(artifact)), 1, "blocked file type")

    def test_static_library_cannot_contain_firmware_as_an_archive_member(self):
        artifact = self.folder / "swift.zip"
        artifact.write_bytes(archive_bytes({
            "PlaudFFI.xcframework/ios-arm64/libplaud_sdk.a": static_archive("update.dfu", OBJECT),
        }))
        self.outcome(check("--archive", str(artifact)), 1, "binary file without a review")

    def test_wrapper_requires_a_validated_digest(self):
        wrapper = self.folder / "gradle-wrapper.jar"
        wrapper.write_bytes(archive_bytes({"org/gradle/Wrapper.class": CLASS}))
        self.outcome(check("--archive", str(wrapper)), 1, "Gradle wrapper SHA-256 is not approved")

    def test_malformed_archives_fail_without_echoing_input(self):
        artifact = self.folder / (VALUE + ".zip")
        artifact.write_bytes(b"PK\x03\x04" + CREDENTIAL.encode())
        self.outcome(check("--archive", str(artifact)), 1, "archive could not be read completely")
        self.outcome(check("--" + VALUE), 2, "See --help for usage")


class CommitCheckTest(unittest.TestCase):
    def test_conventional_messages(self):
        accepted = (
            "fix: handle empty input",
            "feat(api): add a health endpoint",
            "feat(api)!: remove v1 routes\n\nBREAKING CHANGE: Migrate callers to v2.",
            "fix: handle errors\n\nDocument why the retry is safe.\n\nRefs: #7\nSigned-off-by: Test <test@example.com>",
        )
        rejected = (
            "Add a health endpoint",
            "feat(api: add a health endpoint",
            "Merge branch 'feature'",
            'Revert "feat(api): add a health endpoint"',
            "fixup! feat(api): add a health endpoint",
            "v1.2.3",
            "unknown: handle empty input",
            "fix: Handle empty input",
            "fix: handle empty input.",
            "fix: handle empty input ",
            "fix: " + "a" * 101,
            "fix: handle empty input\nBody without a blank line.",
            "fix: handle empty input\n\n" + "a" * 101,
            "fix: handle empty input\n\nBody\nRefs: #7",
        )
        for expected, messages in ((0, accepted), (1, rejected)):
            for message in messages:
                with self.subTest(message=message):
                    result = run("check-commits.py", data=message)
                    self.assertEqual(result.returncode, expected, result.stderr.decode())
                    self.assertNotIn(message.encode(), result.stderr)


if __name__ == "__main__":
    unittest.main()
