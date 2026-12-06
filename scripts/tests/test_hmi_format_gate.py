"""Specification 39, 19.7: CI's VS Code job checks the HMI files' Prettier format."""
from pathlib import Path
import json
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]


def job_steps(workflow: str, job: str) -> str:
    """The text of `job` in `workflow`, up to the next job."""
    after = workflow.split(f"\n  {job}:\n", 1)[1]
    return re.split(r"\n  [\w-]+:\n", after, maxsplit=1)[0]


class HmiFormatGateTest(unittest.TestCase):
    def test_the_vscode_job_checks_the_format_after_installing_prettier(self):
        """Catches a VS Code job without the check, which let five files lose the format (G453), and a
        check before `npm ci`, which installs Prettier."""
        steps = job_steps((ROOT / ".github/workflows/ci.yml").read_text(), "vscode-extension")
        self.assertTrue(
            "run: npm run format:hmi:check\n" in steps, "the VS Code job does not check the HMI format"
        )
        self.assertLess(steps.index("- run: npm ci\n"), steps.index("npm run format:hmi:check"))

    def test_the_check_reads_the_files_that_the_format_writes(self):
        """Catches a check whose files drift from those that `format:hmi` writes, so that a file it
        formats goes unchecked."""
        scripts = json.loads((ROOT / "editors/vscode/package.json").read_text())["scripts"]
        self.assertTrue(scripts["format:hmi:check"].startswith("prettier --check "))
        self.assertEqual(
            scripts["format:hmi:check"].replace("prettier --check ", "prettier --write ", 1),
            scripts["format:hmi"],
        )


if __name__ == "__main__":
    unittest.main()
