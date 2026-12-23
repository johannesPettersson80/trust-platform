use crate::deployment::program_store::Payload;
use crate::error::RuntimeError;
use crate::scheduler::{ReloadClaim, ResourceCommand};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
use trust_runtime_services::loading::deployment_hold;
use trust_runtime_services::loading::reload as reload_rules;
use trust_runtime_services::ports::BrokenBinding;
use trust_runtime_services::protocol::refused::Refused;

use super::resource_queue::queue_refusal;
use super::{ControlResponse, ControlState};

// `pause`, `resume`, `restart` and `shutdown` follow the shared resource rules
// (`trust_runtime_services::resource::operations`), which the shared request pipeline answers. It
// answers the pairing requests `pair.*` too (`trust_runtime_services::access::pairing`).

/// The shared `shutdown` reply, for the in-crate tests that call it directly.
#[cfg(test)]
pub(super) fn handle_shutdown(id: u64, _state: &ControlState) -> ControlResponse {
    trust_runtime_services::resource::operations::shutdown(id, None)
}

/// Answers `bytecode.reload`. The shared rules (`trust_runtime_services::loading::reload`) decide the
/// params, the resource and the bindings of the HMI that the web server serves; this handler only
/// queues the reload, waits for it and, once it committed, installs its program through the program
/// store (specification 34 §11.3).
pub(super) fn handle_bytecode_reload(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    // A computer hashes the image's signed bytes when it admits the change: it has no running scan
    // to spare the time, which a chip does (specification 44 §5.11).
    let change = match reload_rules::admit(id, params, state) {
        Ok(change) => change,
        Err(refusal) => return refusal,
    };
    // The change is installed before the reply, so it holds the runtime until it has been answered,
    // as an install does: no other client is given the hold in the middle of it (specification 34
    // §11.2, "The deployment hold").
    let _held = match deployment_hold::admit_change(id, change.hold.as_deref(), state) {
        Ok(held) => held,
        Err(refusal) => return refusal,
    };
    reload_on_resource(id, state, change.program.bytes, &change.broken, RELOAD_WAIT)
}

/// Keeps the program `image` of an online change that committed (specification 34 §11.3): the
/// project's program store installs it as a deployment of the program alone, since the change
/// brings no record, so the project keeps its `runtime.toml` and `io.toml`; a start after a stop,
/// or the next start of the process, runs it, and `program.active` reports it. A state with no
/// project folder, the IDE's shell, holds it in memory only. The retained values need no check:
/// the change migrated them, and a stop saves those of the changed program.
fn keep_online_change(state: &ControlState, image: &[u8]) -> reload_rules::Kept {
    let Some(root) = state.project_root.as_deref() else {
        return reload_rules::Kept::InMemory;
    };
    match crate::deployment::program_store::install(root, Payload::default(), image) {
        Ok(identity) => reload_rules::Kept::Installed(identity),
        Err(error) => reload_rules::Kept::NotInstalled(error.to_string()),
    }
}

/// How long a reload request waits for the scan thread to take it, and then for its commit result
/// once it has been taken (specification 11 section 6.7.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReloadWait {
    pub(super) take: Duration,
    pub(super) commit: Duration,
}

pub(super) const RELOAD_WAIT: ReloadWait = ReloadWait {
    take: reload_rules::TAKE_WAIT,
    commit: Duration::from_secs(60),
};

/// How a reload request's wait ended.
#[derive(Debug)]
pub(super) enum ReloadOutcome {
    /// The scan thread took the request and reported its commit or admission result.
    Applied(Result<(), RuntimeError>),
    /// The request was withdrawn before the scan thread took it, so it is never applied.
    Withdrawn,
    /// The scan thread dropped the request unapplied, because it stopped first.
    Stopped,
    /// The scan thread took the request, but no result arrived within the commit bound.
    Unknown,
}

/// Queues one reload for the scan thread and waits for its outcome. `broken` holds the bindings of
/// the HMI that the change accepted as broken, which the reply to an applied change lists.
pub(super) fn reload_on_resource(
    id: u64,
    state: &ControlState,
    bytes: Vec<u8>,
    broken: &[BrokenBinding],
    wait: ReloadWait,
) -> ControlResponse {
    let claim = ReloadClaim::default();
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let image = bytes.clone();
    let command = ResourceCommand::ReloadBytecode {
        bytes,
        claim: claim.clone(),
        respond_to: reply_tx,
    };
    if let Err(error) = state.resource.send_command(command) {
        return queue_refusal(id, error, state);
    }
    let outcome = await_reload(&claim, &reply_rx, wait);
    reload_reply(id, outcome, broken, state, &image)
}

/// Waits for the outcome of one queued reload. A reload the scan thread has not taken within
/// `wait.take` is withdrawn, so it cannot be applied after its caller was told that it timed out.
/// A reload that was taken already reports its own result.
pub(super) fn await_reload(
    claim: &ReloadClaim,
    replies: &Receiver<Result<(), RuntimeError>>,
    wait: ReloadWait,
) -> ReloadOutcome {
    match replies.recv_timeout(wait.take) {
        Ok(result) => ReloadOutcome::Applied(result),
        Err(RecvTimeoutError::Timeout) => {
            if claim.withdraw() {
                return ReloadOutcome::Withdrawn;
            }
            match replies.recv_timeout(wait.commit) {
                Ok(result) => ReloadOutcome::Applied(result),
                Err(_) => ReloadOutcome::Unknown,
            }
        }
        Err(RecvTimeoutError::Disconnected) => {
            if claim.withdraw() {
                ReloadOutcome::Stopped
            } else {
                ReloadOutcome::Unknown
            }
        }
    }
}

fn reload_reply(
    id: u64,
    outcome: ReloadOutcome,
    broken: &[BrokenBinding],
    state: &ControlState,
    image: &[u8],
) -> ControlResponse {
    let outcome = match outcome {
        ReloadOutcome::Applied(result) => match result {
            Ok(()) => reload_rules::ReloadOutcome::Applied(()),
            Err(err) => reload_rules::ReloadOutcome::Failed(Refused::from(&err)),
        },
        ReloadOutcome::Withdrawn => reload_rules::ReloadOutcome::Withdrawn,
        ReloadOutcome::Stopped => reload_rules::ReloadOutcome::Stopped,
        ReloadOutcome::Unknown => reload_rules::ReloadOutcome::Unknown,
    };
    // An applied reload refreshes the ADS server and installs its program before the reply. The
    // rules own the reply text.
    reload_rules::reply(id, outcome, broken, |()| {
        super::ads_handlers::refresh_ads_server_runtime_after_online_change(state)?;
        Ok(keep_online_change(state, image))
    })
}
