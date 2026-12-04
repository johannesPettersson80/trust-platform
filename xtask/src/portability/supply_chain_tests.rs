//! Test shell orchestration only; the real dependency policy runs in the batch.
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The gate's script beside a `cargo`, `python3`, `git` and `sleep` of the test's own. Each logs what
/// it was asked: `cargo` and `git` their arguments and the git configuration, and the
/// `CARGO_NET_GIT_FETCH_WITH_CLI`, that their environment gives them; `git` fails its first
/// `$GIT_FAILURES` commands as GitHub's 403 did, and a clone makes its folder a repository; `sleep`
/// returns at once.
fn fixture() -> Fixture {
    let root = trust_test_support::unique_temp_path("trust-lock-audits");
    fs::create_dir_all(root.join("scripts")).unwrap();
    fs::create_dir(root.join("bin")).unwrap();
    fs::write(
        root.join("scripts/supply_chain_gate.sh"),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../scripts/supply_chain_gate.sh"
        )),
    )
    .unwrap();
    for (name, body) in [
        (
            "cargo",
            r#"#!/bin/sh
printf '%s\n' "$*" >> "$AUDIT_COMMAND_LOG"
printf '%s|%s|%s|%s\n' "${CARGO_NET_GIT_FETCH_WITH_CLI-unset}" "${GIT_CONFIG_COUNT-unset}" \
  "${GIT_CONFIG_KEY_0-unset}" "${GIT_CONFIG_VALUE_0-unset}" >> "$CARGO_ENV_LOG"
case "$*" in *"$FAIL_FRAGMENT"*) if [ -n "$FAIL_FRAGMENT" ]; then exit 17; fi;; esac
printf '{}\n'
"#,
        ),
        (
            "python3",
            r#"#!/bin/sh
if [ "$1" = '-' ]; then
  if [ "$EMIT_EXCEPTION" = 1 ]; then
    printf '%s\n' --ignore RUSTSEC-2026-0110
  fi
else
  cat >/dev/null
fi
"#,
        ),
        (
            "git",
            r#"#!/bin/sh
printf '%s\n' "$*" >> "$GIT_COMMAND_LOG"
printf '%s|%s|%s\n' "${GIT_CONFIG_COUNT-unset}" "${GIT_CONFIG_KEY_0-unset}" \
  "${GIT_CONFIG_VALUE_0-unset}" >> "$GIT_ENV_LOG"
tries=$(( $(cat "$GIT_TRIES" 2>/dev/null || echo 0) + 1 ))
echo "$tries" > "$GIT_TRIES"
if [ "$tries" -le "${GIT_FAILURES:-0}" ]; then
  echo "fatal: unable to access the repository: The requested URL returned error: 403" >&2
  exit 128
fi
if [ "$1" = clone ]; then
  for folder; do :; done
  mkdir -p "$folder/.git"
fi
"#,
        ),
        (
            "sleep",
            "#!/bin/sh\nprintf '%s\\n' \"$1\" >> \"$SLEEP_LOG\"\n",
        ),
    ] {
        let path = root.join("bin").join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    Fixture(root)
}

/// What one run of the gate did.
struct GateRun {
    success: bool,
    /// Its standard output, then its standard error.
    output: String,
    cargo: Vec<String>,
    /// For each `cargo` command: `CARGO_NET_GIT_FETCH_WITH_CLI`, then git's configuration count,
    /// first key and first value, `unset` where the environment holds none.
    cargo_env: Vec<String>,
    git: Vec<String>,
    /// For each `git` command: git's configuration count, first key and first value.
    git_env: Vec<String>,
    sleeps: Vec<String>,
}

