"""Check the documentation links, the SDK versions and the quickstart runner."""

from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
FENCE = re.compile(r"^[ \t]*(`{3,}|~{3,}).*?^[ \t]*\1[`~]*[ \t]*$", re.MULTILINE | re.DOTALL)
CODE = re.compile(r"(`+)(?!`).*?(?<!`)\1(?!`)", re.DOTALL)
LINK = re.compile(r"\]\(\s*<?([^\s)>]+)|^ {0,3}\[[^\]]+\]:\s*<?([^\s>]+)|\b(?:href|src)=\"([^\"]+)\"", re.MULTILINE)
VERSION = r"(\d[\w.-]*\w)"
COORDINATE = re.compile("|".join((
    rf"dev\.h82\.plaud:[\w-]+:{VERSION}",
    rf"plaud.*\btag = \"v{VERSION}\"",
    # A SwiftPM dependency can span lines.
    rf"hyperlapse122/plaud(?:\.git)?\"[^)]*?exact: \"{VERSION}\"",
    rf"plaudVersion.*orElse\(\"{VERSION}\"\)",
)))


def tracked(*patterns):
    return subprocess.check_output(["git", "ls-files", *patterns], cwd=ROOT, text=True).splitlines()


def anchors(text):
    """Return the anchors that GitHub gives the headings."""
    text = FENCE.sub("", text)
    found = set(re.findall(r"<a (?:id|name)=\"([^\"]+)\"", text))
    for heading in re.findall(r"^ {0,3}#{1,6}[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$", text, re.MULTILINE):
        heading = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading)
        base = slug = re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")
        count = 0
        while slug in found:
            count += 1
            slug = f"{base}-{count}"
        found.add(slug)
    return found


def broken_links(pages, files):
    """Check the pages, a map from path to text, against the paths of the repository."""
    paths = {Path(".")}
    for file in files:
        paths.update((Path(file), *Path(file).parents))
    known = {Path(name): anchors(text) for name, text in pages.items()}
    broken = []
    for name, text in pages.items():
        for groups in LINK.findall(CODE.sub("", FENCE.sub("", text))):
            link = "".join(groups)
            if re.match(r"[a-zA-Z][\w+.-]*:|//", link):
                continue
            target, _, anchor = unquote(link).partition("#")
            parts = []
            for part in (Path(name).parent / target if target else Path(name)).parts:
                if part == ".." and parts and parts[-1] != "..":
                    parts.pop()
                else:
                    parts.append(part)
            path = Path(*parts)
            if path not in paths or anchor and path in known and anchor not in known[path]:
                broken.append(f"{name} -> {link}")
    return broken


def versions(text):
    return ["".join(groups) for groups in COORDINATE.findall(text)]


class LinkTest(unittest.TestCase):
    def test_repository_links_resolve(self):
        files = tracked()
        pages = {name: (ROOT / name).read_text(encoding="utf-8") for name in files if name.endswith(".md")}
        broken = broken_links(pages, files)
        self.assertFalse(broken, "Broken links:\n" + "\n".join(broken))

    def test_reports_only_broken_links(self):
        target = "# Use `run()` & [more](b.md)\n## Same\n## Same\n```sh\n# Not a heading\n```\n"
        good = "[a](../b.md#use-run--more) [b](../b.md#same-1) [c](#top) [d](..) [e](https://x.test/#y)\n# Top\n"
        ignored = "`[a](gone.md)`\n```md\n[b](gone.md)\n```\n"
        bad = "[a](gone.md) [b](../b.md#same-2) [c](../b.md#not-a-heading) [d](../../b.md)\n\n[e]: gone.md\n"
        pages = {"b.md": target, "docs/good.md": good + ignored, "docs/bad.md": bad}
        self.assertEqual(broken_links(pages, pages), [f"docs/bad.md -> {link}" for link in (
            "gone.md", "../b.md#same-2", "../b.md#not-a-heading", "../../b.md", "gone.md")])


