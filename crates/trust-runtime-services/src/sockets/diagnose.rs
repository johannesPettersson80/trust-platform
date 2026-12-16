//! `comm.diagnose` (Engineer): a TCP or UDP block's link tested step by step (specification 49 §8
//! item 4). The runtime runs the steps, whose words the portable core gives; the answer lists
//! each step with its result, whether it is what a working link gives and how long it took, and
//! the sentence that names the cause. A runtime whose network is polled between the scans, a
//! device's, takes the steps over several passes of its loop and answers when they end
//! ([`Diagnosis::Deferred`]); the request is then accepted with `{"diagnosis": "running"}`, which
//! the loop replaces by the answer.

use alloc::format;
use alloc::string::{String, ToString};

use serde_json::{json, Value as JsonValue};
use trust_runtime_core::sockets::diagnose::Report;

use crate::ports::{Diagnosis, ResourcePort};
use crate::protocol::ControlResponse;
use crate::status::{invalid_params, validate_object_fields};

/// The code of the refusal for a link that no TCP or UDP block of the program has.
pub const NO_BLOCK: &str = "no_block";

/// Answers `comm.diagnose` `{"link": "<name>"}`: `{"steps": [{"step": "name", "result": "...",
/// "ok": true, "ms": <n>}, ...], "cause": "..."}`.
#[must_use]
pub fn run<H: ResourcePort>(id: u64, params: Option<&JsonValue>, host: &H) -> ControlResponse {
    let link = match parse(params) {
        Ok(link) => link,
        Err(reason) => return invalid_params(id, &reason),
    };
    match host.diagnose_link(&link) {
        Diagnosis::Done(report) => ControlResponse::ok(id, report_json(&report)),
        Diagnosis::Deferred => ControlResponse::ok(id, json!({ "diagnosis": "running" })),
        Diagnosis::NoBlock => no_block(id, &link),
        Diagnosis::Busy => ControlResponse::error(
            id,
            String::from("a diagnosis is running: ask again when it has ended"),
        ),
    }
}

/// The refusal for `link`, which no TCP or UDP block of the program has.
#[must_use]
pub fn no_block(id: u64, link: &str) -> ControlResponse {
    ControlResponse::error_with_code(
        id,
        format!("no block for '{link}': no TCP or UDP block has this link"),
        NO_BLOCK,
    )
}

/// `comm.diagnose`'s one parameter, `link`.
fn parse(params: Option<&JsonValue>) -> Result<String, String> {
    const FIELDS: [&str; 1] = ["link"];
    let params = params.ok_or("missing params")?;
    validate_object_fields(params, &FIELDS, &FIELDS)?;
    Ok(params
        .get("link")
        .ok_or("missing link")?
        .as_str()
        .ok_or("link must be a link's name")?
        .to_string())
}

/// A diagnosis as `comm.diagnose` answers it.
#[must_use]
pub fn report_json(report: &Report) -> JsonValue {
    let steps: JsonValue = report
        .steps
        .iter()
        .map(|step| {
            json!({
                "step": step.kind.name(),
                "result": step.result,
                "ok": step.ok,
                "ms": step.ms,
            })
        })
        .collect();
    json!({ "steps": steps, "cause": report.cause })
}

#[cfg(test)]
mod tests;
