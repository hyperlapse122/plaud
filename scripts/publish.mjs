// Publishes each packed archive of a folder whose version the registry does not have yet.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout } from "node:timers/promises";

const REGISTRY = "https://npm.pkg.github.com";
const folder = resolve(process.argv[2] ?? "");
const home = mkdtempSync(join(tmpdir(), "publish-"));
writeFileSync(join(home, ".npmrc"), `//npm.pkg.github.com/:_authToken=\${NODE_AUTH_TOKEN}\n`);

function npm(...args) {
  return spawnSync(
    "npm",
    [...args, `--registry=${REGISTRY}`, `--userconfig=${join(home, ".npmrc")}`],
    {
      cwd: home,
      encoding: "utf8",
    },
  );
}

const archives = readdirSync(folder).filter((name) => name.endsWith(".tgz"));
if (archives.length === 0) throw new Error(`no archive in ${folder}`);

for (const archive of archives) {
  const path = join(folder, archive);
  const manifest = JSON.parse(
    spawnSync("tar", ["-xzOf", path, "package/package.json"], { encoding: "utf8" }).stdout,
  );
  const spec = `${manifest.name}@${manifest.version}`;
  if (/"(?:workspace|catalog):/.test(JSON.stringify(manifest)))
    throw new Error(`${spec} has unresolved dependencies`);
  const integrity = `sha512-${createHash("sha512").update(readFileSync(path)).digest("base64")}`;
  const published = npm("view", spec, "dist.integrity");
  if (published.status === 0 && published.stdout.trim() !== "") {
    console.log(`${spec} is already published`);
    continue;
  }
  if (published.status !== 0 && !published.stderr.includes("E404"))
    throw new Error(published.stderr);
  const [, tag = "latest"] = /-([a-z]+)\./.exec(manifest.version) ?? [];
  const result = npm("publish", path, "--ignore-scripts", `--tag=${tag}`);
  if (result.status !== 0) throw new Error(result.stderr);
  // The registry can need a moment until it lists a new version.
  let stored = "";
  for (let attempt = 0; attempt < 10 && stored === ""; attempt++) {
    if (attempt > 0) await setTimeout(3000);
    stored = npm("view", spec, "dist.integrity", "--prefer-online").stdout.trim();
  }
  if (stored !== integrity)
    throw new Error(`${spec} has integrity ${stored}, expected ${integrity}`);
  console.log(`${spec} is published with tag ${tag}`);
}
