#!/usr/bin/env python3
"""Changelog fragments (specification 22, "Change and release workflow"): a pull request with a
user-visible change adds one file `changelog.d/<topic>.md` instead of editing `CHANGELOG.md`, so that
open pull requests never conflict over the changelog. A fragment holds Keep a Changelog sections
(`### Added`, `### Changed`, `### Deprecated`, `### Removed`, `### Fixed`, `### Security`), each with
one or more entries (`- ...`, continued on lines indented by two spaces). The version bump
(`scripts/bump_version.py`) gathers the fragments into the version's section of `CHANGELOG.md`, the
newest first, and removes them; `## [Unreleased]` stays empty.

A released section is the text of its GitHub release and never changes: with `--base-changelog`, the check also
refuses a change to a section that the given earlier `CHANGELOG.md` already released. A pull request written before a
release that appends to the old `## [Unreleased]` would otherwise merge cleanly into the released section that the
version bump made of it.

The check also gathers the pending fragments into a release section as the bump does and measures the release's text as
the Release workflow builds it (`scripts/extract_changelog_section.py`): a text longer than GitHub keeps is refused on
the pull request whose fragment makes it so, not first when a release is cut.

Usage: changelog_fragments.py check [--base-changelog FILE]
  (every fragment reads, `## [Unreleased]` is empty, no section that FILE released has changed, and the pending
  fragments make a release text that GitHub keeps whole)"""

from __future__ import annotations

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import extract_changelog_section  # noqa: E402

# The kinds of change of Keep a Changelog, in its order.
SECTIONS = ("Added", "Changed", "Deprecated", "Removed", "Fixed", "Security")
FRAGMENTS = "changelog.d"
# The folder's own explanation, which is no fragment.
README = "README.md"
NAME_RE = re.compile(r"^[a-z0-9][a-z0-9-]*\.md$")
# The next version, which a pull request does not know: the release text is measured under the longest title that the
# check allows for, `# v999.999.999`, so that a text it accepts fits under any version's title.
NEXT_VERSION = "999.999.999"
# How many of the largest fragments a refusal names.
LARGEST_SHOWN = 3
VERSION_RE = re.compile(r"^## \[(?P<name>[^\]]+)\]")


def sections(text: str, source: str) -> dict[str, list[str]]:
    """The entries of each section of `text`, in their order; `ValueError` names what is wrong."""
    found: dict[str, list[str]] = {}
    current: list[str] | None = None
    for number, line in enumerate(text.splitlines(), start=1):
        where = f"{source}:{number}"
        if line.startswith("#"):
            kind = line[4:].strip() if line.startswith("### ") else ""
            if kind not in SECTIONS:
                raise ValueError(f"{where}: a heading is one of {', '.join('### ' + s for s in SECTIONS)}, not {line!r}")
            if kind in found:
                raise ValueError(f"{where}: `### {kind}` comes twice")
            current = found.setdefault(kind, [])
        elif line.startswith("- "):
            if current is None:
                raise ValueError(f"{where}: an entry comes under a `### ` section")
            current.append(line)
        elif line.startswith("  ") and line.strip():
            if not current:
                raise ValueError(f"{where}: an indented line continues an entry")
            current[-1] += "\n" + line
        elif line.strip():
            raise ValueError(f"{where}: an entry begins with `- `, a continuation with two spaces: {line!r}")
    for kind, entries in found.items():
        if not entries:
            raise ValueError(f"{source}: `### {kind}` has no entry")
    return found


def fragment(path: Path) -> dict[str, list[str]]:
    """The sections of the fragment at `path`; `ValueError` names what is wrong."""
    if not NAME_RE.match(path.name):
        raise ValueError(f"{path}: a fragment is named in lower case with hyphens, such as `live-values-timeout.md`")
    found = sections(path.read_text(encoding="utf-8"), str(path))
    if not found:
        raise ValueError(f"{path}: a fragment has at least one section with an entry")
    return found


def fragment_paths(root: Path) -> list[Path]:
    """The fragments under `root`, by name."""
    folder = root / FRAGMENTS
    if not folder.is_dir():
        return []
    return sorted(path for path in folder.iterdir() if path.is_file() and path.name != README)


def unreleased(changelog: str) -> tuple[int, int]:
    """The line range of `## [Unreleased]`'s body in `changelog`."""
    lines = changelog.splitlines()
    start = next((i for i, line in enumerate(lines) if line.startswith("## [Unreleased]")), None)
    if start is None:
        raise ValueError("CHANGELOG.md has no `## [Unreleased]` section")
    end = next((i for i in range(start + 1, len(lines)) if VERSION_RE.match(lines[i])), len(lines))
    return start + 1, end


