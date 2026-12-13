"""The quick and the full tier of a run (specification 22, "Pull-request tiers"). Every expected value follows from the
specification's rules: a pull request runs the quick tier unless it changes the version, changes a path of
`.github/paths/full-ci.txt` or carries the label `full-ci`; every other event runs the full tier."""

from __future__ import annotations

import io
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

import ci_changes  # noqa: E402
import ci_tier  # noqa: E402

FULL_CI = ci_changes.read_patterns((ROOT / ".github" / "paths" / "full-ci.txt").read_text(encoding="utf-8"))
WORKFLOWS = ROOT / ".github" / "workflows"
# A job of the full tier runs unless the Tier job decided `false`, so a failed decision runs it.
FULL_TIER = "${{ !cancelled() && needs.tier.outputs.full != 'false' }}"
# Specification 22, "Pull-request tiers": CI's jobs of each tier, by job id.
QUICK_JOBS = {"tier", "fmt", "clippy", "test", "architecture-safety", "docs", "mp001-parity", "supply-chain",
              "version-release-guard", "release-gate-report"}
FULL_JOBS = {"portable-core", "firmware", "armv7-emulated", "conformance", "msrv", "browser-analysis",
             "hmi-screen-tests", "vscode-extension", "editor-expansion"}


def workflow(name: str) -> dict:
    return yaml.load((WORKFLOWS / name).read_text(encoding="utf-8"), Loader=yaml.BaseLoader)


def report_arguments() -> dict[str, list[str]]:
    """The gates and jobs that CI's Release Gate Report names, by the argument that names them."""
    step = next(step for step in workflow("ci.yml")["jobs"]["release-gate-report"]["steps"]
                if step.get("name") == "Generate release gate report")
    return {
        "required": re.findall(r"--required-gate ([\w.-]+)", step["run"]),
        "jobs": re.findall(r'--job-status "([\w-]+)=', step["run"]),
        "full_jobs": re.findall(r"--full-tier-job ([\w.-]+)", step["run"]),
        "full_gates": re.findall(r"--full-tier-gate ([\w.-]+)", step["run"]),
        "env": step["env"],
        "run": step["run"],
    }


def pull_request(changed: list[str], *, labels=(), head_version="0.50.0", base_version="0.50.0") -> tuple[bool, str]:
    """The decision for a pull request whose diff is `changed`, at the versions given for its head and branch point."""
    versions = {"head": head_version, "branch": base_version}
    return ci_tier.decide(
        "pull_request",
        "base",
        "head",
        list(labels),
        FULL_CI,
        version_at=lambda sha: versions[sha],
        merge_base=lambda base, head: "branch",
        changed_files=lambda event, base, head: changed,
    )


