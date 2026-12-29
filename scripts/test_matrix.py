"""Verify matrix behavior at its command-line boundary."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).parent / "verification/matrix.py"


class MatrixTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def report(self, name, value):
        path = self.root / name
        path.write_text(json.dumps(value), encoding="utf-8")
        return str(path)

    def run_matrix(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), *args], cwd=self.root,
                              text=True, capture_output=True, check=False)

    def read(self):
        return json.loads((self.root / ".verification/matrix.json").read_text(encoding="utf-8"))

    def test_current_and_historical_results_never_share_a_column(self):
        current = self.report("current.json", {"results": [
            {"feature": "record | download", "environment": "synthetic", "status": "PASS", "evidence": "probe"},
            {"feature": "record | download", "environment": "firmware", "status": "BLOCKED", "reason": "No board"},
            {"feature": "record | download", "environment": "android", "status": "PASS", "evidence": "model session"},
        ]})
        old = self.report("old.json", {"results": [
            {"feature": "record | download", "environment": "android", "status": "PASS", "evidence": "old app"},
            {"feature": "record | download", "environment": "mac", "status": "PASS", "evidence": "old run"},
        ]})
        result = self.run_matrix(current, "--historical", old)
        self.assertEqual(result.returncode, 0, result.stderr)
        row = self.read()["record | download"]
        self.assertEqual(row["android"]["evidence"], "model session")
        self.assertEqual(row["historical-android"]["evidence"], "old app")
        self.assertEqual(row["historical-mac"]["status"], "PASS")
        self.assertEqual(row["synthetic"]["status"], "PASS")
        self.assertEqual(row["firmware"]["status"], "BLOCKED")
        self.assertEqual(row["hardware"]["status"], "NOT TESTED")
        self.assertIn("record \\| download", result.stdout)

    def test_chronological_revisions_keep_previous_verdict(self):
        def version(name, status):
            return self.report(name, {"layer": "model", "feature": "transfer", "status": status,
                                      "evidence": "assertion"})
        result = self.run_matrix(version("one.json", "PASS"), version("two.json", "FAIL"),
                                 version("three.json", "FAIL"))
        self.assertEqual(result.returncode, 0, result.stderr)
        row = self.read()["transfer"]
        self.assertEqual(row["model"]["status"], "FAIL")
        self.assertEqual(row["model"]["previous"]["status"], "PASS")
        self.assertEqual(row["rust"]["status"], "NOT TESTED")

    def test_each_current_environment_has_its_own_result(self):
        environments = ("rust", "model", "synthetic", "firmware", "kotlin", "swift", "android", "ios", "hardware")
        report = self.report("all.json", {"results": [
            {"feature": "connect", "environment": name, "status": "PASS", "evidence": name + " proof"}
            for name in environments
        ]})
        result = self.run_matrix(report)
        self.assertEqual(result.returncode, 0, result.stderr)
        row = self.read()["connect"]
        self.assertEqual(set(row), set(environments))
        for name in environments:
            self.assertEqual(row[name]["evidence"], name + " proof")

    def test_legacy_journey_reports_and_observations_are_imported(self):
        journey = self.report("journey.json", {"action": "transfer", "status": "PASS",
            "checks": [{"feature": "scan", "status": "PASS"}]})
        legacy = self.report("legacy.json", {"results": [
            {"feature": "scan", "environment": "react-native-ios", "status": "PASS", "observations": ["frame", "ui"]}
        ]})
        result = self.run_matrix(journey, legacy)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.read()["journey-transfer"]["historical-mac"]["status"], "PASS")
        self.assertEqual(self.read()["scan"]["historical-react-native-ios"]["evidence"], "frame, ui")
        self.assertEqual(self.read()["scan"]["ios"]["status"], "NOT TESTED")

    def test_invalid_reports_fail_before_output_is_written(self):
        cases = [
            {"environment": "firmware", "feature": "boot", "status": "PASS"},
            {"environment": "unknown", "feature": "boot", "status": "PASS", "evidence": "log"},
            {"environment": "firmware", "feature": "", "status": "BLOCKED"},
            {"results": "not an array"},
            {"environment": "firmware", "feature": "boot", "status": "PASS", "observations": [2]},
        ]
        for index, report in enumerate(cases):
            with self.subTest(index=index):
                result = self.run_matrix(self.report(f"bad{index}.json", report))
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse((self.root / ".verification/matrix.json").exists())


if __name__ == "__main__":
    unittest.main()
