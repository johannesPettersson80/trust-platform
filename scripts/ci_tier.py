#!/usr/bin/env python3
"""Whether a run checks the quick or the full tier (specification 22, "Pull-request tiers").

A pull request runs the quick tier unless it changes the workspace version from the version where it branched (a
release), changes a path of `.github/paths/full-ci.txt` (the workflows, the scripts that choose, plan and report their
checks, `Cargo.lock`, `rust-toolchain.toml` and the cargo configuration), or carries the label `full-ci`. Every other
event, a push to `main`, a merge group, a scheduled or a manual run, runs the full tier.

Usage, in a job whose checkout has the full history (`fetch-depth: 0`):

    python3 scripts/ci_tier.py --event "$EVENT" --base "$BASE" --head "$HEAD" --labels "$LABELS" \\
        --paths-file .github/paths/full-ci.txt

`--labels` is the JSON list of the pull request's label names, as the event that started the run names them. Prints
the reason and writes `full=true` or `full=false` to `$GITHUB_OUTPUT`. A failing `git` command fails the script; the
workflow then runs the full tier, since its full-tier jobs run whenever the tier job did not succeed.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path
from typing import Callable, Sequence

try:
    from scripts import ci_changes
except ModuleNotFoundError:  # Direct `python scripts/...` execution.
    import ci_changes  # type: ignore[no-redef]

# The label that asks for the full tier on a pull request.
LABEL = "full-ci"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def version_at(sha: str) -> str:
    """The workspace version at `sha`."""
    return tomllib.loads(git("show", f"{sha}:Cargo.toml"))["workspace"]["package"]["version"]


def merge_base(base: str, head: str) -> str:
    """The commit where `head` branched from `base`'s history."""
    return git("merge-base", base, head).strip()


def decide(
    event: str,
    base: str,
    head: str,
    labels: Sequence[str],
    patterns: Sequence[str],
    *,
    version_at: Callable[[str], str] = version_at,
    merge_base: Callable[[str, str], str] = merge_base,
    changed_files: Callable[[str, str, str], list[str]] = ci_changes.changed_files,
) -> tuple[bool, str]:
    """Whether the run checks the full tier, and why."""
    if event != "pull_request":
        return True, f"a {event} run checks the full tier"
    if LABEL in labels:
        return True, f"the pull request carries the label {LABEL}"
    # Against where it branched, so that a branch from before a version bump on the base changes no version.
    if version_at(head) != version_at(merge_base(base, head)):
        return True, "the pull request changes the workspace version"
    regexes = [ci_changes.pattern_regex(pattern) for pattern in patterns]
    matched = [path for path in changed_files("pull_request", base, head) if any(r.match(path) for r in regexes)]
    if matched:
        shown = ", ".join(matched[:10]) + (f" and {len(matched) - 10} more" if len(matched) > 10 else "")
        return True, f"the pull request changes CI or the build's foundations: {shown}"
    return False, "the pull request runs the quick tier; main runs the full tier after the merge"


def parse_labels(text: str) -> list[str]:
    """The label names of `--labels`: a JSON list of strings, or nothing for an event without a pull request."""
    if not text.strip() or text.strip() == "null":
        return []
    labels = json.loads(text)
    if not isinstance(labels, list) or not all(isinstance(label, str) for label in labels):
        raise ValueError(f"--labels is not a JSON list of names: {text!r}")
    return labels


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--event", required=True)
    parser.add_argument("--base", default="")
    parser.add_argument("--head", default="")
    parser.add_argument("--labels", default="")
    parser.add_argument("--paths-file", required=True, type=Path)
    args = parser.parse_args(argv)

    patterns = ci_changes.read_patterns(args.paths_file.read_text(encoding="utf-8"))
    if not patterns:
        print("ci_tier: the path list is empty", file=sys.stderr)
        return 2
    full, reason = decide(args.event, args.base.strip(), args.head.strip(), parse_labels(args.labels), patterns)
    print(f"ci_tier: {reason}")
    line = f"full={'true' if full else 'false'}"
    print(line)
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        with open(output, "a", encoding="utf-8") as handle:
            handle.write(line + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
