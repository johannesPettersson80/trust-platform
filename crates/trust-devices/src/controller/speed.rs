//! The controller bar's simulation speed row (specification 25 §6.1; specification 35, B9.2): the
//! speed of the selected target, and why it cannot change now. A runtime that the window connects
//! to shows the row in every state, with the step that makes its speed changeable (owner, 14
//! December 2026: the speed control is there for external runtimes); the Simulator and a runtime
//! that the extension launches show it while their clock is simulated.

use serde::Serialize;
use serde_json::json;
use trust_runtime::security::required_role_for_control_request;

use super::{Facts, Owner, Phase, Request};
use crate::texts::controller as texts;
use crate::view::status::RuntimeStatus;

/// The speed row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpeedRow {
    /// The speed in words, such as `1×`, `5×`, or `3.2× of 5×` while the runtime falls behind;
    /// `None` when the runtime gives no speed, and for a target whose runtime does not run: its
    /// speed is the project's saved one, which the language server reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The speed the runtime is set to, which the speed chooser marks as the current one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// Why the speed cannot change now; `None` while the row's speed is the button that changes
    /// it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl SpeedRow {
    fn blocked(reason: impl Into<String>) -> Self {
        Self {
            text: None,
            scale: None,
            reason: Some(reason.into()),
        }
    }
}

/// The request that sets a runtime's simulated clock to `scale` at once.
#[must_use]
pub fn speed_request(scale: u32) -> Request {
    Request {
        kind: "config.set",
        params: Some(json!({ "simulation.time_scale": scale })),
    }
}

/// The speed row of the target that `facts` describe in `phase`, `None` when it shows none.
/// `absent` says that the runtime is known not to answer.
pub(super) fn row(
    facts: &Facts<'_>,
    phase: Phase,
    status: Option<&RuntimeStatus>,
    absent: bool,
) -> Option<SpeedRow> {
    if facts.owner != Owner::Session {
        // The Simulator's clock is always simulated; a runtime that the extension launches says
        // so in its status. Either's speed changes at any time: saved for its next start, and
        // set at once on a running Simulator (specification 35, A2.4).
        let simulated = facts.owner == Owner::Simulator
            || status.is_some_and(|status| status.simulation_enabled);
        return simulated.then(|| {
            let scale = status.and_then(|status| status.simulation_time_scale);
            SpeedRow {
                text: status
                    .zip(scale)
                    .map(|(status, scale)| texts::speed(&status.simulation_speed_text, scale)),
                scale,
                reason: None,
            }
        });
    }
    if absent || phase == Phase::NotConnected {
        return Some(SpeedRow::blocked(texts::SPEED_CONNECT_FIRST));
    }
    match phase {
        Phase::NoProgram => return Some(SpeedRow::blocked(texts::SPEED_DOWNLOAD_FIRST)),
        Phase::Stopped => return Some(SpeedRow::blocked(texts::SPEED_START_FIRST)),
        _ => {}
    }
    let Some(status) = status else {
        return Some(SpeedRow::blocked(texts::SPEED_UNAVAILABLE));
    };
    // A real clock, or real I/O under a simulated one, runs at 1× only.
    if !status.simulation_enabled || status.simulated == Some(false) {
        return Some(SpeedRow {
            text: Some(texts::speed("", 1)),
            scale: Some(1),
            reason: Some(texts::SPEED_REAL_TIME_ONLY.to_owned()),
        });
    }
    let (Some(scale), Some(true)) = (status.simulation_time_scale, status.simulated) else {
        return Some(SpeedRow::blocked(texts::SPEED_UNAVAILABLE));
    };
    let reason = match phase {
        Phase::Running => role_reason(status, scale),
        Phase::Paused | Phase::Held => Some(texts::PAUSED.to_owned()),
        Phase::Faulted => Some(texts::FAULTED.to_owned()),
        _ => Some(texts::SPEED_NOT_RUNNING.to_owned()),
    };
    Some(SpeedRow {
        text: Some(texts::speed(&status.simulation_speed_text, scale)),
        scale: Some(scale),
        reason,
    })
}

/// Why the connection's role may not set the speed, `None` when it may.
fn role_reason(status: &RuntimeStatus, scale: u32) -> Option<String> {
    let request = speed_request(scale);
    let required = required_role_for_control_request(request.kind, request.params.as_ref());
    match status.role {
        None => Some(texts::NO_ROLE.to_owned()),
        Some(role) if !role.allows(required) => Some(texts::speed_role_needed(required.as_str())),
        Some(_) => None,
    }
}

#[cfg(test)]
#[path = "speed_tests.rs"]
mod tests;
