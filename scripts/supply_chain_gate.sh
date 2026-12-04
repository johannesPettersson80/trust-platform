#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

python3 scripts/check_dependency_exceptions.py
python3 -m unittest scripts.tests.test_cargo_target_lease
python3 -m unittest discover \
  -s .codex/skills/trust-ci-release-gates/scripts \
  -p 'release_candidate_*_tests.py'
python3 scripts/test_check_cargo_audit_policy.py
python3 -m unittest scripts.tests.test_supply_chain_gate

# Positional arguments preserve empty lists and literal spaces on system Bash 3.2
# as well as current Bash. They avoid Bash 4's mapfile and empty-array nounset traps.
set --
while IFS= read -r argument; do
  set -- "$@" "$argument"
done < <(python3 - <<'PY'
import tomllib

with open("deny.toml", "rb") as source:
    data = tomllib.load(source)
for entry in data.get("advisories", {}).get("ignore", []):
    advisory = entry.get("id")
    if advisory:
        print("--ignore")
        print(advisory)
PY
)

# GitHub refuses a shared runner's anonymous fetches at times: on 4 December 2026 it answered every
# fetch of a Supply Chain job with 403 for about 50 seconds, cargo's fetch of the OpenOT git
# dependency and cargo-deny's clone of the advisory database alike (specification 22, "CI
# reliability"). On a runner the gate's fetches from github.com carry the job's token, as the OpenOT
# checkout's clone does (scripts/checkout_openot_ref.sh): git takes it as its authorization header
# for github.com through its environment configuration, never on a command line or in the log.
# Cargo fetches git dependencies through git itself, which reads that configuration, and cargo-deny
# clones its advisory database with git.
if [[ -n "${GITHUB_TOKEN:-}" ]]; then
  index=${GIT_CONFIG_COUNT:-0}
  export "GIT_CONFIG_KEY_${index}=http.https://github.com/.extraheader"
  export "GIT_CONFIG_VALUE_${index}=AUTHORIZATION: basic $(printf 'x-access-token:%s' "${GITHUB_TOKEN}" | base64 | tr -d '\n')"
  export GIT_CONFIG_COUNT=$((index + 1))
fi
export CARGO_NET_GIT_FETCH_WITH_CLI=true

# cargo-audit fetches its advisory database with a library that reads no such configuration, so the
# gate fetches the database with git into target/advisory-db, a clone the first time and an update
# in place after, up to three times, after pauses of 15 and 30 seconds; every audit reads it there
# without fetching.
advisory_db_url=https://github.com/RustSec/advisory-db.git
advisory_db=target/advisory-db
fetch_advisory_db() {
  local attempt
  for attempt in 1 2 3; do
    if [[ -d "${advisory_db}/.git" ]]; then
      if git -C "${advisory_db}" fetch --quiet --depth 1 "${advisory_db_url}" HEAD &&
        git -C "${advisory_db}" checkout --quiet --detach FETCH_HEAD; then
        return 0
      fi
    elif git clone --quiet --depth 1 "${advisory_db_url}" "${advisory_db}"; then
      return 0
    fi
    if [[ ${attempt} -lt 3 ]]; then
      echo "The fetch of the advisory database failed; trying again in $((attempt * 15)) seconds" >&2
      sleep $((attempt * 15))
    fi
  done
  echo "The advisory database could not be fetched into ${advisory_db}, so cargo audit did not run" >&2
  return 1
}

run_cargo_audit() {
  local graph=$1
  shift
  cargo audit --json --db "${advisory_db}" --no-fetch --file "$graph" "$@"
}

# The root, the standalone firmware workspaces and the two fuzz harnesses are independent locked
# graphs, each read --locked, so that a lock its manifests have left behind fails here too
# (specification 24, "Dependency Exceptions"). Retain every reachable result instead of allowing
# one graph failure to hide the other.
status=0
cargo deny --locked check advisories licenses bans sources || status=1
cargo deny --locked --manifest-path firmware/trust-esp32c6/Cargo.toml \
  --config "$ROOT_DIR/deny.toml" check advisories licenses bans sources || status=1
cargo deny --locked --manifest-path firmware/trust-stm32u5a9/Cargo.toml \
  --config "$ROOT_DIR/deny.toml" check advisories licenses bans sources || status=1
# The fuzz harnesses build the root's crates: when a dependency change leaves their locks behind,
# refresh each from the root lock, so that it keeps the versions the product ships, for example
# `cp Cargo.lock fuzz/Cargo.lock && cargo metadata --format-version 1 --manifest-path fuzz/Cargo.toml >/dev/null`.
cargo deny --locked --manifest-path fuzz/Cargo.toml \
  --config "$ROOT_DIR/deny.toml" check advisories licenses bans sources || status=1
cargo deny --locked --manifest-path crates/trust-ads-server/fuzz/Cargo.toml \
  --config "$ROOT_DIR/deny.toml" check advisories licenses bans sources || status=1
if fetch_advisory_db; then
  run_cargo_audit Cargo.lock "$@" | python3 scripts/check_cargo_audit_policy.py \
    --allowlist scripts/cargo-audit-yanked-allowlist.json || status=1
  run_cargo_audit firmware/trust-esp32c6/Cargo.lock "$@" | \
    python3 scripts/check_cargo_audit_policy.py \
      --allowlist scripts/firmware-cargo-audit-yanked-allowlist.json || status=1
  run_cargo_audit firmware/trust-stm32u5a9/Cargo.lock "$@" | \
    python3 scripts/check_cargo_audit_policy.py \
      --allowlist scripts/firmware-cargo-audit-yanked-allowlist.json || status=1
  run_cargo_audit fuzz/Cargo.lock "$@" | python3 scripts/check_cargo_audit_policy.py \
    --allowlist scripts/cargo-audit-yanked-allowlist.json || status=1
  run_cargo_audit crates/trust-ads-server/fuzz/Cargo.lock "$@" | \
    python3 scripts/check_cargo_audit_policy.py \
      --allowlist scripts/cargo-audit-yanked-allowlist.json || status=1
else
  status=1
fi
# Every direct dependency of the repository's own crates is named by a source of its crate (specification 24, "Unused
# Dependencies"). The vendored crates of third_party/ keep their upstream manifests and are not read.
cargo machete --skip-target-dir crates examples firmware fuzz xtask || status=1
exit "$status"
