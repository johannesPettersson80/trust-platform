#!/usr/bin/env python3
"""The version bump of a release (AGENTS.md "Releases", specification 22, "Change and release
workflow"): the workspace version, the SDK crates' pins on each other, the pins on the SDK in the
examples' crates and the public docs, the ESP32-C6 firmware's version, the workspace crates in every
Cargo lockfile, the VS Code package and its lockfile's root entries, and the changelog: the
fragments under `changelog.d/` are gathered into `## [NEW] - DATE` under an empty `## [Unreleased]`,
the newest first, and removed. Every replacement must find exactly what it expects, or nothing is
written.

Usage: bump_version.py OLD NEW DATE   (run at the root of the checkout to bump)"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import changelog_fragments  # noqa: E402
import extract_changelog_section  # noqa: E402

# Every Cargo lock of the repository. Each lists the workspace crates it builds at the workspace version, and the
# supply chain gate reads each `--locked`, so a lock left out here fails the gate on the release pull request
# (scripts/tests/test_supply_chain_gate.py).
LOCKFILES = (
    "Cargo.lock",
    "firmware/trust-esp32c6/Cargo.lock",
    "firmware/trust-stm32u5a9/Cargo.lock",
    "fuzz/Cargo.lock",
    "crates/trust-ads-server/fuzz/Cargo.lock",
)


# A workspace crate that the workspace names with its version beside its path: the SDK's crates name each other at
# the release's exact version, as `cargo package` writes them for crates.io and the toolchain bundle (specification
# 48 RU-12).
PINNED = re.compile(r'^([a-z0-9-]+ = \{ path = "[^"]+", version = "=)([^"]+)(" \})$', re.M)

# A project's crate names the SDK at exactly the release's version, and the build refuses another (specification 48
# RU-08); a service names its SDK, trust-service, at the version of the truST release its runtime runs (RU-62); and
# machine tests name trust-sim at the version of the runtime they run, which trust-sim checks (RU-58). The bump moves
# these pins with the release: in the examples' crates, and in the public docs' pages, whose manifests a user copies.
# A line may end with a comment.
SDK_PIN = re.compile(r'^([ \t]*(trust-plc|trust-service|trust-sim) = "=)([^"]+)(")', re.M)


def sdk_pin_files(root: Path) -> list[Path]:
    """The files that may pin the SDK: the manifests of the examples' crates, without those that their builds write
    (`build/`, `target/`), and the public docs' pages."""
    manifests = (
        path
        for path in (root / "examples").glob("**/Cargo.toml")
        if not {"build", "target"} & set(path.relative_to(root).parts)
    )
    return sorted([*manifests, *(root / "docs" / "public").glob("**/*.md")])


def replace_once(files: dict[Path, str], path: Path, before: str, after: str) -> None:
    text = files.get(path, path.read_text(encoding="utf-8"))
    count = text.count(before)
    if count != 1:
        raise ValueError(f"{path}: expected one {before!r}, found {count}")
    files[path] = text.replace(before, after)


def bump_lock(files: dict[Path, str], path: Path, old: str, new: str) -> int:
    """The workspace crates of a lockfile have no `source`: their version moves, the registry and git
    packages stay. Answers how many moved."""
    blocks = path.read_text(encoding="utf-8").split("\n[[package]]\n")
    changed = 0
    for index, block in enumerate(blocks[1:], start=1):
        if "\nsource = " not in "\n" + block and f'\nversion = "{old}"' in "\n" + block:
            blocks[index] = block.replace(f'version = "{old}"', f'version = "{new}"', 1)
            changed += 1
    if not changed:
        raise ValueError(f"{path}: no workspace crate at {old}")
    files[path] = "\n[[package]]\n".join(blocks)
    return changed


