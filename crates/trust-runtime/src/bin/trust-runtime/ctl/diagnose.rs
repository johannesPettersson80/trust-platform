//! `trust-runtime ctl diagnose <link>`: tests a socket block's link step by step and prints a line
//! per step, its name, `ok` or `failed`, its time and its result in columns, then the cause
//! (specification 49 §8 item 4). The command ends with 0 when no step failed and 1 otherwise. The
//! client crate asks for it (`trust_runtime_client::diagnose`).

use std::time::Duration;

use trust_runtime_client::diagnose;

use super::install::{connect, step_failed};
use super::ResolvedControlTarget;

/// How long the command waits for the answer: the steps end within the block's `Timeout`, and an
/// operating system gives up a connection or a name well within this.
const DIAGNOSIS_REPLY_TIMEOUT: Duration = Duration::from_mins(3);

/// Prints the diagnosis of the block whose link is `link`, of the runtime at `target`, and ends
/// the process with 1 when a step failed.
///
/// # Errors
///
/// A request the runtime refuses, such as for a link that no TCP or UDP block has, and an answer
/// that is no diagnosis.
pub(super) fn run(target: &ResolvedControlTarget, link: &str) -> anyhow::Result<()> {
    let (mut client, _) = connect(&target.endpoint, target.auth_token.as_deref())?;
    client.set_timeout(DIAGNOSIS_REPLY_TIMEOUT)?;
    let diagnosis =
        diagnose::run(&mut client, link).map_err(|error| step_failed(diagnose::REQUEST, &error))?;
    for step in &diagnosis.steps {
        outln!("{}", step.line());
    }
    outln!("{}", diagnosis.cause);
    if diagnosis.ok() {
        return Ok(());
    }
    crate::output::flush()?;
    std::process::exit(1)
}
