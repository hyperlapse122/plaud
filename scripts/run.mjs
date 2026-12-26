import { spawnSync } from "node:child_process";
import { globSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const [task, ...args] = process.argv.slice(2);
const directories = task === "dev" ? ["apps"] : ["apps", "packages"];
const manifests = globSync(directories.map((directory) => `${directory}/*/package.json`));

if (!manifests.some((path) => JSON.parse(readFileSync(path, "utf8")).scripts?.[task])) {
  console.log(`No workspace packages define a "${task}" script.`);
} else {
  const vitePlus = import.meta.resolve("vite-plus/package.json");
  const vp = fileURLToPath(new URL("./bin/vp", vitePlus));
  const filters = directories.flatMap((directory) => ["--filter", `./${directory}/*`]);
  const result = spawnSync(process.execPath, [vp, "run", ...filters, task, ...args], {
    stdio: "inherit",
  });
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
}
