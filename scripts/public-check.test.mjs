import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { generateKeyPairSync } from "node:crypto";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("public-check.mjs", import.meta.url));

function check(args, { input, values = "", cwd } = {}) {
  const env = { ...process.env, PUBLIC_CHECK_VALUES: values };
  const { status, stdout, stderr } = spawnSync(process.execPath, [script, ...args], {
    input,
    cwd,
    env,
    encoding: "utf8",
  });
  return { status, output: stdout + stderr };
}

// The rules file blocks this phrase for the test. The order is reversed, so that this file passes the check.
const canary = ["Canary", "Check", "Public"].toReversed();

const cases = [
  ["accepts plain text", "Connect to the device.", 0],
  ["rejects a blocked term", canary.join(" "), 1],
  ["rejects a blocked term inside an identifier", `const ${canary.join("")} = 1;`, 1],
  ["rejects a blocked term across lines", canary.join("\n"), 1],
  ["rejects a blocked value", "the value is 12-ab-34", 1],
  [
    "rejects a private key",
    generateKeyPairSync("ed25519").privateKey.export({ type: "pkcs8", format: "pem" }).toString(),
    1,
  ],
];
for (const [name, input, status] of cases) {
  test(name, () => {
    const result = check(["--text"], { input, values: "other\n12-ab-34" });
    assert.equal(result.status, status, result.output);
    assert.ok(!result.output.includes("12-ab-34"), "the output repeats a blocked value");
  });
}

test("checks file types and content of an archive", () => {
  const folder = mkdtempSync(join(tmpdir(), "public-check-test-"));
  try {
    mkdirSync(join(folder, "package"));
    writeFileSync(join(folder, "package", "index.js"), "export {};\n");
    const pack = () => spawnSync("tar", ["-czf", "a.tgz", "package"], { cwd: folder });
    pack();
    assert.equal(check(["--archive", "a.tgz"], { cwd: folder }).status, 0);
    writeFileSync(join(folder, "package", "update.bin"), "x");
    writeFileSync(join(folder, "package", "data"), Buffer.alloc(4));
    pack();
    const { status, output } = check(["--archive", "a.tgz"], { cwd: folder });
    assert.equal(status, 1);
    assert.match(output, /update\.bin: blocked file type/);
    assert.match(output, /data: binary file without a review/);
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test("checks the history, also files that a later commit removed", () => {
  const folder = mkdtempSync(join(tmpdir(), "public-check-test-"));
  const git = (...args) => {
    const identity = [
      "-c",
      "user.name=test",
      "-c",
      "user.email=test@example.com",
      "-c",
      "commit.gpgsign=false",
    ];
    assert.equal(
      spawnSync("git", [...identity, "-c", "core.hooksPath=/dev/null", ...args], { cwd: folder })
        .status,
      0,
    );
  };
  try {
    git("init", "-q");
    writeFileSync(join(folder, "a.txt"), canary.join(" "));
    git("add", ".");
    assert.equal(check(["--staged"], { cwd: folder }).status, 1);
    git("commit", "-qm", "add");
    git("rm", "-q", "a.txt");
    git("commit", "-qm", "remove");
    assert.equal(check([], { cwd: folder }).status, 0);
    assert.equal(check(["--history"], { cwd: folder }).status, 1);
  } finally {
    rmSync(folder, { recursive: true });
  }
});
