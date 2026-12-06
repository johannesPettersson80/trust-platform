//! The decision rules of `bytecode.reload` (specification 11 section 6.7.1), shared by every runtime:
//! the params, the resource rule, the check of the bindings of the HMI that the runtime serves
//! (specification 39 §16.4 item 6), the bound on the wait for a boundary and the reply to each way a
//! queued reload ends.
//!
//! The platform queues the reload and waits for its outcome, because the waits need its threads and
//! its clock. [`admit`] decides a request before it is queued, and [`reply`] answers it once the wait
//! has ended. Nothing here holds a channel, a thread or a clock. A computer's scan thread and a chip's
//! resource loop (`runner/online_change.rs`) apply the queued change at a boundary; both withdraw it
//! after [`TAKE_WAIT`] when no boundary took it.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use serde::Deserialize;
use serde_json::json;
use trust_runtime_core::native::signature::Prehash;
use trust_runtime_core::scheduler::ResourceState;

use super::hmi_bindings::{self, Change};
use crate::dispatch::transfers::{take_complete, transfer_member};
use crate::ports::{BrokenBinding, ControlHost};
use crate::protocol::ControlResponse;
use crate::resource::replies::{hung_refusal, resource_not_running, RESOURCE_NOT_RUNNING};
use crate::status::{check_number_members, invalid_params, MemberKind};
use crate::transfer::TransferId;

/// The operation this module decides.
pub const OPERATION: &str = "bytecode.reload";

/// The program of an admitted `bytecode.reload`: its bytes, and the SHA-512 of the bytes its
/// signature covers when the transfer session built it as an upload's parts arrived (specification
/// 44 §5.11); `None` for bytes given in the request itself, which the device's check hashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadImage {
    /// The program's bytes.
    pub bytes: Vec<u8>,
    /// The hash of the bytes its signature covers, when the session built it.
    pub prehash: Option<Prehash>,
}

/// An admitted `bytecode.reload`: the program to queue, and the bindings of the HMI that the runtime
/// serves which the request accepted as broken (specification 39 §16.4 item 6), which the reply to
/// the applied change lists ([`reloaded`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedChange {
    /// The program to queue.
    pub program: ReloadImage,
    /// The bindings that the change breaks, which the request accepted; empty when it breaks none.
    pub broken: Vec<BrokenBinding>,
}

/// How long a reload request waits for the resource to take it, on every runtime: five seconds
/// (specification 11 §6.7.1). A request that no boundary has taken by then is withdrawn and never
/// applied, and its reply is `reload timeout`.
pub const TAKE_WAIT: Duration = Duration::from_secs(5);

/// The params of `bytecode.reload`: the program's bytes in standard base64. Fields the rule does not
/// read are ignored; `accept_broken_bindings` is read on its own ([`admit`]).
#[derive(Debug, Deserialize)]
struct BytecodeReloadParams {
    bytes: String,
}

/// Where the program of a request comes from: its `bytes`, or the complete transfer it names
/// (specification 34, PORT-05).
enum Source {
    /// The program's bytes, decoded from `bytes`.
    Bytes(Vec<u8>),
    /// The transfer whose bytes are the program. It is taken only once the request is accepted.
    Transfer(TransferId),
}

/// Decides a `bytecode.reload` before it is queued, and returns the program to queue with the
/// bindings of the HMI that it accepted as broken.
///
/// The first failing check is the reply. The params come first (`missing params`,
/// `invalid params: <reason>`, `invalid bytecode: <base64 error>`, then an `accept_broken_bindings`
/// that is not true or false), then a hung resource (`hung_refusal`), then a stopped resource,
/// which is named with its state. A `transfer` is taken only after those checks pass, so a refused
/// request leaves the transfer open; a transfer that is incomplete or unknown is refused with the
/// session's own message. Last, on a runtime that serves an HMI, the active bundle's bindings are
/// checked against the program (specification 39 §16.4 item 6): a program that breaks one is
/// refused with `hmi_bindings_broken`, unless the request has `accept_broken_bindings: true`, and
/// a check that cannot run refuses it with its reason. The scan's own checks of the change follow
/// at its boundary (specification 11 §6.7.1).
///
/// # Errors
///
/// The refusal reply. Nothing is queued for a refused request.
pub fn admit<H: ControlHost>(
    id: u64,
    params: Option<serde_json::Value>,
    host: &H,
) -> Result<AdmittedChange, ControlResponse> {
    let accept = params
        .as_ref()
        .and_then(|params| params.get("accept_broken_bindings").cloned());
    let source = decode(id, params)?;
    let accept_broken_bindings = hmi_bindings::accepted(id, accept.as_ref())?;
    if host.is_hung() {
        return Err(hung_refusal(id));
    }
    // A stopped resource has no scan thread to apply the change, so the request is refused instead
    // of waiting for a reply that cannot come.
    let resource = host.resource_state();
    if matches!(resource, ResourceState::Stopped) {
        return Err(resource_not_running(id, resource));
    }
    let program = match source {
        Source::Bytes(bytes) => ReloadImage {
            bytes,
            prehash: None,
        },
        Source::Transfer(transfer) => take_complete(id, transfer, host)
            .map(|(bytes, prehash)| ReloadImage { bytes, prehash })?,
    };
    let broken = hmi_bindings::judged(
        id,
        Change::Online,
        host.broken_hmi_bindings(&program.bytes),
        accept_broken_bindings,
    )?;
    Ok(AdmittedChange { program, broken })
}

