"""The Test jobs name each test that passed only on its retry (specification 22, "CI reliability and
release-gate artifact contract"). The log below is nextest 0.9.152's, the version CI installs, in
colour as CI runs it: three tests, one passing, one failing once and then passing, and one failing
both times."""

from __future__ import annotations

import contextlib
import io
import shutil
import tempfile
import unittest
from pathlib import Path

from scripts.ci_flaky_tests import flaky_tests, main

LOG = "\n".join(
    (
        "\x1b[32;1m    Starting\x1b[0m \x1b[1m3\x1b[0m tests across \x1b[1m2\x1b[0m binaries",
        "\x1b[32;1m        PASS\x1b[0m [   0.005s] (1/3) \x1b[35;1mflakyprobe::probe\x1b[0m \x1b[34;1malways_passes\x1b[0m",
        "\x1b[35;1m  TRY 1 FAIL\x1b[0m [   0.005s] (───) \x1b[35;1mflakyprobe::probe\x1b[0m"
        " \x1b[34;1mfails_once_then_passes\x1b[0m",
        "    test fails_once_then_passes ... FAILED",
        "\x1b[35;1m  TRY 1 FAIL\x1b[0m [   0.006s] (───) \x1b[35;1mflakyprobe::probe\x1b[0m \x1b[34;1malways_fails\x1b[0m",
        "    test always_fails ... FAILED",
        "\x1b[33;1m  TRY 2 PASS\x1b[0m [   0.007s] (2/3) \x1b[35;1mflakyprobe::probe\x1b[0m"
        " \x1b[34;1mfails_once_then_passes\x1b[0m",
        "\x1b[31;1m  TRY 2 FAIL\x1b[0m [   0.007s] (3/3) \x1b[35;1mflakyprobe::probe\x1b[0m \x1b[34;1malways_fails\x1b[0m",
        "    test always_fails ... FAILED",
        "\x1b[31;1m     Summary\x1b[0m [   0.037s] \x1b[1m3\x1b[0m tests run: \x1b[1m2\x1b[0m \x1b[32;1mpassed\x1b[0m"
        " (\x1b[1m1\x1b[0m \x1b[33;1mflaky\x1b[0m), \x1b[1m1\x1b[0m \x1b[31;1mfailed\x1b[0m,"
        " \x1b[1m0\x1b[0m \x1b[33;1mskipped\x1b[0m",
        "\x1b[33;1m   FLAKY 2/2\x1b[0m [   0.007s] (2/3) \x1b[35;1mflakyprobe::probe\x1b[0m"
        " \x1b[34;1mfails_once_then_passes\x1b[0m",
        "\x1b[31;1m  TRY 2 FAIL\x1b[0m [   0.007s] (3/3) \x1b[35;1mflakyprobe::probe\x1b[0m \x1b[34;1malways_fails\x1b[0m",
    )
)

# A green shard of main's Linux suite (13 December 2026): slow tests, no flaky one.
GREEN = "     Summary [1937.854s] 21092 tests run: 21092 passed (16 slow), 23 skipped\n"


class FlakyTestsTests(unittest.TestCase):
    def folder(self) -> Path:
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, folder)
        return folder

    def run_script(self, log: str) -> tuple[int, str, Path]:
        folder = self.folder()
        (folder / "test.log").write_text(log, encoding="utf-8")
        record = folder / "gate-artifacts" / "flaky.txt"
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            code = main(["--log", str(folder / "test.log"), "--record", str(record), "--label", "ubuntu-latest shard 2"])
        return code, output.getvalue(), record

    def test_a_test_that_passed_on_its_retry_is_named_once_through_the_colour_codes(self) -> None:
        # Catches a flaky test hidden by its retry: nextest passes the run, and without this record
        # nothing would show that the test failed once. Also catches a pattern that the colour codes
        # of CI's log break, and a test named for its TRY lines as well as its summary line.
        self.assertEqual(flaky_tests(LOG), (["flakyprobe::probe fails_once_then_passes"], 1))

    def test_a_test_that_failed_its_retry_too_is_not_called_flaky(self) -> None:
        # Catches a record that calls a real failure flaky: `always_fails` failed both tries, and the
        # shard fails on it.
        tests, _ = flaky_tests(LOG)
        self.assertNotIn("flakyprobe::probe always_fails", tests)
        self.assertNotIn("flakyprobe::probe always_passes", tests)

    def test_the_record_and_a_warning_name_each_flaky_test(self) -> None:
        # Catches a flaky test that only the uploaded record names, which nobody opens on a green run:
        # the run's page shows a warning for it.
        code, output, record = self.run_script(LOG)
        self.assertEqual(code, 0)
        self.assertEqual(record.read_text(encoding="utf-8"), "flakyprobe::probe fails_once_then_passes\n")
        self.assertIn(
            "::warning title=Flaky test::ubuntu-latest shard 2: flakyprobe::probe fails_once_then_passes "
            "failed, then passed on its retry",
            output,
        )
        self.assertNotIn("title=Flaky tests::", output)

    def test_a_shard_without_a_flaky_test_writes_no_record_and_warns_of_nothing(self) -> None:
        # Catches a warning on every green shard, which would teach everyone to ignore the warnings.
        code, output, record = self.run_script(GREEN)
        self.assertEqual(code, 0)
        self.assertFalse(record.exists())
        self.assertNotIn("::warning", output)

    def test_a_summary_that_counts_more_flaky_tests_than_it_names_warns(self) -> None:
        # Catches a nextest whose summary lines changed form: the record would stop naming flaky
        # tests without a sign, and the retries would hide them again.
        changed = LOG.replace("   FLAKY 2/2", "   FLAKY-RETRY 2/2")
        code, output, record = self.run_script(changed)
        self.assertEqual(code, 0)
        self.assertFalse(record.exists())
        self.assertIn("::warning title=Flaky tests::ubuntu-latest shard 2: nextest counted 1 flaky test(s)", output)

    def test_a_log_that_cannot_be_read_warns_and_never_fails_the_job(self) -> None:
        # Catches the record failing a shard whose tests passed: it is evidence, and the job's verdict
        # is its tests'.
        folder = self.folder()
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            code = main(["--log", str(folder / "missing.log"), "--record", str(folder / "flaky.txt"), "--label", "x"])
        self.assertEqual(code, 0)
        self.assertIn("::warning title=Flaky tests::x: the log", output.getvalue())


if __name__ == "__main__":
    unittest.main()