def released(changelog: str) -> dict[str, str]:
    """Each released section of `changelog` by its version: its heading and its body, as written."""
    lines = changelog.splitlines()
    starts = [i for i, line in enumerate(lines) if VERSION_RE.match(line) and not line.startswith("## [Unreleased]")]
    sections = {}
    for number, start in enumerate(starts):
        end = starts[number + 1] if number + 1 < len(starts) else len(lines)
        match = VERSION_RE.match(lines[start])
        assert match
        sections[match.group("name")] = "\n".join(lines[start:end]).rstrip()
    return sections


def changed_releases(base: str, head: str) -> list[str]:
    """The versions whose released section in `base` differs in `head` or is gone from it."""
    now = released(head)
    return [name for name, text in released(base).items() if now.get(name) != text]


def check(root: Path, base_changelog: str | None = None) -> list[str]:
    """What is wrong with the fragments under `root` and with its `CHANGELOG.md`; with `base_changelog`, an earlier
    `CHANGELOG.md`, also each of its released sections that changed."""
    problems = []
    for path in fragment_paths(root):
        try:
            fragment(path)
        except ValueError as error:
            problems.append(str(error))
    changelog = (root / "CHANGELOG.md").read_text(encoding="utf-8")
    try:
        start, end = unreleased(changelog)
    except ValueError as error:
        return problems + [str(error)]
    if any(line.strip() for line in changelog.splitlines()[start:end]):
        problems.append(
            f"CHANGELOG.md: `## [Unreleased]` stays empty; put the entries in a fragment under {FRAGMENTS}/ "
            "(see changelog_fragments.py)"
        )
    if base_changelog is not None:
        for name in changed_releases(base_changelog, changelog):
            problems.append(
                f"CHANGELOG.md: the released section [{name}] changed; a release's text stays as released, so put "
                f"the entry in a fragment under {FRAGMENTS}/"
            )
    if not problems:
        problems += release_text_size(root, changelog)
    return problems


def release_text_size(root: Path, changelog: str) -> list[str]:
    """What is wrong with the size of the next release's text: the fragments under `root` gathered into `changelog` as
    the version bump gathers them, and the text built as the Release workflow builds it, under the title of
    `NEXT_VERSION`. Longer than `RELEASE_TEXT_LIMIT`, the release could not publish it whole."""
    paths = fragment_paths(root)
    if not paths:
        return []
    gathered = gather(changelog, [fragment(path) for path in paths], NEXT_VERSION, "9999-12-31")
    size = len(extract_changelog_section.release_body(gathered, NEXT_VERSION, f"v{NEXT_VERSION}"))
    limit = extract_changelog_section.RELEASE_TEXT_LIMIT
    if size <= limit:
        return []
    texts = {path.name: len(path.read_text(encoding="utf-8")) for path in paths}
    largest = sorted(texts, key=lambda name: (-texts[name], name))[:LARGEST_SHOWN]
    shown = ", ".join(f"{name} ({texts[name]} characters)" for name in largest)
    return [
        f"{FRAGMENTS}/: the pending fragments make a release text of {size} characters, and GitHub keeps {limit}, so "
        f"the next release could not publish it whole; shorten or merge fragments. The largest: {shown}"
    ]


def gather(changelog: str, fragments: list[dict[str, list[str]]], version: str, day: str) -> str:
    """`changelog` with `## [<version>] - <day>` under an empty `## [Unreleased]`: each section's
    entries from `fragments`, given the newest first, then those still under `## [Unreleased]`."""
    start, end = unreleased(changelog)
    lines = changelog.splitlines()
    kept = sections("\n".join(lines[start:end]), "CHANGELOG.md [Unreleased]")
    body = []
    for kind in SECTIONS:
        entries = [entry for found in fragments for entry in found.get(kind, [])] + kept.get(kind, [])
        if entries:
            body += [f"### {kind}", "", *entries, ""]
    if not body:
        raise ValueError(f"nothing to release: no fragment under {FRAGMENTS}/ and no entry under `## [Unreleased]`")
    head = lines[:start]
    released = ["", f"## [{version}] - {day}", "", *body]
    rest = lines[end:]
    return "\n".join(head + released + rest) + "\n"


def main(argv: list[str]) -> int:
    if argv == ["check"]:
        base = None
    elif len(argv) == 3 and argv[:2] == ["check", "--base-changelog"]:
        base = Path(argv[2]).read_text(encoding="utf-8")
    else:
        print(__doc__, file=sys.stderr)
        return 2
    problems = check(Path.cwd(), base)
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        return 1
    print(f"changelog fragments: {len(fragment_paths(Path.cwd()))}, all read; `## [Unreleased]` is empty")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