class TierDecisionTests(unittest.TestCase):
    def test_a_product_change_runs_the_quick_tier(self) -> None:
        # Catches a pull request of product code that still runs every system's tests, the VS Code suites and the
        # packaged journeys: the two to three hours per pull request the owner asked to end (12 December 2026).
        full, reason = pull_request([
            "crates/trust-runtime/src/runtime/socket_subsystem.rs",
            "editors/vscode/src/extension.ts",
            "docs/specs/49-tcp-and-udp.md",
            "examples/communication/tcp_client/src/main.st",
            "crates/trust-runtime/Cargo.toml",
        ])
        self.assertFalse(full, reason)
        self.assertIn("quick tier", reason)

    def test_every_other_event_runs_the_full_tier(self) -> None:
        # Catches main's runs after a merge, a merge group or a scheduled run checking only the quick tier: the full
        # suite would then run nowhere.
        for event in ("push", "merge_group", "schedule", "workflow_dispatch"):
            full, reason = ci_tier.decide(event, "", "", [], FULL_CI)
            self.assertTrue(full, event)
            self.assertIn(event, reason)

    def test_the_full_ci_label_runs_the_full_tier(self) -> None:
        # Catches a label that the author adds for a risky change and that changes nothing, and another label that
        # counts as it.
        full, reason = pull_request(["crates/trust-runtime/src/lib.rs"], labels=["full-ci"])
        self.assertTrue(full)
        self.assertIn("full-ci", reason)
        self.assertFalse(pull_request(["crates/trust-runtime/src/lib.rs"], labels=["documentation", "full"])[0])

    def test_a_version_change_runs_the_full_tier(self) -> None:
        # A release's rehearsal and every system's tests run on the release pull request (specification 24). Catches
        # a version bump checked on Linux only.
        full, reason = pull_request(["Cargo.toml", "CHANGELOG.md"], head_version="0.51.0")
        self.assertTrue(full)
        self.assertIn("version", reason)

    def test_a_change_to_ci_or_the_builds_foundations_runs_the_full_tier(self) -> None:
        # Catches a workflow change merged without the jobs it changes having run, and a dependency or toolchain change
        # checked on Linux only (#1181's socket2 broke another workspace's lock, 12 December 2026).
        for path in (
            ".github/workflows/ci.yml",
            ".github/workflows/release.yml",
            ".github/actions/release-files/action.yml",
            ".github/paths/full-ci.txt",
            ".github/required-checks.txt",
            "scripts/ci_tier.py",
            "scripts/ci_changes.py",
            "scripts/release_plan.py",
            "scripts/generate_release_gate_report.py",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/config.toml",
        ):
            full, reason = pull_request(["crates/trust-hir/src/lib.rs", path])
            self.assertTrue(full, path)
            self.assertIn(path, reason)
            self.assertNotIn("trust-hir", reason, "the reason names only the paths that ask for the full tier")

    def test_a_branch_from_before_a_version_bump_changes_no_version(self) -> None:
        # The version is compared with where the pull request branched: catches a branch made before main's bump that
        # would run the full tier for a version it does not change.
        self.assertFalse(pull_request(["crates/trust-ide/src/lib.rs"], head_version="0.50.0", base_version="0.50.0")[0])

    def test_labels_are_a_json_list_of_names(self) -> None:
        # The workflow passes `toJSON(github.event.pull_request.labels.*.name)`, which is `null` or empty outside a
        # pull request. Catches a malformed value read as no label, which would hide a broken workflow expression.
        self.assertEqual(ci_tier.parse_labels('["full-ci", "bug"]'), ["full-ci", "bug"])
        self.assertEqual(ci_tier.parse_labels(""), [])
        self.assertEqual(ci_tier.parse_labels("null"), [])
        with self.assertRaises(ValueError):
            ci_tier.parse_labels('"full-ci"')


class TierCommandTests(unittest.TestCase):
    def run_tier(self, repo: Path, *args: str) -> tuple[int, str, str]:
        output = repo / "github-output"
        output.write_text("")
        printed = io.StringIO()
        previous = os.getcwd()
        os.environ["GITHUB_OUTPUT"] = str(output)
        try:
            os.chdir(repo)
            with redirect_stdout(printed):
                code = ci_tier.main(["--paths-file", str(ROOT / ".github" / "paths" / "full-ci.txt"), *args])
        finally:
            os.chdir(previous)
            del os.environ["GITHUB_OUTPUT"]
        return code, output.read_text(), printed.getvalue()

    def test_the_command_compares_a_real_history_and_writes_its_decision(self) -> None:
        # Catches a decision printed but not written for the workflow, and a comparison that does not see a file
        # changed after the branch point.
        with tempfile.TemporaryDirectory() as holder:
            repo = Path(holder)

            def git(*args: str) -> str:
                return subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True, text=True).stdout.strip()

            git("init", "-q", "-b", "main")
            git("config", "user.email", "ci@example.com")
            git("config", "user.name", "CI")
            (repo / "Cargo.toml").write_text('[workspace.package]\nversion = "0.50.0"\n')
            (repo / "README.md").write_text("start\n")
            git("add", ".")
            git("commit", "-q", "-m", "start")
            base = git("rev-parse", "HEAD")
            git("checkout", "-q", "-b", "work")
            (repo / "README.md").write_text("changed\n")
            git("commit", "-q", "-am", "product")
            quick_head = git("rev-parse", "HEAD")
            (repo / "Cargo.lock").write_text("# lock\n")
            git("add", "Cargo.lock")
            git("commit", "-q", "-m", "dependency")
            full_head = git("rev-parse", "HEAD")

            code, written, _ = self.run_tier(repo, "--event", "pull_request", "--base", base, "--head", quick_head,
                                             "--labels", "[]")
            self.assertEqual((code, written), (0, "full=false\n"))
            code, written, printed = self.run_tier(repo, "--event", "pull_request", "--base", base, "--head", full_head,
                                                   "--labels", "[]")
            self.assertEqual((code, written), (0, "full=true\n"))
            self.assertIn("Cargo.lock", printed)
            code, written, _ = self.run_tier(repo, "--event", "push", "--labels", "null")
            self.assertEqual((code, written), (0, "full=true\n"))


