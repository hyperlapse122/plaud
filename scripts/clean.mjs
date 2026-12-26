import { existsSync, globSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";

const packages = globSync(["apps/*/package.json", "packages/*/package.json"], {
  followSymlinks: false,
}).map(dirname);
const directories = ["dist", "coverage", "node_modules/.vite", "node_modules/.vite-temp"];
let removed = 0;

for (const workspace of [".", ...packages]) {
  const buildInfo = globSync("*.tsbuildinfo", { cwd: workspace });
  for (const artifact of [...directories, ...buildInfo]) {
    const path = join(workspace, artifact);
    if (existsSync(path)) {
      rmSync(path, { recursive: true, force: true });
      console.log(`Removed ${path}`);
      removed++;
    }
  }
}

if (removed === 0) {
  console.log("No build output or Vite+ caches to remove.");
}
