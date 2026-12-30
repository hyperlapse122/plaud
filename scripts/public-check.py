#!/usr/bin/env python3
"""Check content before publishing source or release artifacts."""

import argparse
from functools import lru_cache
from hashlib import sha256
from io import BytesIO
import json
import lzma
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import sys
import tarfile
import unicodedata
import zipfile
import zlib


BLOCKED_FILES = set("""
.a .aab .apk .apks .bin .der .dex .dll .dylib .elf .exe .hex .img .ipa .jks
.key .keystore .mobileprovision .ogg .opus .p12 .pcap .pcapng .pem .pfx .pklg .plaud .so .wav .xapk
""".split())
FIRMWARE_FILES = set(".dfu .fw .ihex .mot .ota .rom .s19 .s28 .s37 .srec .uf2".split())
ZIP_TYPES = {".aar", ".jar", ".zip"}
TAR_TYPES = {".crate", ".tar", ".tgz", ".gz", ".bz2", ".xz"}
ZIP_MAGIC = (b"PK\x03\x04", b"PK\x05\x06")
MACHO_ORDERS = {
    b"\xfe\xed\xfa\xce": "big", b"\xce\xfa\xed\xfe": "little",
    b"\xfe\xed\xfa\xcf": "big", b"\xcf\xfa\xed\xfe": "little",
}
FAT_MACHO = {
    b"\xca\xfe\xba\xbe": ("big", 20), b"\xbe\xba\xfe\xca": ("little", 20),
    b"\xca\xfe\xba\xbf": ("big", 32), b"\xbf\xba\xfe\xca": ("little", 32),
}
PRIVATE_KEY = re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\sA-Za-z0-9+/=\\]{64,}-----END")
SECRET = re.compile(
    r"(?:AKIA|ASIA)[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{36,}|github_pat_\w{40,}"
    r"|xox[baprs]-[A-Za-z0-9-]{20,}|AIza[\w-]{35}|eyJ[\w-]{10,}\.eyJ[\w-]{10,}\.",
    re.ASCII,
)
WORD = re.compile(r"[^\W_]+")
CAMEL = re.compile(r"([a-z0-9])(?=[A-Z])")
ANDROID_ELF = {"arm64-v8a": (2, 183), "armeabi-v7a": (1, 40), "x86_64": (2, 62), "x86": (1, 3)}
ANDROID_NATIVE = re.compile(r"jni/(arm64-v8a|armeabi-v7a|x86_64|x86)/libplaud_(?:sdk|testing)\.so")
HOST_NATIVE = re.compile(
    r"(?:natives/)?(?:(linux|darwin)(?:[-/](?:aarch64|arm64|x86-64|x86_64|amd64|x86)))"
    r"/(libplaud_host\.so|libplaud_host\.dylib)"
)


class CheckError(Exception):
    pass


class ArgumentParser(argparse.ArgumentParser):
    def error(self, message):
        super().error("Invalid arguments. See --help for usage.")


def digest(data):
    return sha256(data).hexdigest()


def words_of(text):
    return WORD.findall(text.lower())


def term_hash(term):
    return digest(("plaud:" + (" ".join(words_of(term)) or term)).encode())


def term_variants(word):
    if unicodedata.name(word[0], "").startswith("HANGUL "):
        return (word[:length] for length in range(min(2, len(word)), len(word) + 1))
    return (word,)


def git(*args, input_data=None, **kwargs):
    return subprocess.run(
        ["git", "--no-replace-objects", *args],
        input=input_data,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        env={**os.environ, "GIT_NO_LAZY_FETCH": "1", "GIT_OPTIONAL_LOCKS": "0"},
        check=True,
        **kwargs,
    ).stdout


