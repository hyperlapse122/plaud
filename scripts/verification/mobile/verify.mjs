#!/usr/bin/env node
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const model = resolve(root, "apps/example-core/src/appModel.ts");
const original = 'autoDownload: (await this.environment.secrets.get("autoDownload")) !== "off",';
const safe = "autoDownload: false,";
const features = [
  "permissions",
  "connection",
  "device",
  "recording",
  "button",
  "files",
  "recovery",
  "lifecycle",
];
const platforms = ["react-native-android", "react-native-ios", "lynx-android", "lynx-ios"];
const [action = "doctor", arg] = process.argv.slice(2);

function safety(enable) {
  const content = readFileSync(model, "utf8");
  const from = enable ? original : safe;
  const to = enable ? safe : original;
  if (content.includes(to) && !content.includes(from)) return;
  if (content.split(from).length !== 2 || content.includes(to)) {
    throw new Error("The model differs from the expected source. Inspect it before changing it.");
  }
  writeFileSync(model, content.replace(from, to));
}

function available(command, args) {
  try {
    execFileSync(command, args, { cwd: root, stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
}

function physical(command, args, match) {
  const result = spawnSync(command, args, { encoding: "utf8", timeout: 15000 });
  return result.status === 0 && match.test(result.stdout);
}

function writeReport(results) {
  const folder = resolve(
    root,
    ".verification/mobile",
    new Date().toISOString().replace(/[:.]/g, "-"),
  );
  mkdirSync(folder, { recursive: true });
  const report = { schemaVersion: 1, results };
  writeFileSync(resolve(folder, "results.json"), JSON.stringify(report, null, 2) + "\n");
  writeFileSync(
    resolve(folder, "summary.md"),
    "# Mobile verification\n\n" +
      results
        .map((r) => `- ${r.environment} / ${r.feature}: ${r.status} — ${r.reason}`)
        .join("\n") +
      "\n",
  );
  console.log(`Evidence: ${folder}`);
}

try {
  if (action === "safety-on" || action === "safety-off") {
    safety(action === "safety-on");
    console.log(`Verification protection ${action === "safety-on" ? "enabled" : "restored"}.`);
  } else if (action === "doctor") {
    const envFile = resolve(root, ".env.local");
    const hasKey =
      Boolean(process.env.PLAUD_RESPONSE_KEY) ||
      (existsSync(envFile) &&
        /^\s*PLAUD_RESPONSE_KEY\s*=\s*.+/m.test(readFileSync(envFile, "utf8")));
    const checks = [
      ["node", available("node", ["--version"])],
      ["pnpm", available("pnpm", ["--version"])],
      ["xcode", process.platform === "darwin" && available("xcodebuild", ["-version"])],
      ["android-sdk", Boolean(process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT)],
      ["android-connected", physical("adb", ["devices"], /^(?!emulator-)\S+\s+device$/m)],
      [
        "iphone-connected",
        physical("xcrun", ["devicectl", "list", "devices"], /\bconnected\s+iPhone.*physical/i),
      ],
      [
        "ios-signing-identity",
        physical("security", ["find-identity", "-v", "-p", "codesigning"], /Apple Development:/),
      ],
      ["response-key-present", hasKey],
      ["auto-download-disabled", readFileSync(model, "utf8").includes(safe)],
    ];
    writeReport(
      checks.map(([feature, ok]) => ({
        environment: "host",
        feature,
        status: ok ? "PASS" : "BLOCKED",
        evidence: "local prerequisite check",
        reason: ok ? "Available" : "Unavailable or not configured",
      })),
    );
  } else if (action === "report") {
    if (arg && !features.includes(arg)) throw new Error("Unknown feature");
    writeReport(
      platforms.flatMap((environment) =>
        (arg ? [arg] : features).map((feature) => ({
          environment,
          feature,
          status: "NOT TESTED",
          evidence: null,
          reason: "Requires an observed physical-device run",
        })),
      ),
    );
  } else if (action === "build") {
    if (!platforms.includes(arg)) throw new Error("Choose a supported platform");
    if (!readFileSync(model, "utf8").includes(safe))
      throw new Error("Run safety-on before building for real devices");
    const lynx = arg.startsWith("lynx");
    const android = arg.endsWith("android");
    const app = lynx ? "example-lynx" : "example-react-native";
    const run = (command, args, cwd = root) => {
      const result = spawnSync(command, args, { cwd, stdio: "inherit" });
      if (result.status !== 0)
        throw new Error(`${command} failed with exit status ${result.status}`);
    };
    run("pnpm", ["build:packages"]);
    if (lynx) run("pnpm", ["--filter", "@plaud/example-lynx", "build"]);
    else
      run("pnpm", [
        "--filter",
        "@plaud/example-react-native",
        "exec",
        "expo",
        "prebuild",
        "--no-install",
      ]);
    if (android) run("./gradlew", [":app:assembleDebug"], resolve(root, "apps", app, "android"));
    else {
      const ios = resolve(root, "apps", app, "ios");
      if (lynx) run("xcodegen", ["generate"], ios);
      run("pod", ["install"], ios);
      const project = lynx ? "PlaudExampleLynx" : "PlaudExample";
      const team = process.env.PLAUD_IOS_TEAM;
      const device = process.env.PLAUD_IOS_UDID;
      if (Boolean(team) !== Boolean(device))
        throw new Error("Set both PLAUD_IOS_TEAM and PLAUD_IOS_UDID for a signed physical build");
      const options = team
        ? [
            "-configuration",
            "Release",
            "-destination",
            `id=${device}`,
            `DEVELOPMENT_TEAM=${team}`,
            "-allowProvisioningUpdates",
          ]
        : [
            "-configuration",
            "Debug",
            "-destination",
            "generic/platform=iOS",
            "CODE_SIGNING_ALLOWED=NO",
          ];
      run(
        "xcodebuild",
        [
          "-workspace",
          `${project}.xcworkspace`,
          "-scheme",
          project,
          "-derivedDataPath",
          resolve(root, ".verification", "ios", lynx ? "lynx" : "react-native"),
          ...options,
          "build",
        ],
        ios,
      );
    }
    writeReport([
      {
        environment: arg,
        feature: "build",
        status: "PASS",
        evidence: "Build process exit status 0",
        reason: "Build only. Physical installation and E2E remain unverified.",
      },
    ]);
  } else {
    throw new Error(
      "Usage: verify.mjs doctor|safety-on|safety-off|report [feature]|build <platform>",
    );
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
