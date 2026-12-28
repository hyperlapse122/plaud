#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const PROTOCOL = "@hyperlapse122/plaud-protocol";
const suites = {
  protocol: { workspace: PROTOCOL, tests: ["test/protocol.test.ts"] },
  session: { workspace: PROTOCOL, tests: ["test/session.test.ts", "test/simulator.test.ts"] },
  audio: { workspace: PROTOCOL, tests: ["test/audio.test.ts"] },
  library: { workspace: PROTOCOL, tests: ["test/library.test.ts"] },
  account: { workspace: PROTOCOL, tests: ["test/account.test.ts"] },
  base64: { workspace: PROTOCOL, tests: ["test/base64.test.ts"] },
  // The builds that the tests import.
  recovery: {
    workspace: "@plaud/example-core",
    tests: ["test/appModel.test.ts"],
    builds: [PROTOCOL],
  },
  emulator: {
    workspace: "@hyperlapse122/plaud-emulator",
    tests: ["test"],
    builds: [PROTOCOL, "@hyperlapse122/plaud-web", "@hyperlapse122/plaud-emulator"],
  },
};

const [action = "run", feature = "all"] = process.argv.slice(2);
if (!["doctor", "run"].includes(action) || (feature !== "all" && !Object.hasOwn(suites, feature))) {
  console.error(`Usage: run.mjs [doctor|run] [all|${Object.keys(suites).join("|")}]`);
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
  const dependencyCheck = spawnSync("pnpm", ["--filter", PROTOCOL, "exec", "vp", "--version"], {
    cwd: root,
    encoding: "utf8",
  });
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
for (const workspace of new Set(selected.flatMap((name) => suites[name].builds ?? []))) {
  const build = spawnSync("pnpm", ["--filter", workspace, "run", "build"], {
    cwd: root,
    stdio: "inherit",
  });
  if (build.status !== 0) throw new Error(`Build ${workspace} before its tests.`);
}
const results = [];
for (const name of selected) {
  const run = spawnSync(
    "pnpm",
    ["--filter", suites[name].workspace, "exec", "vp", "test", "run", ...suites[name].tests],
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