/// Runs the gate of `fixture` with `settings` in its environment, and without the job's token,
/// git's configuration or cargo's choice of git that the test's own environment may hold. Its logs
/// are named by `label`, so that two runs on one fixture keep apart.
fn run_gate(fixture: &Fixture, label: &str, settings: &[(&str, &str)]) -> GateRun {
    let log = |name: &str| fixture.0.join(format!("{label}-{name}.txt"));
    let mut paths = vec![fixture.0.join("bin")];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    // Exercise the native system shell, including macOS's Bash 3.2, from a directory outside the
    // fixture, so that the script finds its repository by its own path.
    let elsewhere = trust_test_support::unique_temp_path("trust-supply-chain-cwd");
    fs::create_dir_all(&elsewhere).unwrap();
    let result = Command::new("/bin/bash")
        .arg(fixture.0.join("scripts/supply_chain_gate.sh"))
        .current_dir(&elsewhere)
        .env_remove("GITHUB_TOKEN")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_KEY_0")
        .env_remove("GIT_CONFIG_VALUE_0")
        .env_remove("CARGO_NET_GIT_FETCH_WITH_CLI")
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("AUDIT_COMMAND_LOG", log("cargo"))
        .env("CARGO_ENV_LOG", log("cargo-env"))
        .env("GIT_COMMAND_LOG", log("git"))
        .env("GIT_ENV_LOG", log("git-env"))
        .env("GIT_TRIES", log("git-tries"))
        .env("SLEEP_LOG", log("sleep"))
        .envs(settings.iter().copied())
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&elsewhere);
    let lines = |name: &str| -> Vec<String> {
        fs::read_to_string(log(name))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    };
    GateRun {
        success: result.status.success(),
        output: format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        ),
        cargo: lines("cargo"),
        cargo_env: lines("cargo-env"),
        git: lines("git"),
        git_env: lines("git-env"),
        sleeps: lines("sleep"),
    }
}

/// Specification 24, "Dependency Exceptions": the root, the two standalone firmware workspaces and
/// the two fuzz harnesses are independent locked graphs, each checked by `cargo deny` and `cargo
/// audit`; "Unused Dependencies": `cargo machete` reads the repository's own crates; a failure of
/// any one check fails the gate after every other check ran. Specification 22, "CI reliability":
/// every audit reads the advisory database that the gate fetched with git, without fetching. Catches
/// a graph left out, such as a fuzz harness whose lock its manifests have left behind, unused
/// dependencies left unchecked, one check's failure hiding another's result, and an audit that
/// fetches its database itself, anonymously.
#[test]
fn every_lock_graph_is_audited_and_any_graph_failure_fails_the_gate() {
    for exceptions in [true, false] {
        for failure in [
            "",
            "deny --locked check",
            "--manifest-path firmware/",
            "--manifest-path firmware/trust-esp32c6/",
            "--manifest-path firmware/trust-stm32u5a9/",
            "--manifest-path fuzz/",
            "--manifest-path crates/trust-ads-server/fuzz/",
            "--no-fetch --file Cargo.lock",
            "--no-fetch --file firmware/",
            "--no-fetch --file firmware/trust-esp32c6/",
            "--no-fetch --file firmware/trust-stm32u5a9/",
            "--no-fetch --file fuzz/",
            "--no-fetch --file crates/trust-ads-server/fuzz/",
            "machete --skip-target-dir",
        ] {
            let fixture = fixture();
            let run = run_gate(
                &fixture,
                "gate",
                &[
                    ("FAIL_FRAGMENT", failure),
                    ("EMIT_EXCEPTION", if exceptions { "1" } else { "0" }),
                ],
            );
            assert_eq!(run.success, failure.is_empty(), "{failure}: {}", run.output);
            let commands = &run.cargo;
            assert_eq!(commands.len(), 11, "every independent check must run");
            assert_eq!(
                commands[0],
                "deny --locked check advisories licenses bans sources"
            );
            for (command, manifest) in commands[1..5].iter().zip([
                "firmware/trust-esp32c6/Cargo.toml",
                "firmware/trust-stm32u5a9/Cargo.toml",
                "fuzz/Cargo.toml",
                "crates/trust-ads-server/fuzz/Cargo.toml",
            ]) {
                assert!(
                    command.starts_with(&format!(
                        "deny --locked --manifest-path {manifest} --config "
                    )),
                    "{command}"
                );
                assert!(
                    command.ends_with(" check advisories licenses bans sources"),
                    "{command}"
                );
            }
            let suffix = if exceptions {
                " --ignore RUSTSEC-2026-0110"
            } else {
                ""
            };
            for (command, lock) in commands[5..10].iter().zip([
                "Cargo.lock",
                "firmware/trust-esp32c6/Cargo.lock",
                "firmware/trust-stm32u5a9/Cargo.lock",
                "fuzz/Cargo.lock",
                "crates/trust-ads-server/fuzz/Cargo.lock",
            ]) {
                assert_eq!(
                    *command,
                    format!(
                        "audit --json --db target/advisory-db --no-fetch --file {lock}{suffix}"
                    )
                );
            }
            assert_eq!(
                commands[10],
                "machete --skip-target-dir crates examples firmware fuzz xtask"
            );
            assert_eq!(
                run.git,
                ["clone --quiet --depth 1 https://github.com/RustSec/advisory-db.git target/advisory-db"],
                "the audits' database, fetched once with git"
            );
        }
    }
}

