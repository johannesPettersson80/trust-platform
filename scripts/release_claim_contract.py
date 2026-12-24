#!/usr/bin/env python3
"""Audit one normative release/public-claim scenario against live sources."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path
from typing import Any, Callable

try:
    from scripts import check_npm_audit, release_plan
    from scripts.check_dependency_exceptions import GHSA_ID, validate_file
    from scripts.release_evidence_contract import ReleaseEvidenceError
except ModuleNotFoundError:  # Direct `python scripts/...` execution.
    import check_npm_audit  # type: ignore[no-redef]
    import release_plan  # type: ignore[no-redef]
    from check_dependency_exceptions import GHSA_ID, validate_file  # type: ignore[no-redef]
    from release_evidence_contract import ReleaseEvidenceError  # type: ignore[no-redef]


ROOT = Path(__file__).resolve().parent.parent
PLATFORMS = (
    "linux-x64",
    "linux-arm64",
    "linux-armhf",
    "darwin-x64",
    "darwin-arm64",
    "win32-x64",
)


def _text(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf-8")


def _require(text: str, fragments: list[str], label: str) -> None:
    missing = [fragment for fragment in fragments if fragment not in text]
    if missing:
        raise ReleaseEvidenceError(f"{label} missing reviewed fragments: {missing}")


def _release_steps() -> str:
    """The Release workflow with the steps of the `release-files` action, through which its Rehearse and Publish
    jobs write the release's files."""
    workflow = _text(".github/workflows/release.yml")
    _require(workflow, ["uses: ./.github/actions/release-files"], "release files wiring")
    return workflow + _text(".github/actions/release-files/action.yml")


def audit_platform_matrix() -> dict[str, Any]:
    release = _text(".github/workflows/release.yml")
    ci = _text(".github/workflows/ci.yml")
    # The release's toolchain-bundle and build jobs take their matrices from the plan, whose release builds every
    # platform of its targets (specification 24).
    _require(
        release,
        [
            "include: ${{ fromJSON(needs.plan.outputs.toolchain_targets) }}",
            "include: ${{ fromJSON(needs.plan.outputs.build_targets) }}",
        ],
        "release platform matrix",
    )
    released = release_plan.Plan("release", "", "", "", release_plan.ALL_PLATFORMS).matrices()
    for name, matrix in released.items():
        built = tuple(entry["platform"] for entry in matrix)
        if built != PLATFORMS:
            raise ReleaseEvidenceError(f"release platform matrix: a release's {name} build {list(built)}, not {list(PLATFORMS)}")
    # The full tier tests on all three systems: main's CI after every merge, from whose commits the releases come,
    # and a full-tier pull request's (specification 22, "Pull-request tiers").
    _require(
        ci,
        ["""|| fromJSON('["ubuntu-latest", "macos-latest", "windows-latest"]') }}"""],
        "native CI matrix",
    )
    readme = _text("README.md")
    _require(
        readme,
        [
            "A Raspberry Pi runs the Linux AArch64 build",
            "not a deterministic-latency certification",
        ],
        "qualified platform claim",
    )
    return {"targets": list(PLATFORMS), "native_ci_os": 3, "qualified": True}


def audit_source_build() -> dict[str, Any]:
    lock = tomllib.loads(_text("Cargo.lock"))
    packages = {
        row.get("name"): row
        for row in lock.get("package", [])
        if isinstance(row, dict) and str(row.get("name", "")).startswith("open-ot-")
    }
    required = {"open-ot-carriage", "open-ot-definition", "open-ot-shm"}
    missing = required - set(packages)
    if missing:
        raise ReleaseEvidenceError(
            f"OpenOT lock packages are missing shipped dependencies: {sorted(missing)}"
        )
    for name, row in packages.items():
        source = row.get("source")
        if not isinstance(source, str) or not source.startswith(
            "git+https://github.com/johannesPettersson80/open-ot-experiments.git?rev="
        ):
            raise ReleaseEvidenceError(f"{name} is not pinned to the public Git source")
    _require(
        _text("docs/public/start/install-from-source.md"),
        [
            "Normal source builds fetch the OpenOT Rust crates through pinned public Git",
            "dependencies. Some OpenOT IEC examples",
        ],
        "source-build public claim",
    )
    return {"openot_packages": sorted(packages), "sibling_required": False}


