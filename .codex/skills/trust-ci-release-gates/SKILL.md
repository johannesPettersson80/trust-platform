---
name: trust-ci-release-gates
description: Ships truST changes the professional way - small pull requests to main, CI as the only gate, Codex review, merging, changelog and versions, version-bump releases and release verification. Use for commits, pushes, pull requests, CI workflow or gate-script changes, version bumps, merges, GitHub releases and VS Code Marketplace checks.
---

# Changes, CI and releases

**Hard rule (AGENTS.md): all logic is in Rust.** Logic is anything whose result is stored, sent to
a runtime or PLC, or decides an engineering or operator outcome. TypeScript only presents (drawing,
layout, mouse interaction, view state) and forwards requests to Rust. Never add logic in
TypeScript. Existing TypeScript logic is debt to move into Rust, not to extend.

Before a push, read the diff for this: a change that adds or grows logic in TypeScript does not
merge.

## The workflow (owner, 31 October 2026: "i want the most professional best workflow")

Work reaches `main` in small pull requests, and CI is the only gate. Every check runs as early as it
can, so a finding costs a fix in its own pull request, never another release round.

1. **One lane, one small pull request.** Branch from `main` (`work/<topic>`) and keep the change to
   a few hours of work. Push it with its pull request from the first commit, ready for review (a
   draft gets no automatic review). Codex reviews it when it opens; after later pushes ask with
   `@codex review`. Fix its findings in the same pull request.
   **About three pull requests run CI at once** (owner, 2 November 2026). The account runs about 20
   jobs at a time, 5 of them on macOS, and one pull request's CI is about 20 jobs, most on Linux.
   With five pull requests at once, `main`'s run waited over two hours behind them (16 Linux jobs
   queued from 11:34), and a release follows `main`'s CI. The runners set the throughput, so fewer
   at once finish each sooner and let `main`'s runs start. A further ready lane waits as a pushed
   branch, which starts no CI, and its pull request opens when a run finishes. To make room, pause
   only runs that have not started (`gh run cancel`, noted for a later fresh run); while a release
   is on its way, start nothing else.
2. **Before each push**: the compile check of the changed crates (AGENTS.md) and the focused tests
   of what changed and of the crates and test files that use it, on the builder. Read the diff for
   logic in TypeScript. Nothing else locally: the full suites run in CI (step 3).
