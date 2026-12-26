// Finds content that must not be in this public repository or its packages.
//
//   node scripts/public-check.mjs                 tracked files
//   node scripts/public-check.mjs --staged        staged files
//   node scripts/public-check.mjs --history       every file and commit message of every ref
//   node scripts/public-check.mjs --archive a.tgz packed npm packages
//   node scripts/public-check.mjs --text          text from standard input
//   node scripts/public-check.mjs --hash          the hash of each line of standard input, for the rules file
//
// PUBLIC_CHECK_VALUES can hold more blocked values, one on each line.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, relative } from "node:path";

const rules = JSON.parse(readFileSync(new URL("public-check.json", import.meta.url), "utf8"));
const blockedTerms = new Set(rules.blockedTerms);
const allowedBinaries = new Set(rules.allowedBinaries);
const allowedKeys = new Set(rules.allowedKeys);
const blockedValues = (process.env.PUBLIC_CHECK_VALUES ?? "")
  .split("\n")
  .map((value) => value.trim());

const MAX_WORDS = 3;
const BLOCKED_FILES = new Set(
  ".aab .apk .apks .bin .dex .dll .dylib .elf .exe .hex .img .ipa .jks .keystore .mobileprovision .ogg .opus .p12 .pcap .pcapng .pklg .so .wav .xapk".split(
    " ",
  ),
);
const PRIVATE_KEY = /-----BEGIN [A-Z ]*PRIVATE KEY-----[\sA-Za-z0-9+/=\\]{64,}-----END/g;
const SECRET =
  /(?:AKIA|ASIA)[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{36,}|github_pat_\w{40,}|xox[baprs]-[A-Za-z0-9-]{20,}|AIza[\w-]{35}|eyJ[\w-]{10,}\.eyJ[\w-]{10,}\./;
const HANGUL = /^\p{Script=Hangul}/u;

const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const wordsOf = (text) => text.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];
const termHash = (term) => sha256(`plaud:${wordsOf(term).join(" ") || term}`);

const seen = new Map();
function isBlocked(words) {
  const term = words.join(" ");
  let result = seen.get(term);
  if (result === undefined) seen.set(term, (result = blockedTerms.has(sha256(`plaud:${term}`))));
  return result;
}

/** Korean words carry endings, so every beginning of a word counts. */
const variants = (word) =>
  HANGUL.test(word)
    ? Array.from({ length: Math.max(1, word.length - 1) }, (_, i) => word.slice(0, i + 2))
    : [word];

function hasBlockedTerm(text) {
  const camelCase = text.replace(/([a-z0-9])([A-Z])/g, "$1 $2");
  return [text, camelCase].some((version) => {
    const words = wordsOf(version);
    return words.some((_, start) =>
      Array.from({ length: MAX_WORDS }, (_, count) => words.slice(start, start + count + 1)).some(
        (group) => variants(group.at(-1)).some((last) => isBlocked([...group.slice(0, -1), last])),
      ),
    );
  });
}

function inspect(path, data) {
  const problems = [];
  const text = data.toString("utf8");
  if (BLOCKED_FILES.has(extname(path).toLowerCase())) problems.push("blocked file type");
  if (data.includes(0) && !allowedBinaries.has(sha256(data)))
    problems.push("binary file without a review");
  if (
    (text.match(PRIVATE_KEY) ?? []).some((key) => !allowedKeys.has(sha256(key.replace(/\s/g, ""))))
  ) {
    problems.push("private key");
  }
  if (SECRET.test(text)) problems.push("credential");
  if (blockedValues.some((value) => value !== "" && text.includes(value)))
    problems.push("blocked value");
  if (hasBlockedTerm(`${path}\n${text}`)) problems.push("blocked term");
  return problems;
}

function git(args, input) {
  const { status, stdout, stderr } = spawnSync("git", args, { input, maxBuffer: 2 ** 31 - 1 });
  if (status !== 0) throw new Error(`git ${args[0]} failed: ${stderr.toString()}`);
  return stdout;
}

const pathList = (output) => output.toString("utf8").split("\0").filter(Boolean);

/** Reads each `id path` line with one git process. */
function readObjects(lines) {
  const items = [];
  const output = git(
    ["cat-file", "--batch"],
    lines.map((line) => line.split(" ", 1)[0]).join("\n"),
  );
  let offset = 0;
  for (const line of lines) {
    const end = output.indexOf("\n", offset);
    const [id, type, size] = output.toString("utf8", offset, end).split(" ");
    offset = end + 1 + Number(size) + 1;
    if (type === "tree") continue;
    items.push({
      name: `${line.slice(id.length + 1) || type} (${id.slice(0, 12)})`,
      path: line.slice(id.length + 1),
      data: output.subarray(end + 1, offset - 1),
    });
  }
  return items;
}

function readArchive(archive) {
  const folder = mkdtempSync(join(tmpdir(), "public-check-"));
  try {
    const { status } = spawnSync("tar", ["-xzf", archive, "-C", folder]);
    if (status !== 0) throw new Error(`cannot read ${archive}`);
    return readdirSync(folder, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile())
      .map((entry) => join(entry.parentPath, entry.name))
      .map((file) => ({
        name: `${archive}: ${relative(folder, file)}`,
        path: relative(folder, file),
        data: readFileSync(file),
      }));
  } finally {
    rmSync(folder, { recursive: true });
  }
}

function itemsOf([mode, ...rest]) {
  const named = (path, data) => ({ name: path, path, data });
  switch (mode) {
    case undefined:
      return pathList(git(["ls-files", "-z"])).map((path) =>
        named(path, git(["show", `:${path}`])),
      );
    case "--staged":
      return pathList(git(["diff", "--cached", "--name-only", "--diff-filter=ACMR", "-z"])).map(
        (path) => named(path, git(["show", `:${path}`])),
      );
    case "--history":
      return readObjects(
        git(["rev-list", "--objects", "--all"]).toString("utf8").split("\n").filter(Boolean),
      );
    case "--archive":
      if (rest.length === 0) throw new Error("name at least one archive");
      return rest.flatMap(readArchive);
    case "--text":
      return [named("text", readFileSync(0))];
    default:
      throw new Error(`unknown option ${mode}`);
  }
}

const args = process.argv.slice(2);
if (args[0] === "--hash") {
  for (const line of readFileSync(0, "utf8").split("\n").filter(Boolean))
    console.log(termHash(line));
} else {
  const items = itemsOf(args);
  let count = 0;
  for (const { name, path, data } of items) {
    for (const problem of inspect(path, data)) {
      console.error(`${name}: ${problem}`);
      count++;
    }
  }
  console.log(`Public content check: ${items.length} item(s), ${count} problem(s).`);
  if (count > 0) process.exitCode = 1;
}