def added_at(root: Path, path: Path) -> int:
    """When `path` was added to the repository (seconds), 0 when git does not know it."""
    result = subprocess.run(
        ["git", "log", "--diff-filter=A", "--format=%ct", "-1", "--", str(path.relative_to(root))],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    text = result.stdout.strip()
    return int(text) if result.returncode == 0 and text.isdigit() else 0


def bump(root: Path, old: str, new: str, day: str) -> list[str]:
    """Bumps `old` to `new` in the checkout at `root`; answers what it changed."""
    files: dict[Path, str] = {}
    report = []
    cargo = root / "Cargo.toml"
    workspace = cargo.read_text(encoding="utf-8")
    section = re.search(r"(?ms)^\[workspace\.package\]\n(.*?)(?=^\[)", workspace)
    if not section or f'version = "{old}"' not in section.group(1):
        raise ValueError("Cargo.toml: [workspace.package] is not at the old version")
    files[cargo] = workspace.replace(
        section.group(0), section.group(0).replace(f'version = "{old}"', f'version = "{new}"', 1)
    )
    pinned = list(PINNED.finditer(files[cargo]))
    if not pinned or any(match.group(2) != old for match in pinned):
        raise ValueError(f"Cargo.toml: the SDK's crates are not all pinned at ={old}")
    files[cargo] = PINNED.sub(lambda match: f"{match.group(1)}{new}{match.group(3)}", files[cargo])
    report.append(f"Cargo.toml: {len(pinned)} SDK crates pinned at ={new}")
    for path in sdk_pin_files(root):
        text = path.read_text(encoding="utf-8")
        pins = list(SDK_PIN.finditer(text))
        shown = path.relative_to(root).as_posix()
        for match in pins:
            if match.group(3) != old:
                raise ValueError(f"{shown}: {match.group(2)} is not pinned at ={old}")
        if pins:
            files[path] = SDK_PIN.sub(lambda match: f"{match.group(1)}{new}{match.group(4)}", text)
            crates = " and ".join(sorted({match.group(2) for match in pins}))
            report.append(f"{shown}: {crates} pinned at ={new}")
    replace_once(files, root / "firmware/trust-esp32c6/Cargo.toml", f'version = "{old}"', f'version = "{new}"')
    for lock in LOCKFILES:
        report.append(f"{lock}: {bump_lock(files, root / lock, old, new)} workspace crates")
    package = root / "editors/vscode/package.json"
    replace_once(files, package, f'"version": "{old}"', f'"version": "{new}"')
    package_lock = root / "editors/vscode/package-lock.json"
    lock = json.loads(package_lock.read_text(encoding="utf-8"))
    if lock["version"] != old or lock["packages"][""]["version"] != old:
        raise ValueError("editors/vscode/package-lock.json: its root is not at the old version")
    replace_once(
        files,
        package_lock,
        f'  "name": "trust-lsp",\n  "version": "{old}",',
        f'  "name": "trust-lsp",\n  "version": "{new}",',
    )
    replace_once(
        files,
        package_lock,
        f'      "name": "trust-lsp",\n      "version": "{old}",',
        f'      "name": "trust-lsp",\n      "version": "{new}",',
    )
    paths = changelog_fragments.fragment_paths(root)
    newest_first = sorted(paths, key=lambda path: (-added_at(root, path), path.name))
    fragments = [changelog_fragments.fragment(path) for path in newest_first]
    changelog = root / "CHANGELOG.md"
    files[changelog] = changelog_fragments.gather(changelog.read_text(encoding="utf-8"), fragments, new, day)
    # The section becomes the release's text: one that GitHub would cut is refused before anything is written.
    extract_changelog_section.release_text(files[changelog], new, f"v{new}")
    for path, text in files.items():
        path.write_text(text, encoding="utf-8")
    for path in paths:
        path.unlink()
    report.append(f"bumped {old} -> {new} in {len(files)} files; {len(paths)} changelog fragments gathered")
    return report


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    old, new, day = argv
    try:
        report = bump(Path.cwd(), old, new, day)
    except ValueError as error:
        print(error, file=sys.stderr)
        return 1
    print("\n".join(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
