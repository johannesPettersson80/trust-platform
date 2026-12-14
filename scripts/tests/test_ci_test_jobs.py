"""CI's native Test jobs run each system's suite in shards that build once, a failed test runs once
more without the whole suite, and the Windows job keeps a dump of every crashing process
(specification 22, "CI reliability and release-gate artifact contract"). Like the release workflow's
tests, these read the workflow's text."""

from __future__ import annotations

import re
import tomllib
import unittest

import yaml

from scripts.tests.test_ci_tier import report_arguments
from scripts.tests.test_release_workflow import CI, ROOT, jobs, step_texts, steps

SUITE = "Run the shard's tests"
SYSTEMS = ("ubuntu-latest", "macos-latest", "windows-latest")


class CiTestJobTests(unittest.TestCase):
    def setUp(self) -> None:
        self.job = jobs(CI.read_text(encoding="utf-8"))["test"]
        self.parsed = yaml.safe_load(CI.read_text(encoding="utf-8"))["jobs"]["test"]

    def test_each_system_runs_its_suite_in_shards_that_together_run_every_test(self) -> None:
        # Catches a shard dropped from the matrix while the partition still counts it: a third of the
        # tests would run on no system, and every shard would still pass. Also catches a partition that
        # does not follow the job's shard, which would run one third three times and the rest never.
        shards = int(self.parsed["env"]["TEST_SHARDS"])
        matrix = self.parsed["strategy"]["matrix"]
        self.assertEqual(matrix["shard"], list(range(1, shards + 1)))
        self.assertNotIn("exclude", matrix)
        self.assertNotIn("include", matrix)
        self.assertEqual(self.parsed["env"]["TEST_SHARD"], "${{ matrix.shard }}")
        self.assertIn("${{ matrix.shard }}", self.parsed["name"])
        self.assertIn(
            'command+=(--partition "slice:${TEST_SHARD}/${TEST_SHARDS}" --retries 1)', steps(self.job)[SUITE]
        )

    def test_a_failed_test_runs_once_more_and_the_suite_never_twice(self) -> None:
        # Catches the second attempt of the whole suite back: after one failed test it ran every test
        # again, which doubled the job (#1196's Windows job, 13 December 2026). Also catches a retry that
        # names no flaky test, which would hide it as the suite's second attempt did (G81, G454), and a
        # shard whose verdict the record changes.
        suite = steps(self.job)[SUITE]
        for retrying in ("for attempt", "attempt ${attempt}", "retrying once"):
            self.assertNotIn(retrying, suite)
        self.assertIn('"${PYTHON_BIN}" scripts/ci_flaky_tests.py --log "${LOG_PATH}"', suite)
        self.assertIn('--record "gate-artifacts/test-${{ matrix.os }}-${{ matrix.shard }}-flaky.txt"', suite)
        self.assertLess(suite.index("scripts/run_with_progress.py"), suite.index("scripts/ci_flaky_tests.py"))
        self.assertIn('-- "${command[@]}" || status=$?', suite)
        self.assertTrue(suite.rstrip().endswith('exit "${status}"'), suite[-200:])
        for upload in ("Upload test suite log", "Upload test suite log (second attempt)"):
            self.assertIn("gate-artifacts/test-${{ matrix.os }}-${{ matrix.shard }}-flaky.txt", steps(self.job)[upload])

    def test_each_step_that_runs_once_runs_in_one_shard(self) -> None:
        # Catches a step that runs once in every shard: three OpenOT comparisons, three doc test builds and
        # three mesh TLS gates with their own builds, on every system; and one that runs in no shard and
        # tests nothing. The comparison runs in the first shard, the doc tests in the second, and the
        # mesh TLS gate, after the free disk it shows, in the third.
        expected = {
            "OpenOT scan-overhead comparison, run once": "matrix.os != 'windows-latest' && matrix.shard == 1",
            "Doc tests with checked compile-fail codes": "matrix.os == 'ubuntu-latest' && matrix.shard == 2",
            "Free disk before the mesh TLS stability gate": "matrix.os == 'ubuntu-latest' && matrix.shard == 3",
            "Mesh TLS stability gate": "matrix.shard == 3",
        }
        for name, condition in expected.items():
            self.assertIn(f"if: ${{{{ {condition} }}}}", steps(self.job)[name], name)

    def test_each_build_keeps_cargos_timing_report_with_the_log(self) -> None:
        # Catches the evidence of where the build's time goes lost: the build without `--timings`, or a
        # log upload without its report, would leave the next build change to a guess (specification 22).
        build = steps(self.job)["Run cargo build --all-targets (retry once on transient failure)"]
        report = "gate-artifacts/test-${{ matrix.os }}-${{ matrix.shard }}-build-timings.html"
        self.assertIn("build_command=(cargo build --all-targets --timings)", build)
        self.assertIn(f'cp target/cargo-timings/cargo-timing.html \\\n                "{report}"', build)
        self.assertLess(build.index("cp target/cargo-timings/cargo-timing.html"), build.index("exit 0"))
        for upload in ("Upload test suite log", "Upload test suite log (second attempt)"):
            self.assertIn(report, steps(self.job)[upload], upload)

    def test_the_report_requires_every_shard_of_every_system(self) -> None:
        # Catches a shard whose gate marker the report does not require: a shard that never ran, or whose
        # marker was lost, would pass the run. The shards of macOS and Windows are the full tier's, and a
        # quick run needs Linux's three.
        shards = range(1, int(self.parsed["env"]["TEST_SHARDS"]) + 1)
        expected = {f"gate-test-{system}-{shard}" for system in SYSTEMS for shard in shards}
        arguments = report_arguments()
        self.assertEqual({gate for gate in arguments["required"] if gate.startswith("gate-test-")}, expected)
        self.assertEqual(
            {gate for gate in arguments["full_gates"] if gate.startswith("gate-test-")},
            {gate for gate in expected if not gate.startswith("gate-test-ubuntu-latest-")},
        )
        marker = steps(self.job)["Upload gate marker"]
        self.assertIn("name: gate-test-${{ matrix.os }}-${{ matrix.shard }}", marker)
        self.assertIn("path: gate-artifacts/test-${{ matrix.os }}-${{ matrix.shard }}.txt", marker)

    def test_every_crate_builds_once_with_warnings_denied(self) -> None:
        # Catches a Test job that lets a warning through on macOS or Windows, and a step that builds
        # with other compiler flags: the separate trust-runtime check compiled the crate and its
        # dependencies a second time, 1.5, 3.5 and 14 minutes on Linux, macOS and Windows.
        self.assertRegex(self.job, r"(?m)^    env:\n      RUSTFLAGS: -Dwarnings$")
        for text in step_texts(self.job):
            self.assertNotIn("RUSTFLAGS", text)

    def test_every_system_runs_each_programs_tests_in_parallel(self) -> None:
        # Catches a system's whole suite made serial again: Windows ran one test at a time from
        # February 2026, with no recorded reason, which was 56 minutes of #268's 98-minute Windows
        # job (5 November 2026); its trust-runtime unit tests alone took 610 s, against 171 s in
        # parallel on Linux. A test that measures time takes its program's measurement lock instead.
        self.assertNotIn("--test-threads", steps(self.job)[SUITE])

    def test_the_suite_runs_under_nextest_and_each_measuring_test_runs_alone(self) -> None:
        # Catches the suite back on `cargo test`, which runs the programs one after another (#271's
        # suites took 23 to 43 minutes, most of it waiting on single programs), and a test that measures
        # time without its override, which would run beside the tests of every other program
        # (specification 22).
        suite = steps(self.job)[SUITE]
        self.assertIn("cargo nextest run --all-targets --no-fail-fast --profile ci", suite)
        self.assertNotIn("cargo test", suite)
        self.assertIn("cargo install cargo-nextest --version", steps(self.job)["Install cargo-nextest"])
        config = (ROOT / ".config" / "nextest.toml").read_text(encoding="utf-8")
        for measuring in (
            "ci_clean_setup_first_passing_test_is_under_ten_minutes",
            "single_test_feedback_is_under_two_seconds_for_small_project",
            "run_all_tests_scales_roughly_linearly_for_small_projects",
            "binary(web_ide_performance_gate)",
            # The scan supervisor's watchdog tests time real cycles (G56).
            "binary(concurrency_supervisor)",
            # So do the debugger's pause tests, against a 20 ms watchdog (G58).
            "binary(debug_pause_watchdog) | binary(debug_pause_watchdog_trace_cases)",
            # The hung-driver tests time the supervisor's record of a hang (G74).
            "binary(failure_injection_hung_driver_watchdog)",
            # Accelerated scans against a 200 ms real-time watchdog (G74).
            "binary(simulation_workflow) & test(=accelerated_clock_keeps_watchdog_semantics)",
            # The OpenOT scan-overhead comparison (W68).
            "binary(openot_scan_timing)",
        ):
            self.assertIn(measuring, config)
        self.assertEqual(config.count('threads-required = "num-test-threads"'), 7)

    def test_a_test_whose_child_outlives_it_fails(self) -> None:
        # Catches a leak reported only as a note again: a test's child kept running after it, beside
        # the tests after it, and passed with `LEAK` in every Linux and macOS summary for a month
        # (W71). nextest 0.9.152, which the job installs, failed such a test with this setting and
        # passed one whose child ended 0.2 s after it (W72 with 0.9.140, W73, specification 22).
        profile = tomllib.loads((ROOT / ".config" / "nextest.toml").read_text(encoding="utf-8"))
        self.assertEqual(
            profile["profile"]["ci"].get("leak-timeout"),
            {"period": "500ms", "result": "fail"},
        )

    def test_every_suite_runs_under_a_nextest_that_keeps_a_tests_pipe_from_its_siblings(self) -> None:
        # Catches a nextest older than 0.9.145 again. The standard library sets close-on-exec on a pipe
        # only after it creates the pipe on macOS, and an older nextest let a test spawned in between
        # inherit the other test's output pipe; the other test then failed as leaky. The first test of
        # #1077's macOS suite, which spawns nothing, failed so and cost a whole suite retry (W73;
        # nextest #3553). Also catches the two workflows that run the suite on different versions.
        versions = set()
        for workflow in (CI, ROOT / ".github" / "workflows" / "web-ide-performance.yml"):
            found = re.findall(
                r"cargo install cargo-nextest --version (\d+)\.(\d+)\.(\d+) --locked",
                workflow.read_text(encoding="utf-8"),
            )
            self.assertEqual(len(found), 1, f"{workflow.name} installs nextest once")
            versions.add(tuple(int(part) for part in found[0]))
        self.assertEqual(len(versions), 1, "both workflows install the same nextest")
        self.assertGreaterEqual(versions.pop(), (0, 9, 145))

    def test_the_ci_timing_probes_run_alone_and_their_figures_stay_in_the_log(self) -> None:
        # Catches a profile that drops a passing probe's figures: the probes assert their bounds on
        # Linux x86-64 only and record them on every other system (specification 22, G654), so the
        # log is where a Windows or macOS run's figures are read.
        profile = tomllib.loads((ROOT / ".config" / "nextest.toml").read_text(encoding="utf-8"))
        overrides = [
            override
            for override in profile["profile"]["ci"]["overrides"]
            if "test(=ci_single_test_feedback_is_under_two_seconds_for_small_project)"
            in override["filter"]
        ]
        self.assertEqual(len(overrides), 1, "the probes have one override")
        for probe in (
            "ci_clean_setup_first_passing_test_is_under_ten_minutes",
            "ci_run_all_tests_scales_roughly_linearly_for_small_projects",
        ):
            self.assertIn(f"test(={probe})", overrides[0]["filter"])
        self.assertEqual(overrides[0].get("threads-required"), "num-test-threads")
        self.assertEqual(overrides[0].get("success-output"), "final")

    def test_the_scan_overhead_comparison_runs_alone_and_its_figures_stay_in_the_log(self) -> None:
        # Catches the OpenOT scan-overhead comparison beside other tests again: a loaded runner failed
        # it on #1025 (5 December 2026, W68), and on the builder it went wrong only beside load. Also
        # catches a profile that drops a passing run's figures, which specification 33 asks to report
        # for every window.
        profile = tomllib.loads((ROOT / ".config" / "nextest.toml").read_text(encoding="utf-8"))
        overrides = [
            override
            for override in profile["profile"]["ci"]["overrides"]
            if override["filter"] == "binary(openot_scan_timing)"
        ]
        self.assertEqual(len(overrides), 1, "the comparison has one override")
        self.assertEqual(overrides[0].get("threads-required"), "num-test-threads")
        self.assertEqual(overrides[0].get("success-output"), "final")

    def test_the_scan_overhead_comparison_runs_once_after_the_suite(self) -> None:
        # Catches the comparison back in the suite's two attempts, where a passing second attempt hid
        # its failure on #1025 (5 December 2026, W68), which specification 33 forbids (G454); a step
        # that retries it; a step that passes when its filter selects no test, as the mesh TLS gate
        # passed for months without testing anything; and a step that skips Linux or macOS.
        suite = steps(self.job)[SUITE]
        self.assertIn("command+=(-E 'not binary(openot_scan_timing)')", suite)
        self.assertEqual(suite.count("command+=(-E"), 1)
        self.assertLess(
            suite.index("command=(cargo nextest run --all-targets --no-fail-fast --profile ci)"),
            suite.index("command+=(-E 'not binary(openot_scan_timing)')"),
        )
        names = list(steps(self.job))
        comparison = steps(self.job)["OpenOT scan-overhead comparison, run once"]
        self.assertEqual(
            names.index("OpenOT scan-overhead comparison, run once"),
            names.index(SUITE) + 1,
        )
        self.assertIn(
            "command=(cargo nextest run --all-targets --no-fail-fast --profile ci "
            "-E 'binary(openot_scan_timing)')",
            comparison,
        )
        self.assertRegex(
            comparison, r"(?m)^        if: \$\{\{ matrix.os != 'windows-latest' && matrix.shard == 1 \}\}$"
        )
        for retrying in ("for attempt", "until ", "while ", "--retries", "--no-tests", "|| true"):
            self.assertNotIn(retrying, comparison)

    def test_the_build_fits_its_budget_on_every_system(self) -> None:
        # Catches the Ubuntu build back on one job: it took 1,339 s against 862 s with two jobs (probe run
        # 42251508042) and ran out of its 1,800 s in a third of main's runs of 6 November 2026; and a macOS
        # budget of 30 minutes, which a macOS build exceeded on main the same day (run 42202513941).
        build = steps(self.job)["Run cargo build --all-targets (retry once on transient failure)"]
        self.assertIn("build_command+=(--jobs 2)", build)
        self.assertNotIn("--jobs 1", build)
        self.assertRegex(build, r'"macos-latest" \]\]; then\n(?:\s*#[^\n]*\n)*\s*build_budget=2700')
        self.assertIn("--build-jobs 2", steps(self.job)[SUITE])

    def test_the_linux_job_frees_what_it_does_not_use_and_shows_the_disk_before_the_gate(self) -> None:
        # Catches a cleanup back to .NET, /opt/ghc and Android only, which left 98 GB free: three runs of
        # 23 November 2026 ran out of it (#741 and #742 in the mesh TLS gate's build, #743 in the suite,
        # where the runner crashed writing its log; checklist G287). Specification 22: before the build
        # the Linux job removes the preinstalled toolchains it does not use, and it prints the free disk
        # before the gate.
        names = list(steps(self.job))
        free = steps(self.job)["Free disk space on ubuntu runners"]
        for folder in (
            "/usr/share/dotnet",
            "/opt/ghc",
            "/usr/local/lib/android",
            "/usr/local/.ghcup",
            "/opt/hostedtoolcache",
            "/usr/share/swift",
            "/usr/local/share/boost",
            "/usr/lib/jvm",
        ):
            self.assertIn(folder, free)
        self.assertIn("docker image prune --all --force", free)
        self.assertLess(
            names.index("Free disk space on ubuntu runners"),
            names.index("Run cargo build --all-targets (retry once on transient failure)"),
        )
        disk = names.index("Free disk before the mesh TLS stability gate")
        self.assertEqual(disk + 1, names.index("Mesh TLS stability gate"))
        self.assertIn("df -h /", steps(self.job)["Free disk before the mesh TLS stability gate"])

    def test_the_suite_builds_a_proc_macro_as_the_build_did(self) -> None:
        # Catches the suite's `cargo test` building the workspace's proc macros a second time.
        # Cargo gave trust-plc-macros the profile's line tables in `cargo build --all-targets` and
        # none in `cargo test`, so the suite built the macro again with every crate after it. On
        # main that was 7 small crates, but with trust-sim on trust-plc (#749, 23 November 2026)
        # it was every trust-runtime test binary, about 20 GB, and the Linux runner ran out of
        # disk three times (checklist G291). Specification 22: the build overrides' debug info is
        # off in every profile, so both commands build one proc macro.
        workflow = CI.read_text(encoding="utf-8")
        self.assertRegex(workflow, r'(?m)^env:\n(?:  .*\n)*  CARGO_PROFILE_DEV_BUILD_OVERRIDE_DEBUG: "false"$')

    def test_the_mesh_tls_gate_is_the_last_cargo_step(self) -> None:
        # Catches the gate's own variant of trust-runtime built before the full suite, which then
        # compiled seven crates again: 14.5 minutes on Linux and 21 on macOS (main, 4 November 2026).
        names = list(steps(self.job))
        mesh = names.index("Mesh TLS stability gate")
        self.assertGreater(mesh, names.index(SUITE))
        self.assertGreater(mesh, names.index("Doc tests with checked compile-fail codes"))
        for name in names[mesh + 1 :]:
            self.assertNotRegex(steps(self.job)[name], r"\bcargo\b", name)

    def test_windows_keeps_a_minidump_of_every_crashing_process_from_before_the_build(self) -> None:
        # Catches a Windows job that keeps no dump: #313's test process crashed with 0xc0000005, the
        # suite's second attempt passed, and nothing named the faulting code (G81); and dumps switched
        # on after the suite, which keep none of its crashes; and a Windows Error Reporting dialog, which
        # would hold a crashed test until the suite's two-hour limit, since nextest's ci profile gives a
        # test no timeout of its own. Specification 22: a minidump (`DumpType` 1) of every process that
        # crashes during the job, the 20 newest (`DumpCount`), without a dialog (`DontShowUI`).
        names = list(steps(self.job))
        keep = steps(self.job)["Keep a dump of every crashing process (Windows)"]
        self.assertIn("if: ${{ matrix.os == 'windows-latest' }}", keep)
        self.assertIn(r"HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps", keep)
        self.assertIn(r'-Name DumpFolder -Value "$env:RUNNER_TEMP\crash-dumps"', keep)
        self.assertIn("-Name DumpType -Value 1 -PropertyType DWord", keep)
        self.assertIn("-Name DumpCount -Value 20 -PropertyType DWord", keep)
        self.assertIn(
            r'"HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting" -Name DontShowUI -Value 1 -PropertyType DWord',
            keep,
        )
        self.assertLess(
            names.index("Keep a dump of every crashing process (Windows)"),
            names.index("Run cargo build --all-targets (retry once on transient failure)"),
        )

    def test_the_build_and_the_suite_start_where_their_crashes_reach_windows_error_reporting(self) -> None:
        # Catches the build or the suite started straight from the step's shell: their processes inherit
        # the runner's SEM_NOGPFAULTERRORBOX, Windows then never hands a crash to Windows Error Reporting,
        # and no dump is kept (G81b, probe run 42747857506: error mode 0x3 in every step and no dump, but
        # a dump once the command's error mode lost the flag). And a Windows job that does not run
        # run_with_progress.py's self-test, which fails when its command keeps the flag, before the
        # build, or lets that test fail without failing the job: the dumps would stop without a sign.
        names = list(steps(self.job))
        build = "Run cargo build --all-targets (retry once on transient failure)"
        for name in (build, SUITE):
            self.assertIn("scripts/run_with_progress.py", steps(self.job)[name], name)
        check_name = "Check that the build's and the suite's crashes reach Windows Error Reporting (Windows)"
        check = steps(self.job)[check_name]
        self.assertIn("if: ${{ matrix.os == 'windows-latest' }}", check)
        self.assertIn("run: python scripts/run_with_progress.py --self-test", check)
        self.assertNotIn("continue-on-error", check)
        self.assertLess(names.index(check_name), names.index(build))

    def test_after_the_tests_windows_names_each_crash_and_keeps_the_dumps_even_in_a_green_job(self) -> None:
        # Catches the report or the upload skipped in a job that passed (`always()` lost), when the
        # suite's second attempt hid the crash, as in #313; a report that names no faulting frame; a
        # run without a warning, where nobody would open the artifact of a green job; and an upload of
        # another folder than the one Windows Error Reporting writes to. Specification 22: `cdb` names
        # the exception, faulting module and stack of the first five dumps, and the dumps with those
        # reports are the artifact `crash-dumps-windows-latest`.
        names = list(steps(self.job))
        suite = names.index(SUITE)
        report = steps(self.job)["Name the faulting frame of each crash dump (Windows)"]
        self.assertGreater(names.index("Name the faulting frame of each crash dump (Windows)"), suite)
        self.assertIn("if: ${{ always() && matrix.os == 'windows-latest' }}", report)
        self.assertIn(r'Get-ChildItem "$env:RUNNER_TEMP\crash-dumps" -Filter *.dmp', report)
        self.assertIn("Select-Object -First 5", report)
        self.assertIn('-logo $report -c "!analyze -v; .ecxr; kb 40; q"', report)
        self.assertIn("Join-Path $dump.DirectoryName", report)
        self.assertIn("::warning title=Crash dumps::", report)
        upload = steps(self.job)["Upload crash dumps (Windows)"]
        self.assertGreater(
            names.index("Upload crash dumps (Windows)"),
            names.index("Name the faulting frame of each crash dump (Windows)"),
        )
        self.assertIn("if: ${{ always() && matrix.os == 'windows-latest' }}", upload)
        self.assertIn("name: crash-dumps-${{ matrix.os }}", upload)
        self.assertIn("path: ${{ runner.temp }}/crash-dumps/", upload)
        self.assertIn("if-no-files-found: ignore", upload)

    def test_no_crash_dump_step_fails_the_job_and_a_failed_upload_is_tried_once_more(self) -> None:
        # Catches a dump step that turns a job whose tests passed red, for a failed upload or a runner
        # without cdb (specification 22: the dumps are evidence, and the job's verdict is its tests'); a
        # symbol download that hangs and holds the job until GitHub's six-hour limit (cdb gets 15
        # minutes); and dumps lost to one failed upload, which the test log's upload already survives
        # (G107).
        self.assertIn("timeout-minutes: 15", steps(self.job)["Name the faulting frame of each crash dump (Windows)"])
        for name in (
            "Keep a dump of every crashing process (Windows)",
            "Name the faulting frame of each crash dump (Windows)",
            "Upload crash dumps (Windows)",
            "Upload crash dumps (Windows, second attempt)",
        ):
            self.assertIn("continue-on-error: true", steps(self.job)[name], name)
        self.assertIn("id: crash-dumps", steps(self.job)["Upload crash dumps (Windows)"])
        second = steps(self.job)["Upload crash dumps (Windows, second attempt)"]
        self.assertIn(
            "if: ${{ always() && matrix.os == 'windows-latest' && steps.crash-dumps.outcome == 'failure' }}", second
        )
        self.assertIn("name: crash-dumps-${{ matrix.os }}", second)
        self.assertIn("overwrite: true", second)
        self.assertIn("path: ${{ runner.temp }}/crash-dumps/", second)


if __name__ == "__main__":
    unittest.main()
