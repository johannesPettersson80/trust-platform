//! `trust-runtime computer`, which installs a runtime that the tools then reach at its `tls://`
//! control endpoint (specification 34 TARGET-11, "Command line"): the JSON lines of `--json`, the
//! terminal's lines and the exit status, against a computer that does not answer.

use std::process::Output;

use serde_json::{json, Value};

use super::known_runtimes::data_folder_of;
use super::{stderr_of, stdout_of, trust_runtime, unique_dir};

/// Runs `trust-runtime computer <args>` with a data folder of its own and no input.
fn computer(args: &[&str]) -> Output {
    let home = unique_dir("computer-command");
    let (variable, _) = data_folder_of(&home);
    let output = trust_runtime()
        .env(variable, &home)
        .arg("computer")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run trust-runtime computer");
    let _ = std::fs::remove_dir_all(&home);
    output
}

fn json_lines(output: &Output) -> Vec<Value> {
    stdout_of(output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line}")))
        .collect()
}

// TARGET-11, "Command line": with `--json` each step is one JSON line on the output, a step that
// starts carries the terminal's words as `text`, and the end is
// `{"result":"failed","step":<step>,"error":<reason>}`; "Signing in": a computer that does not
// answer is named with its port, and the user reads what to check. Catches steps written as text
// on the output, a started step without its words, a failure without its result line, and an exit
// status of success.
#[test]
fn an_install_on_a_computer_that_does_not_answer_ends_at_connect_in_json_lines() {
    // A computer that does not answer: a loopback port where every connection is refused, held for
    // the whole test so that no other socket takes it.
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
    let target = format!("debian@127.0.0.1:{port}");
    let output = computer(&["install", "--ssh", &target, "--json"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert_eq!(
        json_lines(&output),
        [
            json!({
                "step": "connect",
                "state": "started",
                "text": format!("Connecting to 127.0.0.1 on port {port}"),
            }),
            json!({
                "result": "failed",
                "step": "connect",
                "error": format!(
                    "127.0.0.1 does not answer on port {port}. Is it switched on, in this network, \
                     and is SSH turned on there?"
                ),
            }),
        ]
    );
}

// TARGET-11, "The service": a runtime's name is 1 to 32 ASCII letters, digits and underscores
// beginning with a letter. Catches a name checked only on the computer, after the connection.
#[test]
fn a_runtime_name_against_the_rule_ends_the_install_before_it_connects() {
    let refused = trust_test_support::refused_loopback_port();
    let target = format!("debian@127.0.0.1:{}", refused.port());
    let output = computer(&["install", "--ssh", &target, "--name", "line-2", "--json"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert_eq!(
        json_lines(&output),
        [json!({
            "result": "failed",
            "step": "check",
            "error": "A runtime's name has 1 to 32 letters, digits and underscores, and starts with \
                      a letter. `line-2` does not fit.",
        })]
    );
}

// TARGET-11, "Command line": on the terminal each step is shown, and a failure ends the command
// with its reason and a failed status; nothing goes to the output. Catches a removal that reports
// success, and step lines mixed into the output that a script reads.
#[test]
fn a_removal_on_the_terminal_shows_its_step_and_the_reason_it_failed() {
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
    let target = format!("debian@127.0.0.1:{port}");
    let output = computer(&["remove", "--ssh", &target]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    let errors = stderr_of(&output);
    assert!(
        errors.contains(&format!("Connecting to 127.0.0.1 on port {port}...\n")),
        "{errors}"
    );
    assert!(
        errors.contains(&format!("127.0.0.1 does not answer on port {port}. Is it")),
        "{errors}"
    );
}

// TARGET-11, "Command line": `--ssh <user>@<computer>[:<port>]`. Catches a target without a user
// taken as a host name, which would sign in as nobody knows whom.
#[test]
fn an_ssh_target_without_a_user_is_refused_before_anything_starts() {
    let output = computer(&["update", "--ssh", "127.0.0.1", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "", "a step started");
    assert!(
        stderr_of(&output).contains("--ssh takes <user>@<computer>[:<port>], not `127.0.0.1`"),
        "{}",
        stderr_of(&output)
    );
}