/// Specification 22, "CI reliability" (W62): on a runner the gate's fetches from github.com carry
/// the job's token as git's authorization header for github.com, through git's environment
/// configuration, which reaches the git that fetches cargo's git dependencies
/// (`CARGO_NET_GIT_FETCH_WITH_CLI`), cargo-deny's advisory database and the audits' database;
/// without a token no header is set, and cargo still fetches through git. The header is HTTP Basic
/// (RFC 7617) of `x-access-token:<token>`, in base64. Catches the anonymous fetches that GitHub
/// refused with 403 on 4 December 2026, a cargo that fetches with its own library, which sends no
/// header, a header with an empty token, and a token that reaches a command line or the output.
#[test]
fn the_gates_fetches_from_github_carry_the_jobs_token_and_never_show_it() {
    let token = "ghs_ExampleJobToken0123456789";
    let credentials = "eC1hY2Nlc3MtdG9rZW46Z2hzX0V4YW1wbGVKb2JUb2tlbjAxMjM0NTY3ODk=";
    let configured =
        format!("1|http.https://github.com/.extraheader|AUTHORIZATION: basic {credentials}");

    let on_a_runner = fixture();
    let run = run_gate(&on_a_runner, "token", &[("GITHUB_TOKEN", token)]);
    assert!(run.success, "{}", run.output);
    assert_eq!(run.cargo_env.len(), 11, "every cargo command");
    for line in &run.cargo_env {
        assert_eq!(*line, format!("true|{configured}"));
    }
    assert_eq!(run.git_env, [configured.as_str()]);
    for text in run.cargo.iter().chain(&run.git).chain([&run.output]) {
        assert!(
            !text.contains(token) && !text.contains(credentials),
            "the token shown: {text}"
        );
    }

    let elsewhere = fixture();
    let run = run_gate(&elsewhere, "anonymous", &[]);
    assert!(run.success, "{}", run.output);
    assert_eq!(run.cargo_env.len(), 11, "every cargo command");
    for line in &run.cargo_env {
        assert_eq!(line, "true|unset|unset|unset");
    }
    assert_eq!(run.git_env, ["unset|unset|unset"]);
}

