//! The journeys' `ctl` asks a command that only reads, or `service-token`, which replaces the token
//! that it creates, again while its reply ran out, at most `RETRIES` times, and runs every other
//! command once (checklist G412, W69). The command counts after `ctl`'s options. The client's words
//! for a reply that ran out are those of specification 11, 6.8.1; the replies here are given in
//! order, so each test knows how many times the command ran.

use std::process::{ExitStatus, Output};

use crate::runtime_process::{asking_again, RETRIES};

/// The client's error when the runtime's reply ran out, as `ctl` prints it.
const RAN_OUT: &str = "Error: no response within 750 ms\n";

#[cfg(unix)]
fn exit(code: u8) -> ExitStatus {
    std::os::unix::process::ExitStatusExt::from_raw(i32::from(code) << 8)
}

#[cfg(windows)]
fn exit(code: u8) -> ExitStatus {
    std::os::windows::process::ExitStatusExt::from_raw(u32::from(code))
}

fn reply(code: u8, stderr: &str) -> Output {
    Output {
        status: exit(code),
        stdout: Vec::new(),
        stderr: stderr.as_bytes().to_vec(),
    }
}

/// Runs `args` against `replies`, one per run in their order, and gives how many times the command
/// ran and the output it ended with.
fn ask(args: &[&str], replies: &[Output]) -> (usize, Output) {
    let mut ran = 0;
    let last = asking_again(args, || {
        ran += 1;
        replies[ran - 1].clone()
    });
    (ran, last)
}

/// A read whose reply ran out twice runs a third time, and that answer is the result. Catches a
/// helper that fails at the first late reply, as the retain journey did on a loaded Windows runner
/// (G412), and one that gives up a retry early.
#[test]
fn a_read_whose_reply_ran_out_is_asked_again_and_its_answer_counts() {
    let answer = reply(0, "");
    let replies = [reply(1, RAN_OUT), reply(1, RAN_OUT), answer.clone()];
    assert_eq!(
        ask(&["read", "Main.TotalParts", "Main.ShiftParts"], &replies),
        (3, answer)
    );
}

/// A command whose reply keeps running out runs once and `RETRIES` times again, and fails with the
/// last reply. Catches a helper that waits without end, or asks once too often.
#[test]
fn a_reply_that_keeps_running_out_fails_after_the_retries() {
    for command in ["status", "io-read", "health", "stats", "service-token"] {
        let replies = vec![reply(1, RAN_OUT); RETRIES + 3];
        let (ran, last) = ask(&[command], &replies);
        assert_eq!(ran, 1 + RETRIES, "{command}");
        assert_eq!(last, reply(1, RAN_OUT), "{command}");
    }
}

/// A command that changes the runtime runs once even when its reply ran out, as it may have taken
/// effect, and a read refused for another reason runs once. Catches a helper that writes or
/// restarts twice, or hides a refusal by asking again.
#[test]
fn a_change_or_another_failure_runs_once() {
    let ran_out_then_answered = [reply(1, RAN_OUT), reply(0, "")];
    for change in [
        &["io-write", "%MW0", "41"][..],
        &["write", "Main.Count", "3"],
        &["restart", "warm"],
        &["shutdown", "--exit"],
    ] {
        assert_eq!(
            ask(change, &ran_out_then_answered),
            (1, reply(1, RAN_OUT)),
            "{change:?}"
        );
    }
    let refused = reply(1, "Error: unknown variable 'Main.Gone'\n");
    assert_eq!(
        ask(&["read", "Main.Gone"], &[refused.clone(), reply(0, "")]),
        (1, refused)
    );
}

/// A `service-token` whose reply ran out runs again, and that answer is the result: a second one
/// for the service replaces the token that the first created (specification 11, 6.9.6), and `ctl`
/// wrote no token without a reply. Catches a helper that fails at the first late reply, as the
/// service tokens' tests did on a loaded Windows runner (W69).
#[test]
fn a_service_token_whose_reply_ran_out_is_asked_again_and_its_answer_counts() {
    let answer = reply(0, "");
    let args = [
        "service-token",
        "recipe",
        "--out",
        "secrets/recipe.token",
        "--role",
        "engineer",
    ];
    assert_eq!(
        ask(&args, &[reply(1, RAN_OUT), answer.clone()]),
        (2, answer)
    );
}

/// The command counts after `ctl`'s options, and an option's value is no command: a service's read
/// (`--token <token> read`) is asked again, and a change whose token reads like a command runs
/// once. Catches a helper that takes the first argument for the command, which left a service's
/// reads without a retry (W69), and one that takes an option's value for it.
#[test]
fn the_command_after_the_options_decides() {
    let ran_out_then_answered = [reply(1, RAN_OUT), reply(0, "")];
    for read in [
        &["--token", "a-service-token", "read", "Main.Level"][..],
        &["--endpoint", "tcp://127.0.0.1:1", "status"],
        &["--token=a-service-token", "io-read", "%IX0.0"],
        &["--bundle", "copy", "--token", "t", "health"],
    ] {
        assert_eq!(
            ask(read, &ran_out_then_answered),
            (2, reply(0, "")),
            "{read:?}"
        );
    }
    for change in [
        &["--token", "read", "write", "Main.Count", "3"][..],
        &["--token=status", "restart", "warm"],
    ] {
        assert_eq!(
            ask(change, &ran_out_then_answered),
            (1, reply(1, RAN_OUT)),
            "{change:?}"
        );
    }
}
