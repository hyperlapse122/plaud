#!/usr/bin/env node
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
const environments = [
  "simulated",
  "mac",
  "react-native-android",
  "react-native-ios",
  "lynx-android",
  "lynx-ios",
];
const states = ["PASS", "FAIL", "BLOCKED", "NOT TESTED", "N/A"];
const rows = new Map();
for (const path of process.argv.slice(2)) {
  const source = JSON.parse(readFileSync(path, "utf8"));
  const records = source.checks
    ? [
        ...source.checks.map((check) => ({ ...check, environment: "mac", evidence: path })),
        {
          environment: "mac",
          feature: "journey-" + source.action,
          status: source.status,
          evidence: path,
          reason: source.reason,
        },
      ]
    : (source.results ?? [source]);
  for (const record of records) {
    const environment = record.environment ?? source.layer;
    const { feature, status } = record;
    if (!environments.includes(environment) || !states.includes(status) || !feature)
      throw new Error("Invalid result in " + path);
    const evidence = record.evidence ?? record.observations?.join(", ");
    if (status === "PASS" && !evidence) throw new Error("Missing proof for " + feature);
    if (!rows.has(feature))
      rows.set(
        feature,
        Object.fromEntries(environments.map((name) => [name, { status: "NOT TESTED" }])),
      );
    const row = rows.get(feature);
    const prior = row[environment];
    row[environment] = { status, evidence, reason: record.reason, source: path };
    if (prior.source && prior.status !== status) row[environment].previous = prior;
  }
}
if (!rows.size) throw new Error("Pass result files in chronological order");
const lines = [
  "# Verification matrix",
  "",
  "| Feature | " + environments.join(" | ") + " |",
  "|---|" + "---|".repeat(environments.length),
];
for (const [feature, row] of rows)
  lines.push(
    "| " + feature + " | " + environments.map((name) => row[name].status).join(" | ") + " |",
  );
mkdirSync(".verification", { recursive: true });
writeFileSync(".verification/matrix.json", JSON.stringify(Object.fromEntries(rows), null, 2));
writeFileSync(".verification/matrix.md", lines.join("\n") + "\n");
console.log(lines.join("\n"));
