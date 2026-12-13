#!/usr/bin/env python3
"""Name the tests of a CI test shard that passed only on their retry (specification 22, "CI
reliability and release-gate artifact contract").

The Test jobs run their shard of the suite under cargo-nextest, which runs a failed test once more.
A test that fails and then passes is flaky: nextest passes the run and lists the test as `FLAKY` in
its summary. This script writes those tests to a record that the job uploads with its log and adds a
warning to the run for each, so that a flaky test is seen and fixed instead of hidden by its retry.
It is evidence, not a verdict: it never fails the job, whose verdict stays its tests'.
"""

from __future__ import annotations

import argparse
import re
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")
# `   FLAKY 2/2 [   0.007s] (2/3) flakyprobe::probe fails_once_then_passes` (nextest 0.9.152)
FLAKY = re.compile(r"^\s*FLAKY \d+/\d+ \[\s*[\d.]+s\]\s+(?:\(\S+\)\s+)?(?P<binary>\S+)\s+(?P<test>\S+)\s*$")
# `     Summary [   0.037s] 3 tests run: 2 passed (1 flaky), 1 failed, 0 skipped`
SUMMARY = re.compile(r"^\s*Summary \[")
FLAKY_COUNT = re.compile(r"\b(?P<count>\d+) flaky\b")


def flaky_tests(log: str) -> tuple[list[str], int]:
    """The flaky tests that the log's summary lists, and the number its summary line counts."""
    tests: list[str] = []
    counted = 0
    for raw in log.splitlines():
        line = ANSI.sub("", raw)
        found = FLAKY.match(line)
        if found:
            tests.append(f"{found['binary']} {found['test']}")
        elif SUMMARY.match(line):
            count = FLAKY_COUNT.search(line)
            counted = int(count["count"]) if count else 0
    return tests, counted


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Name the tests that passed only on their retry.")
    parser.add_argument("--log", type=Path, required=True, help="the shard's test log")
    parser.add_argument("--record", type=Path, required=True, help="the file that lists the flaky tests")
    parser.add_argument("--label", required=True, help="the shard, as the warnings name it")
    args = parser.parse_args(argv)
    try:
        log = args.log.read_text(encoding="utf-8", errors="replace")
    except OSError as error:
        print(f"::warning title=Flaky tests::{args.label}: the log {args.log} cannot be read: {error}")
        return 0
    tests, counted = flaky_tests(log)
    if counted != len(tests):
        print(
            f"::warning title=Flaky tests::{args.label}: nextest counted {counted} flaky test(s), "
            f"and its summary names {len(tests)}"
        )
    if not tests:
        print(f"{args.label}: no test passed only on its retry")
        return 0
    args.record.parent.mkdir(parents=True, exist_ok=True)
    args.record.write_text("".join(f"{test}\n" for test in tests), encoding="utf-8")
    for test in tests:
        print(f"::warning title=Flaky test::{args.label}: {test} failed, then passed on its retry")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
