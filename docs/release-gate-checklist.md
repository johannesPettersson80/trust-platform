# Release Gate Checklist

Legend: `[ ]` pending, `[x]` complete.

## CI Gates
- [x] Rust format gate is enforced.
- [x] Rust clippy gate is enforced.
- [x] Rust test gate is enforced.
- [x] Linux ARMv7 runs the kernel's tests and the runtime's vertical under QEMU's Cortex-A8 on every merge to `main` and every full-tier pull request (`gate-armv7-emulated`; specification 24, emulated CI; specification 22, "Pull-request tiers").
- [x] The firmware of every chip in `chips/` is built and its image checked on every merge to `main` and every full-tier pull request (`gate-firmware-<chip>`).
- [x] VS Code extension lint and compile gates are enforced.
- [x] VS Code extension integration tests run with `ST_LSP_TEST_SERVER`.
- [x] Neovim and Zed editor integration smoke gate is enforced (`scripts/check_editor_integration_smoke.sh`).
- [x] Workspace and VS Code extension release versions are enforced to stay aligned (`Cargo.toml`, `package.json`, `package-lock.json` root fields).
- [x] A pull request that changes the version merges only after the Release workflow rehearsed it on its exact head. When the merge commit has the rehearsed tree, the push to `main` promotes the rehearsal's files, checked against its `SHA256SUMS`; otherwise the release follows `main`'s CI and builds them again. Either way the Release workflow tags the commit, publishes the GitHub release and the Marketplace packages, and verifies the tag, the release and every Marketplace target (specification 24).
- [x] The nightly Release run builds `main`'s linux-x64 package and runs the acceptance journeys on it; a full-tier pull request that changes what the packages hold does the same on its head (specification 22, "Acceptance journeys on the packaged extension").
- [x] `version-release-guard` gate evidence is published as `gate-version-release-guard` and required by the aggregated release-gate report.

## Reliability Gates
- [x] Nightly workflow runs runtime load and soak scripts.
- [x] Nightly workflow uploads load/soak logs and summary artifacts.
- [x] Reliability summary includes CPU/RSS trend data plus fault/restart signals.
- [x] Nightly workflow captures ST test flake sample artifacts.
- [x] Nightly workflow generates a rolling 14-day ST test flake aggregate report.

## Aggregation Gates
- [x] CI uploads per-job gate marker artifacts.
- [x] Release-gate report is generated and uploaded as a CI artifact.
- [x] Release-gate report fails when required gate artifacts are missing: the quick tier's on a quick-tier pull request, every gate on `main` and on a full-tier pull request (specification 24).