class VersionTest(unittest.TestCase):
    def test_install_coordinates_match_the_workspace(self):
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        current = re.search(r'^version = "(.+)"', manifest, re.MULTILINE)[1]
        release = (ROOT / "tools/prepare-release.py").read_text(encoding="utf-8")
        for name in tracked(":!CHANGELOG.md"):
            try:
                found = versions((ROOT / name).read_text(encoding="utf-8"))
            except UnicodeDecodeError:
                continue
            if found:
                with self.subTest(name):
                    self.assertEqual(set(found), {current})
                    self.assertTrue(f'"{name}"' in release, "tools/prepare-release.py does not update this file")

    def test_finds_each_kind_of_coordinate(self):
        old = "0.0.1-next.2"
        for text in (
            f'implementation("dev.h82.plaud:plaud-testing:{old}")',
            f"Use dev.h82.plaud:plaud:{old}.",
            f'plaud-sdk = {{ git = "https://github.com/hyperlapse122/plaud", tag = "v{old}" }}',
            f'.package(url: "https://github.com/hyperlapse122/plaud", exact: "{old}")',
            f'.package(\n  url: "https://github.com/hyperlapse122/plaud.git",\n  exact: "{old}"\n)',
            f'val plaudVersion = providers.gradleProperty("plaudVersion").orElse("{old}").get()',
        ):
            with self.subTest(text):
                self.assertEqual(versions(text), [old])
        self.assertEqual(versions('other = { tag = "v9.9.9" } dev.h82.plaud:plaud:$plaudVersion'), [])


class QuickstartTest(unittest.TestCase):
    def check(self, text):
        with tempfile.TemporaryDirectory() as folder:
            page = Path(folder) / "page.md"
            page.write_text(text, encoding="utf-8")
            result = subprocess.run([sys.executable, str(ROOT / "tools/check-quickstart.py"), str(page)],
                                    text=True, capture_output=True, check=False)
        return result.returncode, result.stdout, result.stderr

    def test_blocks_share_one_shell(self):
        code, output, error = self.check(
            "```sh\nexit 9\n```\n"
            "<!-- run -->\n```sh\nmkdir app\ncd app\n```\n"
            "<!-- file: src/message.txt -->\n````text\n$HOME `x` 'y'\n```\n````\n"
            "- item\n\n  <!-- run -->\n  ```sh\n  cat\n  sed 's/^/tag: /' src/message.txt\n  basename \"$PWD\"\n  ```\n"
            "<!-- output -->\n```text\n$HOME `x` 'y'\n\napp\n```\n")
        self.assertEqual((code, error), (0, ""))
        self.assertIn("tag: $HOME `x` 'y'\ntag: ```\napp\n", output)

    def test_failures(self):
        run = "<!-- run -->\n```sh\necho ready\n```\n"
        output = "<!-- output -->\n```text\nready\n```\n"
        for page, message in (
            (run, "needs a run block and an output block"),
            (output, "needs a run block and an output block"),
            (run + "<!-- output -->\n```\n\n```\n", "needs a run block and an output block"),
            (run + output + "<!-- rum -->\n```sh\n```\n", "unknown marker 'rum'"),
            (run + output + "<!-- file: -->\n```sh\n```\n", "not a relative path"),
            (run + output + "<!-- file: ../x -->\n```sh\n```\n", "not a relative path"),
            (run + output + "<!-- run -->\n\n```sh\n```\n", "no code fence follows the marker 'run'"),
            (run + output + "<!-- run -->\n", "No code fence follows the marker 'run'"),
            (run + output + "```sh\n", "the code fence is not closed"),
            (run + output.replace("ready", "ready\nabsent"), "Missing from the output:\nabsent\n"),
            (run.replace("echo", "false | echo") + output, "failed with exit code 1"),
        ):
            with self.subTest(message, page=page):
                code, _, error = self.check(page)
                self.assertEqual(code, 1)
                self.assertIn(message, error)


if __name__ == "__main__":
    unittest.main()