3. **CI is the gate, in two tiers** (owner, 12 December 2026; specification 22, "Pull-request
   tiers"). A pull request runs the quick tier: CI's Tier, Format, Clippy, the three Linux test shards,
   Architecture Safety, Documentation, MP-001 Parity, Supply Chain, Version Release Guard and
   Release Gate Report, the Verification Gate, and every workflow whose change detection matches
   the whole diff. The full tier adds the tests on macOS and Windows, the portable core and
   firmware, ARMv7, Conformance, MSRV, the browser, HMI and VS Code suites, Editor Expansion,
   Salsa's Memory Regression Gate and Fuzz Smoke, and the linux-x64 package with its journeys. It
   runs on `main` after every merge, and on a pull request that changes the version (with its
   rehearsal), changes a path of `.github/paths/full-ci.txt` (the workflows, the scripts that
   choose and report the checks, `Cargo.lock`, `rust-toolchain.toml`, the cargo configuration), or
   carries the label `full-ci`. Add the label before the push, since a run sees the labels of the
   push that started it (a re-run sees the same), when the risk lies on another system or in the
   packaged extension (step 8, a user journey).
   The nightly Release run builds `main`'s package and runs the journeys on it. Wait for all of a
   pull request's runs with one waiter, and after a merge for `main`'s. A red check: read its log, fix the cause in the same pull
   request, push. A failure without a code cause is a flake: record it with its log on the
   checklist and fix it as its own item; re-run a job only when its log shows an infrastructure
   cause, and say so in the pull request. A test shard retries a failed test once and passes on
   the retry, so before a merge read the run's "Flaky test" warnings too: each is a flake to
   record the same way.
4. **Merge** when every required check is green and Codex has no open finding, at the exact head:
   `gh pr merge <number> --merge --match-head-commit <sha>`; branch protection refuses it while a
   required check is not green. There is no merge queue (owner, 1 November 2026: the repository
   stays under the personal account, and GitHub gives the queue only to organizations), and the
   branch need not hold the newest `main`. `main`'s CI checks every merge: when `main` is red,
   fixing it comes before any other merge, and a release comes only from a `main` commit whose CI
   passed or whose tree a passed rehearsal built and tested (Releasing, below). The required checks
   are those of `.github/required-checks.txt`.
5. **Release** with a pull request that only bumps the version and moves the changelog section
   (Releasing, below). It merges like any other.
6. **Release blockers** are regressions and severe bugs: safety, data loss, a broken user journey.
   Any other bug found on the way goes on the checklist for the next release.
7. **Documentation with the change.** For every changelog entry, update in the same pull request
   each page that describes that behaviour: the public docs, the README, the example and lesson
   READMEs, the specification and the screenshots. Search the docs for every command, setting,
   flag and feature the change renames or removes. Screenshots need no commit: the site publishes
   the newest ones rendered on `main`; the pull request's Docs Captures run keeps its own as the
   artifact `docs-captures`.
8. **Platform probes.** When a change touches timing, sockets, paths, processes, linking or shell
   scripts, its pull request carries the label `full-ci`, and its CI on macOS and Windows is the
   probe; read those logs, not only the Linux ones.

### The acceptance journeys

The Release workflow's `acceptance` job runs the journeys (the walkthrough, its Try-it experiments,
Identify from Auto, F23 on the default and a TCP endpoint) on the linux-x64 package it built: every
night on `main` (03:23 UTC), for a full-tier pull request that changes what the packages hold
(`.github/paths/package.txt`), and for every rehearsal and release before its files are kept or
published. A pull request that changes the release
workflow or a script it runs (`.github/paths/release.txt`) is rehearsed with every target. When a
journey fails, read the `acceptance-journeys` artifact (each step's journal entry and screenshot),
then run it on the builder: `xvfb-run -a -s "-screen 0 1920x1080x24" npm run acceptance -- --vsix
<file> --out <folder> --journey <session>` in `editors/vscode` after `npm ci` and `npx tsc -p ./`.
The pre-push hook refuses only a direct push to `main` and a pushed release tag; every other push
goes through.

## The area gates CI runs

When one of these fails in CI, reproduce it on the builder with the same command:

- **`trust-lsp` tests or dependency/config resolution**: `./scripts/prepush_ci_gate.sh`. It includes
  the test-path hygiene check and the Windows GNU check of trust-lsp's tests.
- **Runtime networking, mesh or TLS**: `./scripts/runtime_mesh_tls_stability_gate.sh --iterations 8`.
- **A warning in a Test job**: each Test job builds every crate with `RUSTFLAGS=-Dwarnings`. The
  compile check's Clippy run finds a Linux warning; for one on Windows or macOS only, check the crate
  for that target (`cargo check --target <triple> --all-targets`).
- **A Windows-only Clippy lint** (the Clippy job's cross-target gate): `./scripts/check_runtime_cross_target_warnings.sh`
  runs Clippy for `x86_64-pc-windows-gnu` on trust-runtime, trust-tcads-native, trust-control, trust-hir and
  trust-lsp, the crates with Windows-only code (specification 22).
- **Runtime CI contracts** (`crates/trust-runtime/tests/ci_cicd_contract.rs` or `tests/fixtures/ci/**`):
  `cargo test -p trust-runtime --test ci_cicd_contract --test config_schema_command --test registry_command`.
- **Any `trust-runtime` change**: `./scripts/check_runtime_cross_target_warnings.sh --install-missing
  --require-cross`.
- **Docs Captures paths** (`editors/vscode/**`, `scripts/captures/**`, capture assets or the capture
  workflow): `python3 -m unittest scripts.tests.test_capture_lifecycle
  scripts.tests.test_docs_captures_artifact scripts.tests.test_docs_captures_workflow -v`.
- **VS Code**: `npm run lint && npm run compile && npm test` in `editors/vscode`.
- **Module splits, large-file waivers or `xtask/config/full_map_policy.json`**:
  `cargo run -p xtask -- architecture-doctor --full-map`.

## Push transport

Check it once, before the first push:

- Record `git remote get-url origin`, `git remote get-url --push origin` and `gh auth status
  --hostname github.com`. Never print credentials.
- An HTTPS OAuth token without the `workflow` scope cannot push `.github/workflows/**`. In that
  case, set the SSH push URL:
  `git config remote.origin.pushurl git@github.com:johannesPettersson80/trust-platform.git`.
- Prove it works: `git ls-remote --exit-code "$(git remote get-url --push origin)" HEAD`.

## Releasing

1. **The release pull request** is made by `scripts/bump_version.py OLD NEW DATE` at the root of a
   branch from `main`: it bumps `[workspace.package].version`, the firmware and the VS Code versions
   and the lockfiles, and gathers the changelog fragments of `changelog.d/` into the version's
   section; check the text with `scripts/extract_changelog_section.py`. It carries nothing else, so
   the update of `README.md` and `editors/vscode/README.md` (the Marketplace page, which changes only
   with a release) merges before it in its own pull request: read the fragments against both READMEs,
   and describe every feature they add.
2. **Its rehearsal.** The Release workflow rehearses the head of a pull request that changes the
   workspace version: every build, test and Publish script runs, and nothing is published. The
   real-database matrix runs on the project's own runner: a pull request's or merge group's code never
   runs on that runner, and a manual rehearsal runs the code of the ref a maintainer chooses. The matrix
   runs in a manual rehearsal and in every release, a promoted one before it publishes. Once every build and test passed, the
   run keeps its release text and evidence as the artifact `release-rehearsal-v<version>`, and every
   file the release publishes as `release-bundle-v<version>-<tree>`, named after the tree of the
   rehearsed head, for 30 days. A fork's pull request is not rehearsed on the project's runners;
   rehearse its head with `gh workflow run release.yml --ref <branch>`.
3. **Merge** it when CI, the rehearsal and Codex are green, at its exact head with
   `gh pr merge <number> --merge --match-head-commit <sha>`. For a version change the required
   Release Conclusion is green only when the rehearsal passed. The merge commit has the rehearsed
   tree only when nothing else merged into `main` since the head was made; then the release is
   promoted (4).
4. **The release is promoted, or follows `main`'s CI** (owner, 2 November 2026: build once;
   specification 24, "Release after main CI"). Never push a release tag by hand.
   - When the merge commit has the tree of a passed rehearsal, the push to `main` starts the Release
     run `Release promotion check of <sha>`. It downloads that rehearsal's
     `release-bundle-v<version>-<tree>`, checks every file against its `SHA256SUMS`, and tags the
     commit `v<version>`, creates the GitHub release with the version's changelog section, publishes
     every target to the Marketplace and verifies the tag, the release, Latest and the Marketplace
     listing of every target, without waiting for `main`'s CI. Its provenance names the rehearsal run
     that built the packages. Its job `Publish crates` then publishes the SDK's crates to crates.io in
     dependency order (`scripts/publish_crates.py`), skipping a version crates.io holds; without the
     repository secret `CARGO_REGISTRY_TOKEN` it publishes nothing and says so in a notice. The release
     after `main`'s CI of the same commit then finds the release complete and does nothing.
   - Otherwise (another tree, no passed rehearsal, an expired bundle), the push releases nothing: when
     `main`'s CI passes on the merge commit, the Release workflow builds every package again and
     releases as above.
   - When `main`'s CI fails on a commit that was not promoted, nothing is released: find the cause; a
     flake's failed jobs may be re-run, and their success starts the release.
   - When a release job fails, fix the cause; re-running the failed jobs continues the release on the
     same commit, a promotion with the same rehearsal's files. A promotion that is not re-run is
     finished by the release after `main`'s CI, which promotes the same files. No run publishes
     packages that differ from those a release of the tag already holds: it fails before the tag, and
     a maintainer decides, as when the bundle expired and the release would build again. A fix that
     needs a new commit releases from that commit once its CI passes, while the version has no tag yet.
5. **Verify**: `release_candidate_guard.py verify-release --candidate-head <head> --branch <branch>`
   with `TMPDIR` on a large disk (the assets are 2.7 GB). It checks the tag on `main`, the Release
   run named by the release's provenance, GitHub Latest, the assets against their checksums, and the
   Marketplace version for darwin-arm64, darwin-x64, linux-arm64, linux-armhf, linux-x64 and win32-x64.
6. **Clean up**: `verify-release` runs `audit-post-merge`; remove only the targets it lists, fetch
   with prune and rerun the audit until it reports `clean`.

Readiness words: **verified locally** (compile check and focused tests), **CI green** (every required
check on the exact head), **merge-ready** (CI green and Codex without open
findings), **released** (`verify-release` passes). An earlier head's results prove nothing about a
later one.

In PR text, `Closes`, `Fixes` and `Resolves` close an issue on merge; `Addresses` does not. Check
that the intended issues are closed after the merge.

### Failure logs

`release_candidate_guard.py collect-failures --pr <number> --wait` gathers every failed job log of a
pull request. The release guard's `prepare`, `preflight` and `check-merge` were removed on 5 November
2026: CI runs every stage they ran, and `git diff --check`, and branch protection refuses what
`check-merge` refused.

## Changing CI or gate scripts

- **Shared scripts**: local runs and CI call the same scripts: `scripts/prepush_ci_gate.sh`,
  `scripts/supply_chain_gate.sh` and `scripts/architecture_safety_gate.sh`. Do not copy their
  commands into workflows.
- **New gates**: a new gate also updates `scripts/generate_release_gate_report.py`.
- **Release workflow**: `scripts/release_plan.py` decides what a run of `release.yml` does, and every
  job checks out the plan's commit. `scripts/check_version_release_evidence.py` verifies a release at
  the end of the run; keep its Marketplace wait inside the publish job's limit. The CI job
  `version-release-guard` checks only that the versions agree and waits for nothing.
- **Change detection**: a workflow whose checks matter only for some paths starts on every pull
  request and asks `scripts/ci_changes.py` in a `changes` job, with its path list in `.github/paths/`;
  GitHub's own path filters compare only the first 300 changed files. A workflow that checks pull
  requests this way ends with a `conclusion` job that needs every check, so a skipped check reads as
  passed and a failed one as failed.
- **Docs Captures**:
  - its `changes` job uses the same path list on pull requests and on `main`;
  - no job of it writes to the repository. Its artifact `docs-captures` holds only the screenshots
    the captures wrote. Before the Docs Pages deploy builds the site, it lays over the images the
    artifact of the newest passing run of `main` that a push, the schedule or a dispatch started
    (specification 22, "Docs Captures");
  - a newly linked public specification needs its snippet page, navigation and
    index/search entries. Docs Pages runs the strict MkDocs build and the public
    docs checks on the pull request; capture-lifecycle tests do not cover
    publication or cross-page links.
- **Target storage**: use a strict descendant of `~/.cache/codex-targets/`, `/tmp/`, or
  `/mnt/HC_Volume_107089260/builder-storage/cargo-targets/`. The shared path policy
  requires the volume mount, canonical paths and current-user ownership; leases
  and idle-only removal apply unchanged. Keep the 80 GiB floor on the target's
  actual filesystem. Do not substitute a symlink to bypass target-root policy.
- **Script style**: gate scripts fail fast and pass shellcheck (`set -euo pipefail`). With `set -u`,
  do not expand arrays that may be empty.
- **Regression tests for gate tooling**: name the focused test so that
  `scripts/check_regression_test_first.py` finds it (`*_tests.py`, `test_*.py`, `*_tests.rs`, `*_test.rs`,
  `tests.rs`, `tests.py`, or a `test` or `tests` directory). When it proves an existing failing command, add a `Regression-test-first:` line to the
  commit or PR.
- **Verification report**: pull requests and merge groups run
  `scripts/verification_report_gate.py --strict --smoke`, which also checks that every gate script
  and workflow job has its record in `verification/gate-inventory.toml`: a new or renamed workflow
  job adds its record in the same pull request (specification 30). No scheduled run checks the
  verification records; the full report is a maintenance command run by hand.
- **Missing tools**: after fixing a missing tool in one workflow, search `.github/workflows/` for the
  same tool, because `ci.yml` and `release.yml` drift apart.
- **VS Code CI**: keep `xvfb` in the VS Code CI job.

## Cross-platform test hygiene

- **Fixtures**:
  - never hardcode a `unix://` endpoint in a shared fixture; use `tcp://127.0.0.1:0`;
  - never write raw `to_string_lossy()` paths into TOML fixtures, because Windows backslashes break
    them;
  - compare paths through the normalization helpers;
  - make temporary directories collision-proof, not timestamp-based.
- **Tests that measure time**: CI runs the suite under cargo-nextest, every test in its own process
  and all programs in parallel. A test that asserts how long something takes is named in
  `.config/nextest.toml`'s `ci` profile with `threads-required = "num-test-threads"`, which runs it
  alone. For `cargo test` it also holds its program's measurement lock alone while the program's
  other tests share it (`ci_cicd_contract`), or runs in a program of its own
  (`web_ide_performance_gate`). Never make a system's whole suite serial for one test. Reproduce a
  CI test failure with `cargo nextest run --profile ci -E 'test(=<name>)'`.
- **Child processes**: decode their output with an explicit encoding and a non-throwing error policy.
  Keep draining pipes even when a reader fails.
- **Raw HTTP/TCP test servers**: read the whole request before replying or closing. Otherwise Windows
  turns the unread data into a reset.
- **Sockets**: call `set_nonblocking(false)` on every stream accepted from a nonblocking listener.
  Windows inherits the flag; Linux does not.