/// Specification 22, "CI reliability" (W62): the audits' advisory database is fetched with git into
/// target/advisory-db, a clone the first time and an update in place after, up to three times,
/// after pauses of 15 and 30 seconds; when the third fetch fails no audit runs, and the gate fails
/// after its other checks. Catches a fetch tried once, which a 403 of GitHub fails, a gate that
/// clones again over the database it holds, and a failed fetch that passes the gate or hides the
/// other checks' results.
#[test]
fn the_audits_database_is_fetched_again_after_a_transient_failure() {
    let clone =
        "clone --quiet --depth 1 https://github.com/RustSec/advisory-db.git target/advisory-db";
    let checkout = fixture();
    let first = run_gate(&checkout, "first", &[("GIT_FAILURES", "2")]);
    assert!(first.success, "{}", first.output);
    assert_eq!(first.git, [clone, clone, clone]);
    assert_eq!(first.sleeps, ["15", "30"]);
    assert_eq!(
        first
            .cargo
            .iter()
            .filter(|command| command.contains(" --db target/advisory-db --no-fetch "))
            .count(),
        5
    );

    let next = run_gate(&checkout, "next", &[]);
    assert!(next.success, "{}", next.output);
    assert_eq!(
        next.git,
        [
            "-C target/advisory-db fetch --quiet --depth 1 https://github.com/RustSec/advisory-db.git HEAD",
            "-C target/advisory-db checkout --quiet --detach FETCH_HEAD",
        ]
    );
    assert!(next.sleeps.is_empty(), "{:?}", next.sleeps);

    let refused_everywhere = fixture();
    let refused = run_gate(&refused_everywhere, "refused", &[("GIT_FAILURES", "3")]);
    assert!(!refused.success, "{}", refused.output);
    assert_eq!(refused.git, [clone, clone, clone]);
    assert_eq!(refused.sleeps, ["15", "30"]);
    assert!(
        refused
            .cargo
            .iter()
            .all(|command| !command.starts_with("audit")),
        "{:?}",
        refused.cargo
    );
    assert_eq!(
        refused.cargo.len(),
        6,
        "cargo deny's five graphs and cargo machete still run"
    );
    assert!(
        refused
            .output
            .contains("could not be fetched into target/advisory-db"),
        "{}",
        refused.output
    );
}

#[test]
fn cached_ci_tools_are_replaced_by_the_selected_versions() {
    for (workflow, step, expected) in [
        (
            include_str!("../../../.github/workflows/ci.yml"),
            "Install cargo-deny, cargo-audit and cargo-machete",
            &[
                ("cargo-deny", "0.20.2"),
                ("cargo-audit", "0.22.2"),
                ("cargo-machete", "0.9.2"),
            ][..],
        ),
        (
            include_str!("../../../.github/workflows/ci.yml"),
            "Install wasm-pack",
            &[("wasm-pack", "0.15.0")][..],
        ),
        (
            include_str!("../../../.github/workflows/release.yml"),
            "Install wasm-pack",
            &[("wasm-pack", "0.15.0")][..],
        ),
    ] {
        let fixture = fixture();
        let cargo_bin = fixture.0.join(".cargo/bin");
        fs::create_dir_all(&cargo_bin).unwrap();
        let cargo = cargo_bin.join("cargo");
        fs::write(
            &cargo,
            r#"#!/bin/sh
if [ "$1" = install ]; then
  printf '%s\n' "$4" > "$HOME/$2-version"
elif [ "$2" = --version ]; then
  printf 'cargo-%s %s\n' "$1" "$(cat "$HOME/cargo-$1-version")"
else
  exit 19
fi
"#,
        )
        .unwrap();
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
        let wasm_pack = cargo_bin.join("wasm-pack");
        fs::write(
            &wasm_pack,
            "#!/bin/sh\nprintf 'wasm-pack %s\\n' \"$(cat \"$HOME/wasm-pack-version\")\"\n",
        )
        .unwrap();
        fs::set_permissions(&wasm_pack, fs::Permissions::from_mode(0o755)).unwrap();
        for (tool, _) in expected {
            fs::write(fixture.0.join(format!("{tool}-version")), "0.0.1\n").unwrap();
        }
        let step_marker = format!("      - name: {step}\n");
        let step_body = workflow.split_once(&step_marker).unwrap().1;
        let run_body = step_body.split_once("        run: |\n").unwrap().1;
        let script = run_body
            .lines()
            .take_while(|line| line.starts_with("          ") || line.is_empty())
            .map(|line| line.strip_prefix("          ").unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n");
        let result = Command::new("/bin/bash")
            .args(["-ec", &script])
            .env("HOME", &fixture.0)
            .env("PATH", format!("{}:/usr/bin:/bin", cargo_bin.display()))
            .env("GITHUB_PATH", fixture.0.join("github-path"))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{step}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        for (tool, version) in expected {
            assert_eq!(
                fs::read_to_string(fixture.0.join(format!("{tool}-version"))).unwrap(),
                format!("{version}\n"),
                "{step} must replace cached {tool}"
            );
        }
    }
}