class WorkflowTierTests(unittest.TestCase):
    def test_ci_runs_each_job_in_its_tier(self) -> None:
        # Catches a job of the full tier that a quick pull request still runs, a quick-tier job that waits for the
        # tier or skips, a failed tier decision that skips the full tier (`!cancelled()` and `!= 'false'`), and a new
        # job added to CI without a tier.
        jobs = workflow("ci.yml")["jobs"]
        self.assertEqual(set(jobs), QUICK_JOBS | FULL_JOBS)
        for job_id in FULL_JOBS:
            self.assertEqual((jobs[job_id].get("needs"), jobs[job_id].get("if")), ("tier", FULL_TIER), job_id)
        for job_id in QUICK_JOBS - {"tier", "test", "release-gate-report"}:
            self.assertNotIn("needs", jobs[job_id], job_id)
            self.assertNotIn("tier", jobs[job_id].get("if", ""), job_id)

    def test_the_test_job_runs_linux_on_a_quick_run_and_every_system_on_a_full_run(self) -> None:
        # Catches macOS and Windows on a quick pull request (97 and 86 minutes on main, 12 December 2026), Linux
        # skipped on one, and a failed tier decision that runs Linux only.
        test = workflow("ci.yml")["jobs"]["test"]
        self.assertEqual((test["needs"], test["if"]), ("tier", "${{ !cancelled() }}"))
        self.assertEqual(
            test["strategy"]["matrix"]["os"],
            "${{ needs.tier.outputs.full == 'false' && fromJSON('[\"ubuntu-latest\"]') || "
            "fromJSON('[\"ubuntu-latest\", \"macos-latest\", \"windows-latest\"]') }}",
        )

    def test_the_tier_jobs_decide_from_the_pull_requests_base_head_and_labels(self) -> None:
        # Catches a tier job that compares the wrong commits, a shallow checkout (the merge base would be missing and
        # every pull request would fail its tier), and a label list taken from somewhere the author cannot set.
        for name in ("ci.yml", "salsa-hardening.yml"):
            tier = workflow(name)["jobs"]["tier"]
            self.assertEqual(tier["outputs"]["full"], "${{ steps.tier.outputs.full }}", name)
            checkout, decide = tier["steps"]
            self.assertEqual(checkout["with"]["fetch-depth"], "0", name)
            self.assertEqual(decide["env"], {
                "EVENT": "${{ github.event_name }}",
                "BASE": "${{ github.event.pull_request.base.sha }}",
                "HEAD_SHA": "${{ github.event.pull_request.head.sha || github.sha }}",
                "LABELS": "${{ toJSON(github.event.pull_request.labels.*.name) }}",
            }, name)
            self.assertIn("python3 scripts/ci_tier.py", decide["run"], name)
            self.assertIn("--paths-file .github/paths/full-ci.txt", decide["run"], name)

    def test_salsa_hardenings_gates_follow_the_tier_and_run_on_main_after_each_merge(self) -> None:
        # Catches the two gates on a quick pull request, a failed decision that skips them, and a quick tier whose
        # gates then run nowhere: before the tiers, main's pushes never ran them.
        salsa = workflow("salsa-hardening.yml")
        self.assertEqual(salsa["on"]["push"]["branches"], ["main"])
        for job_id in ("memory-regression", "fuzz-smoke"):
            job = salsa["jobs"][job_id]
            self.assertEqual(job["needs"], "tier", job_id)
            self.assertEqual(
                job["if"],
                "${{ !cancelled() && github.event_name != 'schedule' && needs.tier.outputs.full != 'false' }}",
                job_id,
            )

    def test_the_release_plan_gets_the_labels_and_the_full_tier_paths_and_runs_every_night(self) -> None:
        # Catches a Release plan that cannot see the label `full-ci` (a full-tier pull request would skip its package),
        # one that reads another path list than CI's Tier job, and a nightly package that never starts.
        release = workflow("release.yml")
        self.assertEqual(release["on"]["schedule"], [{"cron": "23 3 * * *"}])
        step = next(step for step in release["jobs"]["plan"]["steps"] if step.get("id") == "plan")
        self.assertEqual(step["env"]["LABELS"], "${{ toJSON(github.event.pull_request.labels.*.name) }}")
        for argument in ('--labels "${LABELS}"', '--schedule-sha "${GITHUB_SHA}"',
                         "--full-ci-paths .github/paths/full-ci.txt"):
            self.assertIn(argument, step["run"])


