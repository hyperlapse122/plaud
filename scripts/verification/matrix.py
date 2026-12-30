#!/usr/bin/env python3
"""Combine native verification results and separate legacy results into a matrix."""

import argparse
import json
from pathlib import Path
import sys

ENVIRONMENTS = ("rust", "model", "synthetic", "firmware", "kotlin", "swift", "android", "ios", "hardware")
LEGACY = {
    "simulated": "historical-simulated",
    "mac": "historical-mac",
    "react-native-android": "historical-react-native-android",
    "react-native-ios": "historical-react-native-ios",
}
STATES = {"PASS", "FAIL", "BLOCKED", "NOT TESTED", "N/A"}


class MatrixError(ValueError):
    pass


def read_results(path, historical=False):
    try:
        source = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError) as error:
        raise MatrixError(f"Cannot read {path}: {error}") from error
    if not isinstance(source, dict):
        raise MatrixError(f"Expected a JSON object in {path}.")
    if "checks" in source:
        if not isinstance(source["checks"], list) or not isinstance(source.get("action"), str) or not source["action"]:
            raise MatrixError(f"Invalid journey report in {path}.")
        records = []
        for check in source["checks"]:
            if not isinstance(check, dict):
                raise MatrixError(f"Invalid journey check in {path}.")
            records.append({**check, "environment": "mac", "evidence": str(path)})
        records.append({"environment": "mac", "feature": "journey-" + source["action"],
                        "status": source.get("status"), "evidence": str(path),
                        "reason": source.get("reason")})
    else:
        records = source.get("results", [source])
    if not isinstance(records, list):
        raise MatrixError(f"Expected a results array in {path}.")
    for record in records:
        if not isinstance(record, dict):
            raise MatrixError(f"Invalid result in {path}.")
        environment = record.get("environment", source.get("layer"))
        if not isinstance(environment, str):
            raise MatrixError(f"Invalid environment in {path}.")
        if environment in LEGACY:
            environment = LEGACY[environment]
        elif environment in ENVIRONMENTS:
            environment = ("historical-" + environment) if historical else environment
        else:
            raise MatrixError(f"Invalid environment in {path}.")
        feature = record.get("feature")
        status = record.get("status")
        if not isinstance(feature, str) or not feature.strip() or not isinstance(status, str) or status not in STATES:
            raise MatrixError(f"Invalid feature or status in {path}.")
        evidence = record.get("evidence")
        if evidence is None and record.get("observations") is not None:
            observations = record["observations"]
            if not isinstance(observations, list) or not all(isinstance(item, str) for item in observations):
                raise MatrixError(f"Invalid observations in {path}.")
            evidence = ", ".join(observations)
        if evidence is not None and not isinstance(evidence, str):
            raise MatrixError(f"Invalid evidence in {path}.")
        if status == "PASS" and (not evidence or not evidence.strip()):
            raise MatrixError(f"Missing evidence for {feature} in {path}.")
        reason = record.get("reason")
        if reason is not None and not isinstance(reason, str):
            raise MatrixError(f"Invalid reason in {path}.")
        result = {"status": status, "source": str(path)}
        if evidence is not None:
            result["evidence"] = evidence
        if reason is not None:
            result["reason"] = reason
        yield feature, environment, result


def render(rows, columns):
    def cell(value):
        return value.replace("|", "\\|").replace("\n", " ").replace("\r", " ")
    lines = ["# Verification matrix", "", "| Feature | " + " | ".join(columns) + " |",
             "|---|" + "---|" * len(columns)]
    for feature, row in rows.items():
        lines.append("| " + cell(feature) + " | " + " | ".join(row[name]["status"] for name in columns) + " |")
    return "\n".join(lines) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("results", nargs="*", type=Path, help="current JSON reports, oldest first")
    parser.add_argument("--historical", action="append", default=[], type=Path,
                        help="import a historical JSON report into separate columns, oldest first")
    parser.add_argument("--output-dir", type=Path, default=Path(".verification"),
                        help="directory for matrix.json and matrix.md")
    args = parser.parse_args(argv)
    if not args.results and not args.historical:
        parser.error("pass at least one current or historical report")
    rows = {}
    historical_columns = set()
    try:
        for path, historical in ([(p, False) for p in args.results] + [(p, True) for p in args.historical]):
            for feature, environment, result in read_results(path, historical):
                row = rows.setdefault(feature, {})
                previous = row.get(environment)
                if previous:
                    if previous["status"] != result["status"]:
                        result["previous"] = previous
                    elif "previous" in previous:
                        result["previous"] = previous["previous"]
                row[environment] = result
                if environment.startswith("historical-"):
                    historical_columns.add(environment)
        if not rows:
            raise MatrixError("The reports contain no results.")
        columns = list(ENVIRONMENTS) + sorted(historical_columns)
        for row in rows.values():
            for column in columns:
                row.setdefault(column, {"status": "NOT TESTED"})
        markdown = render(rows, columns)
        args.output_dir.mkdir(parents=True, exist_ok=True)
        (args.output_dir / "matrix.json").write_text(json.dumps(rows, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        (args.output_dir / "matrix.md").write_text(markdown, encoding="utf-8")
    except (MatrixError, OSError) as error:
        print(error, file=sys.stderr)
        return 1
    print(markdown, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
