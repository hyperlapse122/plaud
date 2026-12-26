#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const suites = {
  protocol: "test/protocol.test.ts",
  session: "test/session.test.ts",
  audio: "test/audio.test.ts",
  library: "test/library.test.ts",
  account: "test/account.test.ts",
  base64: "test/base64.test.ts",
  recovery: "test/appModel.test.ts",
};

const [action = "run", feature = "all"] = process.argv.slice(2);
if (!["doctor", "run"].includes(action) || (feature !== "all" && !Object.hasOwn(suites, feature))) {
  console.error(
    "Usage: run.mjs [doctor|run] [all|protocol|session|audio|library|account|base64|recovery]",
  );
  process.exit(2);
}
const check = spawnSync("pnpm", ["--version"], { cwd: root, encoding: "utf8" });
if (check.status !== 0) {
  console.error(
    "pnpm is unavailable. Install the version in package.json and run pnpm install --frozen-lockfile.",
  );
  process.exit(1);
}
if (action === "doctor") {
  const dependencyCheck = spawnSync(
    "pnpm",
    ["--filter", "@hyperlapse122/plaud-protocol", "exec", "vp", "--version"],
    { cwd: root, encoding: "utf8" },
  );
  if (dependencyCheck.status !== 0) {
    console.error("Protocol dependencies are unavailable. Run pnpm install --frozen-lockfile.");
    process.exit(1);
  }
  console.log(`Protocol doctor passed. Node ${process.version}, pnpm ${check.stdout.trim()}.`);
  process.exit(0);
}

const selected = feature === "all" ? Object.keys(suites) : [feature];
const evidence = resolve(
  root,
  ".verification/protocol",
  new Date().toISOString().replaceAll(":", "-"),
);
mkdirSync(evidence, { recursive: true });
if (selected.includes("recovery")) {
  const build = spawnSync("pnpm", ["--dir", "packages/protocol", "build"], {
    cwd: root,
    stdio: "inherit",
  });
  if (build.status !== 0)
    throw new Error("Build the protocol before exercising the shared app model.");
}
const results = [];
for (const name of selected) {
  const run = spawnSync(
    "pnpm",
    [
      "--filter",
      name === "recovery" ? "@plaud/example-core" : "@hyperlapse122/plaud-protocol",
      "exec",
      "vp",
      "test",
      "run",
      suites[name],
    ],
    {
      cwd: root,
      encoding: "utf8",
      maxBuffer: 10 * 1024 * 1024,
    },
  );
  const log = `${run.stdout ?? ""}${run.stderr ?? ""}${run.error ? `${run.error.message}\n` : ""}`;
  writeFileSync(resolve(evidence, `${name}.log`), log);
  const status = run.status === 0 && !run.error ? "PASS" : "FAIL";
  results.push({ feature: name, status, exitCode: run.status, evidence: `${name}.log` });
  console.log(`${name}: ${status}`);
}
const summary = { layer: "simulated", hardwareVerified: false, results };
writeFileSync(resolve(evidence, "result.json"), `${JSON.stringify(summary, null, 2)}\n`);
writeFileSync(
  resolve(evidence, "summary.md"),
  `# Protocol verification\n\nHardware compatibility is not established by this run.\n\n${results.map(({ feature: name, status }) => `- ${name}: ${status} (${name}.log)`).join("\n")}\n`,
);
console.log(`Evidence: ${evidence}`);
if (results.some((result) => result.status !== "PASS")) process.exitCode = 1;