class GateReportTierTests(unittest.TestCase):
    def run_report(self, run: str | None, statuses: dict[str, str], missing: set[str] = frozenset()) -> tuple[int, dict]:
        """CI's report with its own arguments: `statuses` overrides a job's success, `missing` drops gate markers."""
        arguments = report_arguments()
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            artifacts = base / "artifacts"
            artifacts.mkdir()
            for gate in set(arguments["required"]) - set(missing):
                (artifacts / gate).mkdir()
            command = [sys.executable, str(ROOT / "scripts" / "generate_release_gate_report.py"),
                       "--output-dir", str(base / "report"), "--gate-artifacts-dir", str(artifacts)]
            if run is not None:
                command += ["--run", run]
            command += [item for gate in arguments["required"] for item in ("--required-gate", gate)]
            command += [item for job in arguments["jobs"]
                        for item in ("--job-status", f"{job}={statuses.get(job, 'success')}")]
            command += [item for job in arguments["full_jobs"] for item in ("--full-tier-job", job)]
            command += [item for gate in arguments["full_gates"] for item in ("--full-tier-gate", gate)]
            result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
            report_path = base / "report" / "release-gate-report.json"
            report = json.loads(report_path.read_text()) if report_path.exists() else {}
            return result.returncode, report

    def quick_run(self) -> tuple[dict[str, str], set[str]]:
        """A quick run as GitHub reports it: the full tier's jobs skipped and their markers missing."""
        arguments = report_arguments()
        return {job: "skipped" for job in arguments["full_jobs"]}, set(arguments["full_gates"])

    def test_the_report_names_the_full_tier_as_ci_runs_it(self) -> None:
        # Catches a full-tier job the report would still require on a quick run (every quick pull request would fail),
        # and a quick-tier job the report would let a quick run skip. The markers of the full tier are those of its
        # jobs and of the Test job's macOS and Windows shards.
        arguments = report_arguments()
        self.assertEqual(set(arguments["full_jobs"]), FULL_JOBS)
        self.assertIn("tier", arguments["jobs"])
        expected = {gate for gate in arguments["required"]
                    if any(gate == f"gate-{job}" or gate.startswith(f"gate-{job}-") for job in FULL_JOBS)}
        expected |= {f"gate-test-{system}-{shard}" for system in ("macos-latest", "windows-latest") for shard in range(1, 4)}
        self.assertEqual(set(arguments["full_gates"]), expected)
        for shard in range(1, 4):
            self.assertIn(f"gate-test-ubuntu-latest-{shard}", set(arguments["required"]) - set(arguments["full_gates"]))
        self.assertEqual(arguments["env"]["RUN"], "${{ needs.tier.outputs.full == 'false' && 'quick' || 'full' }}")
        self.assertIn('--run "${RUN}"', arguments["run"])

    def test_a_quick_run_passes_without_the_full_tier(self) -> None:
        # Catches a quick pull request whose report fails for the jobs it was meant to skip.
        statuses, missing = self.quick_run()
        code, report = self.run_report("quick", statuses, missing)
        self.assertEqual((code, report["verdict"], report["run"]), (0, "PASS", "quick"), report)

    def test_a_quick_run_fails_on_a_full_tier_job_that_ran_and_did_not_pass(self) -> None:
        # Catches a quick run that hides a failure: a full-tier job runs on a quick run only when something went wrong.
        for status in ("failure", "cancelled", ""):
            with self.subTest(status=status):
                statuses, missing = self.quick_run()
                statuses["vscode-extension"] = status
                code, report = self.run_report("quick", statuses, missing)
                self.assertNotEqual(code, 0, report)
                self.assertEqual(report["failed_jobs"], ["vscode-extension"])

    def test_a_quick_run_still_needs_the_quick_tier(self) -> None:
        # Catches a quick run that passes without Linux's tests, with a skipped Clippy, or after a failed tier decision.
        statuses, missing = self.quick_run()
        code, report = self.run_report("quick", statuses, missing | {"gate-test-ubuntu-latest-3"})
        self.assertNotEqual(code, 0, report)
        self.assertEqual(report["missing_required_gate_artifacts"], ["gate-test-ubuntu-latest-3"])
        for job in ("clippy", "tier"):
            with self.subTest(job=job):
                statuses, missing = self.quick_run()
                statuses[job] = "skipped" if job == "clippy" else "failure"
                code, report = self.run_report("quick", statuses, missing)
                self.assertNotEqual(code, 0, report)
                self.assertEqual(report["failed_jobs"], [job])

    def test_a_full_run_needs_every_job_and_every_gate(self) -> None:
        # Catches main's run, or a run without `--run`, passing with a skipped full-tier job or a missing marker.
        for run in ("full", None):
            with self.subTest(run=run):
                code, report = self.run_report(run, {"hmi-screen-tests": "skipped"})
                self.assertNotEqual(code, 0, report)
                self.assertEqual(report["failed_jobs"], ["hmi-screen-tests"])
                code, report = self.run_report(run, {}, {"gate-test-windows-latest-2"})
                self.assertNotEqual(code, 0, report)
                self.assertEqual(report["missing_required_gate_artifacts"], ["gate-test-windows-latest-2"])
                code, report = self.run_report(run, {})
                self.assertEqual((code, report["verdict"]), (0, "PASS"), report)

    def test_a_full_tier_name_that_names_no_gate_or_job_is_refused(self) -> None:
        # Catches a misspelt full-tier name, which would let a quick run skip nothing and hide the typo.
        with tempfile.TemporaryDirectory() as directory:
            result = subprocess.run(
                [sys.executable, str(ROOT / "scripts" / "generate_release_gate_report.py"), "--output-dir", directory,
                 "--gate-artifacts-dir", directory, "--required-gate", "gate-fmt", "--job-status", "fmt=success",
                 "--run", "quick", "--full-tier-gate", "gate-fmtt"],
                capture_output=True, text=True,
            )
        self.assertEqual(result.returncode, 2, result.stdout)
        self.assertIn("gate-fmtt", result.stdout)


if __name__ == "__main__":
    unittest.main()