def index_entries(staged):
    changed = None
    if staged:
        changed = set(git("diff", "--cached", "--name-only", "--diff-filter=ACMRTU", "-z").split(b"\0"))
    for entry in git("ls-files", "--stage", "-z").split(b"\0"):
        if not entry:
            continue
        metadata, path = entry.split(b"\t", 1)
        if changed is not None and path not in changed:
            continue
        mode, oid, stage = metadata.split()
        if stage != b"0":
            raise CheckError("Resolve unmerged index entries before checking public content.")
        yield path, oid, mode


def history_entries():
    seen = set()
    for commit in git("rev-list", "--all").splitlines():
        for entry in git("ls-tree", "-r", "-z", commit.decode()).split(b"\0"):
            if not entry:
                continue
            metadata, path = entry.split(b"\t", 1)
            mode, _, oid = metadata.split()
            item = path, oid, mode
            # The same blob can have a different publishing policy under another path.
            if item not in seen:
                seen.add(item)
                yield item
    for oid in git("rev-list", "--objects", "--all", "--no-object-names").splitlines():
        yield b"", oid, b""


def git_items(entries):
    paths_by_id = {}
    for path, oid, mode in entries:
        if mode == b"160000":
            yield os.fsdecode(path), b"", oid, "submodule"
            continue
        paths_by_id.setdefault(oid, []).append(path)

    with subprocess.Popen(
        ["git", "--no-replace-objects", "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        env={**os.environ, "GIT_NO_LAZY_FETCH": "1", "GIT_OPTIONAL_LOCKS": "0"},
    ) as process:
        try:
            for oid, paths in paths_by_id.items():
                process.stdin.write(oid + b"\n")
                process.stdin.flush()
                header = process.stdout.readline().split()
                if len(header) != 3 or header[0] != oid:
                    raise CheckError("Git object data is unavailable. Check that the clone is complete.")
                _, kind, size = header
                data = process.stdout.read(int(size))
                if process.stdout.read(1) != b"\n":
                    raise CheckError("Git object data ended unexpectedly.")
                if kind == b"tree":
                    continue
                for path in paths:
                    if kind == b"blob" and not path and len(paths) > 1:
                        continue
                    yield os.fsdecode(path), data, oid, kind.decode()
        finally:
            process.stdin.close()
        if process.wait() != 0:
            raise CheckError("Git could not read the selected objects.")


def firmware_path(path):
    return (
        path.suffix in FIRMWARE_FILES
        or any(part in {"firmware", "firmwares"} for part in path.parts)
    )


# Known Note Pro update packages must also be rejected under unrelated names.
OTA_SHA256 = {
    7_632_016: "493afef5c7efe30fefd26c686e4537493ec652001eb8174e8082cf3aceb23a2e",
    7_641_888: "3edbafceb83f395bd202a13530b3ebbac2f41da7b03b58db1ac6377a01a6569c",
}


def firmware_content(data):
    return (
        (len(data) in OTA_SHA256 and sha256(data).hexdigest() == OTA_SHA256[len(data)])
        or data[:8] == bytes.fromhex("5546320a57515d9e")  # UF2
        or (len(data) >= 16 and data[-8:-5] == b"UFD" and data[-5] >= 16)  # DFU suffix
    )


def macho_file_type(data, kind):
    order = MACHO_ORDERS.get(bytes(data[:4]))
    return order is not None and len(data) >= 28 and int.from_bytes(data[12:16], order) == kind


def macho_slices(data):
    data = memoryview(data)
    fat = FAT_MACHO.get(bytes(data[:4]))
    if fat is None:
        return [data]
    order, entry_size = fat
    count = int.from_bytes(data[4:8], order)
    header_end = 8 + count * entry_size
    if not 1 <= count <= 16 or header_end > len(data):
        return []
    value_size = 4 if entry_size == 20 else 8
    slices = []
    for entry in range(8, header_end, entry_size):
        start = int.from_bytes(data[entry + 8:entry + 8 + value_size], order)
        size = int.from_bytes(data[entry + 8 + value_size:entry + 8 + value_size * 2], order)
        if start < header_end or not size or start + size > len(data):
            return []
        slices.append(data[start:start + size])
    return slices


def apple_static_library(data):
    slices = macho_slices(data)
    return bool(slices) and all(apple_object_archive(member) for member in slices)


def apple_object_archive(data):
    if data[:8] != b"!<arch>\n":
        return False
    offset = 8
    has_object = False
    while offset < len(data):
        header = data[offset:offset + 60]
        if len(header) != 60 or header[58:60] != b"`\n":
            return False
        size_field = bytes(header[48:58]).strip()
        if not size_field.isdigit():
            return False
        size = int(size_field)
        start = offset + 60
        if start + size > len(data):
            return False
        name = bytes(header[:16]).rstrip()
        member = data[start:start + size]
        if name.startswith(b"#1/"):
            length = name[3:]
            if not length.isdigit() or int(length) > len(member):
                return False
            name = bytes(member[:int(length)]).rstrip(b"\0")
            member = member[int(length):]
        if name not in {b"/", b"//", b"/SYM64/", b"__.SYMDEF", b"__.SYMDEF SORTED",
                        b"__.SYMDEF_64", b"__.SYMDEF_64 SORTED"}:
            path = PurePosixPath(os.fsdecode(name).lower())
            if not macho_file_type(member, 1) or firmware_path(path) or firmware_content(member):
                return False
            has_object = True
        offset = start + size + size % 2
    return has_object and offset == len(data)


def native_format(name, data):
    if name.endswith(".so"):
        return (
            data.startswith(b"\x7fELF") and len(data) >= 52
            and data[4] in (1, 2) and data[5:7] == b"\x01\x01"
            and data[16:18] == b"\x03\x00"
        )
    slices = macho_slices(data)
    return bool(slices) and all(macho_file_type(member, 6) for member in slices)


def release_binary(path, data, package):
    lower = path.lower()
    name = PurePosixPath(lower).name
    if package == ".aar":
        android = ANDROID_NATIVE.fullmatch(lower)
        if android and native_format(name, data):
            return (data[4], int.from_bytes(data[18:20], "little")) == ANDROID_ELF[android[1]]
    if package == ".jar":
        if name.endswith(".class") and len(data) >= 10 and data[:4] == b"\xca\xfe\xba\xbe":
            return int.from_bytes(data[6:8], "big") >= 45 and data[8:10] != b"\0\0"
        if re.fullmatch(r"meta-inf/[\w.-]+\.kotlin_module", lower):
            version_count = int.from_bytes(data[:4], "big")
            return 1 <= version_count <= 4 and len(data) >= 4 * (version_count + 1)
        host = HOST_NATIVE.fullmatch(lower)
        if host and {"linux": ".so", "darwin": ".dylib"}[host[1]] == PurePosixPath(name).suffix:
            return native_format(name, data)
    if package in {".zip", ".tar"}:
        parts = PurePosixPath(lower).parts
        if any(part.endswith(".xcframework") for part in parts[:-2]):
            if name in {"libplaud_sdk.a", "libplaud_testing.a", "libplaud_host.a"} and len(data) >= 8:
                return apple_static_library(data)
            if parts[-2] == name + ".framework":
                return native_format(name, data) or apple_static_library(data)
            if name == "libplaud_sdk.dylib":
                return native_format(name, data)
    return False


def archive_type(path, data):
    extension = PurePosixPath(path).suffix.lower()
    if extension in ZIP_TYPES:
        return extension
    if extension in TAR_TYPES or data.startswith((b"\x1f\x8b", b"BZh", b"\xfd7zXZ\x00")):
        return ".tar"
    if data.startswith(ZIP_MAGIC):
        return ".zip"
    if data[257:262] == b"ustar":
        return ".tar"
    return None


def is_binary(data):
    if b"\0" in data:
        return True
    try:
        data.decode("utf-8")
    except UnicodeDecodeError:
        return True
    return False


def safe_member(path):
    return not (
        path.startswith("/") or "\\" in path or "\0" in path or re.match(r"^[a-zA-Z]:", path)
        or ".." in path.split("/")
    )


class PublicCheck:
    def __init__(self, rules):
        self.allowed_binaries = set(rules["allowedBinaries"])
        self.allowed_keys = set(rules["allowedKeys"])
        self.wrapper_hashes = {rules["gradleWrapperSha256"]}
        self.blocked_terms = set(rules["blockedTerms"])
        self.blocked_values = [
            value.strip() for value in os.environ.get("PUBLIC_CHECK_VALUES", "").split("\n") if value.strip()
        ]
        self.items = 0
        self.problems = 0

    @lru_cache(maxsize=100_000)
    def is_blocked(self, term):
        return digest(("plaud:" + term).encode()) in self.blocked_terms

    def blocked_term(self, text):
        for version in dict.fromkeys((text, CAMEL.sub(r"\1 ", text))):
            previous = earlier = None
            for match in WORD.finditer(version.lower()):
                word = match.group()
                for variant in term_variants(word):
                    if earlier is not None and self.is_blocked(earlier + " " + previous + " " + variant):
                        return True
                    if previous is not None and self.is_blocked(previous + " " + variant):
                        return True
                    if self.is_blocked(variant):
                        return True
                earlier, previous = previous, word
        return False

    def sensitive(self, path, text):
        combined = f"{path}\n{text}"
        findings = []
        if any(digest(re.sub(r"\s", "", key).encode()) not in self.allowed_keys for key in PRIVATE_KEY.findall(combined)):
            findings.append("private key")
        if SECRET.search(combined):
            findings.append("credential")
        if any(value in combined for value in self.blocked_values):
            findings.append("blocked value")
        if self.blocked_term(combined):
            findings.append("blocked term")
        return findings

    def report(self, label, problems):
        for problem in problems:
            print(f"{label}: {problem}", file=sys.stderr)
            self.problems += 1

    def inspect(self, path, data, label, *, package=None, depth=0, special=None, release=False):
        self.items += 1
        normalized = PurePosixPath(path.lower())
        archive = None if special else archive_type(path, data)
        findings = self.sensitive(path, "" if archive else data.decode("utf-8", errors="replace"))
        wrapped = normalized.name == "gradle-wrapper.jar"
        allowed_native = release and release_binary(path, data, package)
        approved = False

        if firmware_path(normalized) or firmware_content(data):
            findings.append("firmware is excluded")
        if normalized.suffix in BLOCKED_FILES and not allowed_native:
            findings.append("blocked file type")
        if normalized.name == ".env" or normalized.name.startswith(".env.") or normalized.name == "local.properties":
            findings.append("local configuration file")
        if wrapped:
            approved = digest(data) in self.wrapper_hashes
            if not approved:
                findings.append("Gradle wrapper SHA-256 is not approved")
        if special:
            findings.append(special)
        if not (allowed_native or approved or special or (archive and release)):
            if is_binary(data) and digest(data) not in self.allowed_binaries:
                findings.append("binary file without a review")

        # Locations are attacker-controlled too. Never echo an unchecked location.
        if findings:
            self.report(label, findings)
        if archive:
            self.archive(data, archive, label, release=release or approved, depth=depth + 1)

    def archive(self, data, kind, label, *, release, depth=1):
        if depth > 8:
            self.report(label, ["archive nesting exceeds the inspection limit"])
            return
        try:
            if kind in ZIP_TYPES:
                if not data.startswith(ZIP_MAGIC):
                    raise zipfile.BadZipFile
                with zipfile.ZipFile(BytesIO(data)) as package:
                    if package.comment:
                        comments = self.sensitive("", package.comment.decode("utf-8", errors="replace"))
                        if firmware_content(package.comment):
                            comments.append("firmware is excluded")
                        self.report(label, comments)
                    for index, member in enumerate(package.infolist(), 1):
                        mode = stat.S_IFMT(member.external_attr >> 16)
                        member_label = f"{label}, member {index}"
                        if mode not in {0, stat.S_IFREG, stat.S_IFDIR}:
                            self.report(member_label, ["unsupported archive entry type"])
                        elif not safe_member(member.orig_filename):
                            self.report(member_label, ["unsafe archive entry path"])
                        elif member.is_dir():
                            if member.file_size:
                                self.report(member_label, ["archive directory contains file data"])
                            self.inspect(member.filename, b"", member_label, depth=depth)
                        else:
                            self.inspect(member.filename, package.read(member), member_label,
                                         package=kind, release=release, depth=depth)
            else:
                with tarfile.open(fileobj=BytesIO(data), mode="r:*") as package:
                    for index, member in enumerate(package, 1):
                        member_label = f"{label}, member {index}"
                        if not safe_member(member.name):
                            self.report(member_label, ["unsafe archive entry path"])
                        elif member.isdir():
                            self.inspect(member.name, b"", member_label, depth=depth)
                        elif member.isfile():
                            with package.extractfile(member) as entry:
                                self.inspect(member.name, entry.read(), member_label,
                                             package=".tar", release=release, depth=depth)
                        else:
                            self.report(member_label, ["unsupported archive entry type"])
        except (zipfile.BadZipFile, tarfile.TarError, OSError, EOFError, RuntimeError, ValueError, lzma.LZMAError, zlib.error):
            self.report(label, ["archive could not be read completely"])


def main():
    parser = ArgumentParser(
        description="Check public content. With no option, check all files in the Git index.",
        epilog="Set PUBLIC_CHECK_VALUES to additional blocked values, one per line.",
        allow_abbrev=False,
    )
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--staged", action="store_true", help="check staged changes")
    modes.add_argument("--history", action="store_true", help="check files and messages in all refs")
    modes.add_argument("--archive", metavar="FILE", nargs="+", help="check release archives and nested packages")
    modes.add_argument("--text", action="store_true", help="check text from standard input")
    modes.add_argument("--hash", action="store_true", help="print the rule hash of each input line")
    args = parser.parse_args()

    if args.text or args.hash:
        source = sys.stdin.buffer.read()
        if args.hash:
            for line in source.decode("utf-8", errors="replace").split("\n"):
                if line:
                    print(term_hash(line))
            return 0

    try:
        rules = json.loads(Path(__file__).with_name("public-check.json").read_text(encoding="utf-8"))
        check = PublicCheck(rules)
        if args.text:
            check.inspect("", source, "Standard input")
        elif args.archive:
            for index, file in enumerate(args.archive, 1):
                label = f"Archive {index}"
                try:
                    path = Path(file)
                    data = path.read_bytes()
                    check.inspect(path.name, data, label, release=True)
                    if archive_type(path.name, data) is None:
                        check.report(label, ["unsupported archive format"])
                except OSError:
                    check.report(label, ["file could not be read"])
        else:
            entries = history_entries() if args.history else index_entries(args.staged)
            for path, data, oid, kind in git_items(entries):
                check.inspect(path, data, f"Git object {oid[:12].decode()}",
                              special="submodule content is unavailable" if kind == "submodule" else None)
    except CheckError as error:
        print(error, file=sys.stderr)
        return 2
    except subprocess.CalledProcessError:
        print("Git could not list the selected content. Run the check in a complete Git checkout.", file=sys.stderr)
        return 2
    except (KeyError, OSError, ValueError):
        print("The public check could not load its rules or read its input.", file=sys.stderr)
        return 2

    print(f"Public content check processed {check.items} items and found {check.problems} problems.")
    return int(check.problems > 0)


if __name__ == "__main__":
    sys.exit(main())
