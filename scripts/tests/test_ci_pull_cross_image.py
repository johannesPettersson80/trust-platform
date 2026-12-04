"""cross's image is pulled with retries before the workflows build in cross (checklist W59).

cross pulls the Docker image that it builds in on first use, once, with no retry. On 2 December 2026, during GitHub's
outage of Actions, Release / Build (x86_64-unknown-linux-gnu) failed twice because docker could not pull
ghcr.io/cross-rs/x86_64-unknown-linux-gnu:0.2.5. scripts/ci_pull_cross_image.sh pulls the image of the installed cross
version first, with three attempts. CI's Python has no YAML parser, so the tests read the workflows' text.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
SCRIPT = "scripts/ci_pull_cross_image.sh"
WORKFLOWS = ROOT / ".github" / "workflows"
CALL = f'bash "$GITHUB_WORKSPACE/{SCRIPT}"'
X64_IMAGE = "ghcr.io/cross-rs/x86_64-unknown-linux-gnu:0.2.5"
ARM64_IMAGE = "ghcr.io/cross-rs/aarch64-unknown-linux-gnu:0.2.5"


def jobs(workflow: Path) -> dict[str, str]:
    """Each job's text by its id."""
    body = workflow.read_text(encoding="utf-8").split("\njobs:\n", 1)[1]
    parts = re.split(r"(?m)^  ([a-z0-9_-]+):\n", body)
    return dict(zip(parts[1::2], parts[2::2]))


def step_names(job: str) -> list[str]:
    """The names of a job's steps, in order."""
    return re.findall(r"(?m)^      - name: (.+)$", job)


def step(job: str, name: str) -> str:
    """The text of the job's step `name`, up to the next step."""
    start = job.index(f"      - name: {name}\n")
    following = re.search(r"(?m)^      - ", job[start + 1 :])
    return job[start : start + 1 + following.start()] if following else job[start:]


def pull(*targets: str, failures: int) -> tuple[subprocess.CompletedProcess[str], list[str]]:
    """Runs the script for `targets` with cross 0.2.5 installed, a docker whose first `failures` pulls fail, and a
    `sleep` that only records its pause. Gives the run and the commands docker and sleep were given, in order."""
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        calls = folder / "calls"
        commands = {
            "cross": 'echo "cross 0.2.5"\necho "cargo 1.99.0"\n',
            "docker": f'echo "docker $*" >> "{calls}"\n[ "$(grep -c "^docker pull" "{calls}")" -gt {failures} ]\n',
            "sleep": f'echo "sleep $*" >> "{calls}"\n',
        }
        for name, body in commands.items():
            command = folder / name
            command.write_text("#!/usr/bin/env bash\n" + body, encoding="utf-8")
            command.chmod(0o755)
        env = dict(os.environ, PATH=f"{folder}{os.pathsep}{os.environ['PATH']}")
        run = subprocess.run(
            ["bash", str(ROOT / SCRIPT), *targets], env=env, capture_output=True, text=True, check=False
        )
        made = calls.read_text(encoding="utf-8").splitlines() if calls.exists() else []
    return run, made


class CiPullCrossImageTests(unittest.TestCase):
    def test_a_pull_that_fails_twice_is_tried_again_and_the_third_succeeds(self) -> None:
        """Three attempts, 15 and 30 seconds apart, of the image of the installed cross version. Catches a script that
        gives up at the first failure, as cross does, and one that pulls another image than cross runs."""
        run, calls = pull("x86_64-unknown-linux-gnu", failures=2)
        self.assertEqual(run.returncode, 0, run.stderr)
        pulled = f"docker pull {X64_IMAGE}"
        self.assertEqual(calls, [pulled, "sleep 15", pulled, "sleep 30", pulled])

    def test_a_pull_that_fails_three_times_fails_the_step_and_names_the_image(self) -> None:
        """The step fails after the third attempt and says which image. Catches a script that tries without end, and one
        that lets the build go on to fail inside cross."""
        run, calls = pull("x86_64-unknown-linux-gnu", failures=3)
        self.assertNotEqual(run.returncode, 0)
        pulled = f"docker pull {X64_IMAGE}"
        self.assertEqual(calls, [pulled, "sleep 15", pulled, "sleep 30", pulled])
        self.assertIn(f"could not pull {X64_IMAGE} in 3 attempts", run.stderr)

    def test_each_target_gets_its_own_image(self) -> None:
        """Catches a script that pulls only the first target's image."""
        run, calls = pull("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", failures=0)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(calls, [f"docker pull {X64_IMAGE}", f"docker pull {ARM64_IMAGE}"])

    def test_without_a_target_the_script_refuses_and_pulls_nothing(self) -> None:
        run, calls = pull(failures=0)
        self.assertEqual(run.returncode, 2)
        self.assertEqual(calls, [])

    def test_the_release_build_pulls_the_targets_image_between_installing_cross_and_building(self) -> None:
        """Catches the pull dropped, run before cross is installed, run after the build, or run for another target."""
        build = jobs(WORKFLOWS / "release.yml")["build"]
        names = step_names(build)
        install = names.index("Install cross (for cross-compilation)")
        pulling = names.index("Pull cross's image")
        self.assertLess(install, pulling)
        self.assertLess(pulling, names.index("Build binaries"))
        text = step(build, "Pull cross's image")
        self.assertIn("        if: matrix.cross\n", text)
        self.assertIn(f'        run: {CALL} "${{{{ matrix.target }}}}"\n', text)

    def test_the_docs_captures_pull_the_image_after_installing_cross_and_before_the_cross_builds(self) -> None:
        """The terminal and code-server captures build their programs in cross for x86_64-unknown-linux-gnu."""
        refresh = jobs(WORKFLOWS / "docs-captures.yml")["refresh"]
        text = step(refresh, "Install capture dependencies")
        self.assertLess(
            text.index("cargo install cross --version 0.2.5 --locked"),
            text.index(f"{CALL} x86_64-unknown-linux-gnu"),
        )
        names = step_names(refresh)
        for captures in ("Refresh terminal captures", "Refresh code-server captures"):
            self.assertLess(names.index("Install capture dependencies"), names.index(captures))

    def test_every_job_that_installs_cross_pulls_its_image_after(self) -> None:
        """Catches a new job that builds in cross without the pull."""
        missing = []
        for workflow in sorted(WORKFLOWS.glob("*.y*ml")):
            for name, job in jobs(workflow).items():
                if "cargo install cross" not in job:
                    continue
                installed = job.index("cargo install cross")
                if CALL not in job[installed:]:
                    missing.append(f"{workflow.name}: {name}")
        self.assertEqual(missing, [])

    def test_every_workflow_call_names_the_script_from_the_workspace(self) -> None:
        """A step may run in another folder: a relative path then finds no script."""
        calls = [
            f"{workflow.name}:{number}: {line.strip()}"
            for workflow in sorted(WORKFLOWS.glob("*.y*ml"))
            for number, line in enumerate(workflow.read_text(encoding="utf-8").splitlines(), start=1)
            if SCRIPT in line and CALL not in line and not line.lstrip().startswith("#")
        ]
        self.assertEqual(calls, [])


if __name__ == "__main__":
    unittest.main()
