//! `diagnose`: a socket block's `Diagnose` (specification 25 §5.13; specification 49 §8 item 4).
//! The canvas sends the block's link and the control endpoint and token of its runtime, as
//! `Traffic` reaches it; this asks that runtime's `comm.diagnose` and answers the drawer the steps,
//! each with its name, `ok` or `failed`, its time and its result as `trust-runtime ctl diagnose`
//! prints them, and the sentence that names the cause; or, in their place, the runtime's refusal or
//! why the runtime cannot be reached.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use trust_runtime_client::diagnose::{self, Diagnosis};

use super::act::CanvasActRequest;
use crate::actions::write;
use crate::texts::graph as texts;

/// The wait for the runtime to take the connection. Its answer may take as long as the block's
/// `Timeout`, so the answer has [`diagnose::REPLY_TIMEOUT`].
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

/// The arguments of `diagnose`: the block's link (`tcp:Main.Scale`).
#[derive(Debug, Deserialize)]
pub(super) struct DiagnoseArgs {
    #[serde(default)]
    link: String,
}

/// `diagnose`: tests the link of the block that `args` names at the runtime that `request.runtime`
/// reaches, and answers the drawer's result: `steps`, `cause` and `ok`, whether no step failed; or
/// `error`. Without a runtime nothing is sent.
pub(super) fn diagnose(request: &CanvasActRequest, args: &DiagnoseArgs) -> Value {
    let link = args.link.trim();
    match diagnosis(request, link) {
        Ok(diagnosis) => json!({
            "steps": diagnosis
                .steps
                .iter()
                .map(|step| json!({
                    "step": step.step,
                    "outcome": step.outcome(),
                    "time": step.time(),
                    "result": step.result,
                    "ok": step.ok,
                }))
                .collect::<Vec<_>>(),
            "cause": diagnosis.cause,
            "ok": diagnosis.ok(),
        }),
        Err(error) => json!({ "error": error }),
    }
}

/// The diagnosis that the block's runtime answers, or the text to show in its place.
fn diagnosis(request: &CanvasActRequest, link: &str) -> Result<Diagnosis, String> {
    let Some(runtime) = request.live() else {
        return Err(texts::diagnose_unanswered(link));
    };
    let mut client =
        write::connect_with_token(&runtime.endpoint, runtime.token.as_deref(), CONNECT_TIMEOUT)?;
    client
        .set_timeout(diagnose::REPLY_TIMEOUT)
        .map_err(|error| error.to_string())?;
    diagnose::run(&mut client, link).map_err(write::error_text)
}

#[cfg(test)]
#[path = "diagnose_tests.rs"]
mod tests;