def audit_hardware_claims() -> dict[str, Any]:
    matrix = _text("docs/public/connect/protocol-matrix.md")
    _require(
        matrix,
        ["mock", "loopback", "simulation", "interoperability", "device-in-loop"],
        "hardware proof vocabulary",
    )
    return {
        "levels": ["mock", "loopback", "simulation", "interoperability", "device_in_loop"],
        "hardware_level": "device_in_loop",
    }


def audit_conformance_publication() -> dict[str, Any]:
    generator = _text("scripts/generate_conformance_status.py")
    workflow = _release_steps()
    _require(
        generator,
        ["commit", "toolchain", "timestamp", "known_gaps", "executed", "passed", "failed"],
        "conformance status generator",
    )
    _require(
        workflow,
        ["generate_conformance_status.py", "conformance-status.json", "conformance-status.md"],
        "release conformance publication",
    )
    return {"result_derived": True, "known_gaps_bound": True}


def audit_version_chain() -> dict[str, Any]:
    guard = _text("scripts/check_version_release_evidence.py")
    _require(
        guard,
        [
            '"/releases/latest"',
            "validate_release_publication",
            '"release-provenance.json"',
            '"conformance-status.json"',
        ],
        "release version guard",
    )
    return {"latest_checked": True, "required_assets_checked": True}


def audit_behavior_lock(domain: str) -> dict[str, Any]:
    _require(
        _text("README.md"),
        [
            "and debugger behaviour is written down in a product specification",
            "checked by native executable",
            "depends on hardware or on the",
            "says what it was proven on",
        ],
        "qualified behavior-lock claim",
    )
    return {
        "domain": domain,
        "written_specification": True,
        "native_executable_test": True,
        "metadata_required": False,
        "proof_class_separate": True,
    }


def audit_paths() -> dict[str, Any]:
    release = _text(".github/workflows/release.yml")
    _require(
        release,
        [
            "trust-runtime-${{ matrix.platform }}.tar.gz",
            "trust-runtime-${{ matrix.platform }}.zip",
            "trust-lsp-${{ matrix.platform }}.tar.gz",
            "trust-lsp-${{ matrix.platform }}.zip",
            "trust-runtime.exe",
            # Specification 24: the language-server archive holds the debug adapter beside the
            # language server, the two programs an editor starts.
            "cp target/${{ matrix.target }}/release/trust-debug dist/trust-lsp-${{ matrix.platform }}/",
            "Copy-Item target/${{ matrix.target }}/release/trust-debug.exe dist/trust-lsp-${{ matrix.platform }}/",
        ],
        "platform archive contract",
    )
    return {"unix": "tar.gz", "windows": "zip", "windows_suffix": ".exe"}


def audit_vsix() -> dict[str, Any]:
    release = _text(".github/workflows/release.yml")
    _require(
        release,
        [
            "npx --no-install vsce package --target ${{ matrix.platform }}",
            "cp target/${{ matrix.target }}/release/trust-lsp",
            "cp target/${{ matrix.target }}/release/trust-debug",
            "cp target/${{ matrix.target }}/release/trust-runtime",
            "trust-lsp.exe editors/vscode/bin/",
            "trust-debug.exe editors/vscode/bin/",
            "trust-runtime.exe editors/vscode/bin/",
            # Specification 44 §4.6: each platform's extension carries its toolchain bundle, which its build waits
            # for when it packages the extension (specification 24; W43).
            'scripts/wait_for_run_artifact.py \\\n            --run "${{ github.run_id }}" \\\n            --artifact "toolchain-${{ matrix.platform }}"',
            "name: toolchain-${{ matrix.platform }}\n          path: editors/vscode/bin",
            'wanted = f"extension/bin/trust-toolchain-{platform}.tar.gz"',
            # Specification 34 TARGET-04: every package carries the firmware of each chip that truST installs.
            '--artifact "chip-firmware-esp32c6"',
            "name: chip-firmware-esp32c6\n          path: chip-firmware",
            'cp -R chip-firmware/. "${programs}/firmware/"',
            'f"extension/bin/firmware/esp32c6/{name}.bin"',
        ],
        "VSIX target contract",
    )
    return {"targets": list(PLATFORMS), "embedded_binaries": 3, "carried_toolchain": True, "carried_firmware": ["esp32c6"]}


