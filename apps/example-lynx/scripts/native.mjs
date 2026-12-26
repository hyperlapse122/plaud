import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));

function run(folder, command, ...args) {
  const { error, status } = spawnSync(command, args, {
    cwd: `${root}/${folder}`,
    stdio: "inherit",
  });
  if (error) throw error;
  if (status !== 0) process.exit(status ?? 1);
}

const platforms = {
  android() {
    run("android", "./gradlew", ":app:installDebug");
    run(".", "adb", "shell", "am", "start", "-n", "dev.h82.plaud.example.lynx/.MainActivity");
  },
  ios() {
    run("ios", "xcodegen", "generate");
    run("ios", "pod", "install");
    run("ios", "open", "PlaudExampleLynx.xcworkspace");
  },
};

const start = platforms[process.argv[2]];
if (!start) {
  console.error("Usage: node scripts/native.mjs android|ios");
  process.exit(2);
}
run(".", "pnpm", "run", "build");
start();
