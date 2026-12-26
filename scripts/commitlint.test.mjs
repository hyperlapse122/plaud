import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";

const cases = [
  ["accepts a title without a scope", "fix: handle empty input", 0],
  ["accepts a scoped title", "feat(api): add a health endpoint", 0],
  [
    "accepts a breaking change with a footer",
    "feat(api)!: remove v1 routes\n\nBREAKING CHANGE: Migrate callers to v2.",
    0,
  ],
  ["rejects plain prose", "Add a health endpoint", 3],
  ["rejects a scope without a closing parenthesis", "feat(api: add a health endpoint", 3],
  ["rejects an automatic merge message", "Merge branch 'feature'", 3],
  ["rejects an automatic revert message", 'Revert "feat(api): add a health endpoint"', 3],
  ["rejects a fixup message", "fixup! feat(api): add a health endpoint", 3],
  ["rejects a version-only message", "v1.2.3", 3],
];

for (const [name, input, expectedStatus] of cases) {
  test(name, () => {
    const result = spawnSync("commitlint", ["--strict"], { input, encoding: "utf8" });
    if (result.error) throw result.error;
    assert.equal(result.status, expectedStatus, result.stdout + result.stderr);
  });
}