def audit_artifact_provenance() -> dict[str, Any]:
    workflow = _release_steps()
    generator = _text("scripts/generate_release_provenance.py")
    _require(
        workflow,
        ["generate_release_provenance.py", "release-provenance.json", "SHA256SUMS"],
        "release provenance workflow",
    )
    _require(
        generator,
        ["tag", "commit", "workflow_run_id", "workflow_run_url", "artifacts", "sha256"],
        "release provenance generator",
    )
    return {"tag_bound": True, "commit_bound": True, "workflow_bound": True}


def audit_dependency_policy() -> dict[str, Any]:
    # Both exception lists under the owned-exception policy, and the VS Code audit wired into CI and the release build
    # (specification 24, "Dependency Exceptions"). No registry is read: the live audits are CI's and the release
    # build's, so a runner's failed name lookup cannot fail this trace.
    today = date_from_environment()
    rows = validate_file(ROOT / "deny.toml", today=today)
    owned = validate_file(ROOT / check_npm_audit.EXCEPTIONS, today=today, id_pattern=GHSA_ID)
    for workflow in (".github/workflows/ci.yml", ".github/workflows/release.yml"):
        _require(_text(workflow), ["scripts/check_npm_audit.py"], f"VS Code dependency audit wiring in {workflow}")
    return {
        "rust_exceptions": len(rows),
        "vscode_exceptions": len(owned),
        "max_days": 90,
    }


def date_from_environment():
    from datetime import date
    import os

    value = os.environ.get("TRUST_RELEASE_EVIDENCE_DATE")
    return date.fromisoformat(value) if value else date.today()


AUDITS: dict[str, Callable[[], dict[str, Any]]] = {
    "PLATFORM_SUPPORT_MATRIX": audit_platform_matrix,
    "SOURCE_BUILD_WITHOUT_OPENOT_SIBLING": audit_source_build,
    "HARDWARE_PROOF_LEVELS": audit_hardware_claims,
    "RESULT_DERIVED_CONFORMANCE_STATUS": audit_conformance_publication,
    "RELEASE_VERSION_CHAIN": audit_version_chain,
    "RUNTIME_BEHAVIOR_LOCK_MAPPING": lambda: audit_behavior_lock("runtime"),
    "DEBUG_BEHAVIOR_LOCK_MAPPING": lambda: audit_behavior_lock("debugger"),
    "PLATFORM_PATH_CONTRACT": audit_paths,
    "VSIX_TARGET_BINARY_IDENTITY": audit_vsix,
    "ARTIFACT_PROVENANCE_CHAIN": audit_artifact_provenance,
    "DEPENDENCY_EXCEPTION_LIFETIME": audit_dependency_policy,
}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--scenario", choices=sorted(AUDITS), required=True)
    args = parser.parse_args()
    try:
        result = AUDITS[args.scenario]()
    except (OSError, subprocess.SubprocessError, tomllib.TOMLDecodeError, ReleaseEvidenceError) as exc:
        print(f"release-claim-contract: FAIL: {exc}", file=sys.stderr)
        return 1
    print(json.dumps({"scenario": args.scenario, "result": result}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
