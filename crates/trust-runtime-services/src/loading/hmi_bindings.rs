//! The check of a program change against the bindings of the HMI that the runtime serves
//! (specification 39 §16.4 item 6), as every way to change the program through the control
//! protocol asks it: an installation, `program.install` (specification 34 §11.2), and an online
//! change, `bytecode.reload` (§11.3). The platform finds the bindings that the new program breaks
//! (`ControlHost::broken_hmi_bindings`); this module reads the request's `accept_broken_bindings`,
//! judges the change, and lists the bindings that it accepted in its reply and its audit record.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde_json::{json, Value};

use crate::ports::BrokenBinding;
use crate::protocol::ControlResponse;
use crate::status::invalid_params;

/// The error code of a change that is refused because it breaks bindings of the HMI.
pub const BINDINGS_BROKEN: &str = "hmi_bindings_broken";

/// The change whose bindings are judged, which its refusal names with what to do instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    /// An installation, `program.install`: the program and an updated bundle can be deployed
    /// together (`POST /api/deploy`).
    Install,
    /// An online change, `bytecode.reload`: an updated bundle is checked against the running
    /// program, so it can be deployed only once the change has run.
    Online,
}

/// Reads a request's `accept_broken_bindings` member, `member`: absent is no acceptance.
///
/// # Errors
///
/// `invalid params: accept_broken_bindings must be true or false` for any other value.
pub(crate) fn accepted(id: u64, member: Option<&Value>) -> Result<bool, ControlResponse> {
    match member {
        None => Ok(false),
        Some(accept) => accept
            .as_bool()
            .ok_or_else(|| invalid_params(id, "accept_broken_bindings must be true or false")),
    }
}

/// Judges `change`: the bindings that it breaks, as the platform found them (`bindings`), are
/// returned when there are none or the request accepts them (`accept`), and otherwise refuse the
/// change.
///
/// # Errors
///
/// A refusal with the code [`BINDINGS_BROKEN`] that names each broken binding by file, line and
/// message and lists them in its result (`broken`); or `the HMI binding check could not run`
/// with the platform's reason when the check could not run.
pub(crate) fn judged(
    id: u64,
    change: Change,
    bindings: Result<Vec<BrokenBinding>, String>,
    accept: bool,
) -> Result<Vec<BrokenBinding>, ControlResponse> {
    let broken = bindings.map_err(|error| {
        ControlResponse::error(id, format!("the HMI binding check could not run: {error}"))
    })?;
    if broken.is_empty() || accept {
        return Ok(broken);
    }
    let named: Vec<String> = broken
        .iter()
        .map(|binding| format!("{}:{}: {}", binding.file, binding.line, binding.message))
        .collect();
    let named = named.join("; ");
    let refusal = match change {
        Change::Install => format!(
            "the program would break bindings of the active HMI: {named}; deploy it with an updated HMI bundle, or accept the broken bindings"
        ),
        Change::Online => format!(
            "the online change would break bindings of the active HMI: {named}; accept the broken bindings to change the program, then deploy the HMI updated for it"
        ),
    };
    Err(ControlResponse::error_with_code_and_result(
        id,
        refusal,
        BINDINGS_BROKEN,
        json!({ "broken": listed(&broken) }),
    ))
}

/// `broken` as the replies list it: each binding's file, line and message, as `POST /api/deploy`
/// lists them (specification 39 §16.4 item 6).
pub(crate) fn listed(broken: &[BrokenBinding]) -> Value {
    broken
        .iter()
        .map(|binding| {
            json!({ "file": binding.file, "line": binding.line, "message": binding.message })
        })
        .collect()
}

/// The details of the audit record of a change that `response` answered: the bindings of the HMI
/// that it accepted as broken, as its reply lists them, when there are any (specification 11,
/// "Runtime control audit and debug projection"; specification 39 §16.4 item 6). A refused change
/// names them in its error.
#[must_use]
pub fn audit_details(response: &ControlResponse) -> Option<Value> {
    let broken = response.result.as_ref()?.get("broken")?;
    response
        .ok
        .then(|| json!({ "accepted_broken_bindings": broken }))
}