/// Reads the params: `bytes` or `transfer`, and not both.
fn decode(id: u64, params: Option<serde_json::Value>) -> Result<Source, ControlResponse> {
    let Some(params) = params else {
        return Err(ControlResponse::error(id, "missing params".to_string()));
    };
    let has_bytes = params.get("bytes").is_some();
    let has_transfer = params.get("transfer").is_some();
    match (has_bytes, has_transfer) {
        (false, true) => Ok(Source::Transfer(transfer_member(id, &params)?)),
        (true, true) => Err(invalid_params(
            id,
            "give either bytes or transfer, not both",
        )),
        _ => decode_bytes(id, params).map(Source::Bytes),
    }
}

/// Reads `bytes` and decodes the program bytes from their base64 text.
fn decode_bytes(id: u64, params: serde_json::Value) -> Result<Vec<u8>, ControlResponse> {
    check_number_members(id, &params, &[("bytes", MemberKind::Text)])?;
    let params: BytecodeReloadParams = match serde_json::from_value(params) {
        Ok(parsed) => parsed,
        Err(err) => return Err(ControlResponse::error(id, format!("invalid params: {err}"))),
    };
    BASE64_STANDARD
        .decode(params.bytes.as_bytes())
        .map_err(|err| ControlResponse::error(id, format!("invalid bytecode: {err}")))
}

/// How a queued reload ended, as the platform's wait reports it.
#[derive(Debug)]
pub enum ReloadOutcome<M> {
    /// The scan thread applied the reload. `M` is the metadata of the program it now runs.
    Applied(M),
    /// The scan thread refused the reload. The text is its error.
    Failed(String),
    /// The reload was withdrawn before the scan thread took it, so it was never applied.
    Withdrawn,
    /// The scan thread stopped before it applied the reload.
    Stopped,
    /// The scan thread took the reload, but its commit result did not arrive within the bound.
    Unknown,
}

/// The reply to an applied online change: `reloaded`, with the bindings of the HMI that it
/// accepted as broken (`broken`, each with file, line and message) when there are any
/// (specification 39 §16.4 item 6).
#[must_use]
#[allow(
    clippy::missing_panics_doc,
    reason = "the serde_json::json! conversion of this value cannot fail"
)]
pub fn reloaded(id: u64, broken: &[BrokenBinding]) -> ControlResponse {
    let mut result = json!({ "status": "reloaded" });
    if !broken.is_empty() {
        result["broken"] = hmi_bindings::listed(broken);
    }
    ControlResponse::ok(id, result)
}

/// The reply to a queued reload, from how its wait ended. `broken` holds the bindings of the HMI
/// that the change accepted as broken ([`AdmittedChange`]), which the reply to an applied change
/// lists ([`reloaded`]).
///
/// An applied reload calls `publish` once, before the reply, with the new metadata: the platform
/// stores that metadata and refreshes what depends on it there. An error from `publish` is the
/// reply, so the reload is not reported as `reloaded`. The other outcomes do not call `publish`.
#[must_use]
pub fn reply<M>(
    id: u64,
    outcome: ReloadOutcome<M>,
    broken: &[BrokenBinding],
    publish: impl FnOnce(M) -> Result<(), String>,
) -> ControlResponse {
    match outcome {
        ReloadOutcome::Applied(metadata) => match publish(metadata) {
            Ok(()) => reloaded(id, broken),
            Err(error) => ControlResponse::error(id, error),
        },
        ReloadOutcome::Failed(error) => ControlResponse::error(id, error),
        ReloadOutcome::Withdrawn => ControlResponse::error(id, "reload timeout".to_string()),
        ReloadOutcome::Stopped => ControlResponse::error_with_code(
            id,
            "resource stopped before the reload was applied".to_string(),
            RESOURCE_NOT_RUNNING,
        ),
        ReloadOutcome::Unknown => {
            ControlResponse::error(id, "reload commit outcome is unknown".to_string())
        }
    }
}

#[cfg(test)]
mod contract_tests;
