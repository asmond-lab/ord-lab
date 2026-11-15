import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class RuleAuditTests(unittest.TestCase):
    def test_audit_script_reports_no_failures(self):
        result = subprocess.run(
            [sys.executable, "scripts/audit_rules.py"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
