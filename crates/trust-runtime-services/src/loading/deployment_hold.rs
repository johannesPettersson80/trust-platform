//! The deployment hold (specification 34 §11.2, "The deployment hold"): one client at a time runs a
//! deployment's requests, its stop, its install and its start, on a runtime.
//!
//! A client takes the hold with `deployment.hold` and names it in the `hold` member of its
//! `program.install`, `firmware.install`, `restart`, `device.reset` and `bytecode.reload`, and of the
//! web interface's deployment and rollback. While the hold lasts, every other such request is refused with
//! `deployment_held` once its parameters are read, before the state of the resource is checked, so
//! that it takes and writes nothing; `shutdown` is never refused for a hold. An install, a
//! deployment or a rollback that names no hold while none is in force takes the hold for itself
//! until it has been answered ([`admit_change`]), so that no client is given the hold in the middle
//! of it. The hold ends at a start that names it, at `deployment.release`, [`LAPSE`] after the
//! runtime gave it or last received a request that named it, and with the runtime.
//!
//! The rule is this module. A platform keeps one [`DeploymentHold`] for the life of its runtime and
//! gives it, with a reading of a monotonic clock that a restart of the program does not set back,
//! through [`RecordsPort::with_deployment_hold`].

use alloc::string::{String, ToString};
use core::time::Duration;

use serde_json::{json, Value};
use trust_runtime_core::ports::{MonotonicInstant, TimeSpan};

use crate::ports::RecordsPort;
use crate::protocol::ControlResponse;
use crate::status::invalid_params;

/// Stable code of a request refused because another client holds the runtime's deployment hold.
pub const DEPLOYMENT_HELD: &str = "deployment_held";

/// The refusal text of a request refused because another client holds the deployment hold.
pub const HELD_MESSAGE: &str =
    "another client is deploying to this runtime: try again when its deployment has ended";

/// The refusal text of a `hold` member that is not a string.
pub const HOLD_NOT_TEXT: &str = "hold must be a string";

/// How long a hold lasts after the runtime gave it or last received a request that named it.
pub const LAPSE: TimeSpan = TimeSpan::new(Duration::from_secs(60));

/// The deployment hold of a runtime: the hold in force, if any, and how many holds it has given,
/// which numbers them from 1.
#[derive(Debug, Default)]
pub struct DeploymentHold {
    held: Option<Held>,
    given: u64,
}

/// The hold in force.
#[derive(Debug, Clone, Copy)]
struct Held {
    id: u64,
    lapses_at: MonotonicInstant,
}

/// How a request that installs, rolls back or starts stands with the hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// No hold is in force, so the request is answered as it was before holds existed.
    Free,
    /// The request names the hold in force, whose lapse its acceptance moved on.
    Holder,
}

/// Another client holds the runtime's deployment hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldByAnother;

impl DeploymentHold {
    /// Gives a hold at `now` when none is in force, and returns its id, which no hold given before
    /// had.
    ///
    /// # Errors
    ///
    /// [`HeldByAnother`] while a hold is in force; nothing changes.
    pub fn take(&mut self, now: MonotonicInstant) -> Result<String, HeldByAnother> {
        if self.in_force(now).is_some() {
            return Err(HeldByAnother);
        }
        self.given += 1;
        self.held = Some(Held {
            id: self.given,
            lapses_at: now.saturating_add(LAPSE),
        });
        Ok(self.given.to_string())
    }

    /// How a request whose `hold` member is `named` stands at `now`: [`Admission::Free`] while no
    /// hold is in force, and [`Admission::Holder`] when it names the hold in force, whose lapse then
    /// moves to [`LAPSE`] after `now`. A name of a hold that has ended is no name.
    ///
    /// # Errors
    ///
    /// [`HeldByAnother`] when a hold is in force and the request does not name it.
    pub fn admit(
        &mut self,
        named: Option<&str>,
        now: MonotonicInstant,
    ) -> Result<Admission, HeldByAnother> {
        let Some(held) = self.in_force(now) else {
            return Ok(Admission::Free);
        };
        if named != Some(held.id.to_string().as_str()) {
            return Err(HeldByAnother);
        }
        held.lapses_at = now.saturating_add(LAPSE);
        Ok(Admission::Holder)
    }

    /// Admits a request that installs or rolls back a program, as [`admit`](Self::admit) does, and
    /// when no hold is in force gives one to the request itself, so that no other client is given
    /// the hold while the request runs: the id of the hold the request took, `None` when it names
    /// the hold in force.
    ///
    /// # Errors
    ///
    /// [`HeldByAnother`] when a hold is in force and the request does not name it.
    pub fn admit_change(
        &mut self,
        named: Option<&str>,
        now: MonotonicInstant,
    ) -> Result<Option<String>, HeldByAnother> {
        match self.admit(named, now)? {
            Admission::Holder => Ok(None),
            Admission::Free => self.take(now).map(Some),
        }
    }

    /// Ends the hold `named` when it is the hold in force at `now`, and returns whether it was.
    pub fn end(&mut self, named: &str, now: MonotonicInstant) -> bool {
        let names_it = self
            .in_force(now)
            .is_some_and(|held| held.id.to_string() == named);
        if names_it {
            self.held = None;
        }
        names_it
    }

    /// The hold in force at `now`; a hold whose lapse has come is dropped.
    fn in_force(&mut self, now: MonotonicInstant) -> Option<&mut Held> {
        if self.held.is_some_and(|held| now >= held.lapses_at) {
            self.held = None;
        }
        self.held.as_mut()
    }
}

/// The refusal of a request that another client's hold does not admit.
#[must_use]
pub fn held_refusal(id: u64) -> ControlResponse {
    ControlResponse::error_with_code(id, HELD_MESSAGE.to_string(), DEPLOYMENT_HELD)
}

/// The `hold` member of the parameters `params`, `None` when they have none.
///
/// # Errors
///
/// `invalid params: hold must be a string` for a member that is not a string.
pub fn named_hold(id: u64, params: Option<&Value>) -> Result<Option<&str>, ControlResponse> {
    match params.and_then(|params| params.get("hold")) {
        None => Ok(None),
        Some(Value::String(named)) => Ok(Some(named.as_str())),
        Some(_) => Err(invalid_params(id, HOLD_NOT_TEXT)),
    }
}

/// How a request that installs, rolls back or starts and whose `hold` member is `named` stands with
/// the host's hold; a host that keeps none admits it as [`Admission::Free`].
///
/// # Errors
///
/// The `deployment_held` refusal when another client holds the runtime.
pub fn admit<H: RecordsPort>(
    id: u64,
    named: Option<&str>,
    host: &H,
) -> Result<Admission, ControlResponse> {
    match host.with_deployment_hold(|hold, now| hold.admit(named, now)) {
        None => Ok(Admission::Free),
        Some(Ok(admission)) => Ok(admission),
        Some(Err(HeldByAnother)) => Err(held_refusal(id)),
    }
}

/// The hold of a request that installs or rolls back a program while it runs ([`admit_change`]):
/// the hold the request names, or one it took for itself, which ends when this is dropped, once the
/// request has been answered.
#[must_use = "the hold that the request took for itself ends when this is dropped"]
pub struct ChangeHold<'h, H: RecordsPort> {
    host: &'h H,
    taken: Option<String>,
}

impl<H: RecordsPort> ChangeHold<'_, H> {
    /// The hold that the request took for itself, which its start names; `None` when the request
    /// names the hold in force, or the host keeps none.
    #[must_use]
    pub fn taken(&self) -> Option<&str> {
        self.taken.as_deref()
    }
}

impl<H: RecordsPort> Drop for ChangeHold<'_, H> {
    fn drop(&mut self) {
        if let Some(taken) = self.taken.take() {
            self.host
                .with_deployment_hold(|hold, now| hold.end(&taken, now));
        }
    }
}

/// Admits a request that installs or rolls back a program and whose `hold` member is `named`, as
/// [`admit`] does, and while no hold is in force gives the request a hold of its own, which the
/// request keeps until it has been answered, so that no other client is given the hold in the
/// middle of it (specification 34 §11.2, "The deployment hold").
///
/// # Errors
///
/// The `deployment_held` refusal when another client holds the runtime.
pub fn admit_change<'h, H: RecordsPort>(
    id: u64,
    named: Option<&str>,
    host: &'h H,
) -> Result<ChangeHold<'h, H>, ControlResponse> {
    match host.with_deployment_hold(|hold, now| hold.admit_change(named, now)) {
        None => Ok(ChangeHold { host, taken: None }),
        Some(Ok(taken)) => Ok(ChangeHold { host, taken }),
        Some(Err(HeldByAnother)) => Err(held_refusal(id)),
    }
}

/// Ends the hold `named` at a start that was accepted, when it is the hold in force.
pub fn end_at_start<H: RecordsPort>(named: Option<&str>, host: &H) {
    if let Some(named) = named {
        host.with_deployment_hold(|hold, now| hold.end(named, now));
    }
}

/// Answers `deployment.hold`, whose parameters are ignored: `{"hold": "<id>"}`, or the
/// `deployment_held` refusal while another client holds the runtime. A host that keeps no hold
/// answers `unsupported request`.
#[must_use]
pub fn hold<H: RecordsPort>(id: u64, host: &H) -> ControlResponse {
    match host.with_deployment_hold(DeploymentHold::take) {
        None => ControlResponse::error(id, "unsupported request".into()),
        Some(Ok(given)) => ControlResponse::ok(id, json!({ "hold": given })),
        Some(Err(HeldByAnother)) => held_refusal(id),
    }
}

/// Answers `deployment.release {hold}`: `{"released": true}` when it ended the hold in force, and
/// `{"released": false}` for a hold that had already ended. Absent parameters are refused with
/// `missing params`, and a `hold` that is absent or not a string with `invalid params: hold must be
/// a string`. A host that keeps no hold answers `unsupported request`.
#[must_use]
pub fn release<H: RecordsPort>(id: u64, params: Option<&Value>, host: &H) -> ControlResponse {
    if params.is_none() {
        return ControlResponse::error(id, "missing params".into());
    }
    let named = match named_hold(id, params) {
        Ok(Some(named)) => named,
        Ok(None) => return invalid_params(id, HOLD_NOT_TEXT),
        Err(refusal) => return refusal,
    };
    match host.with_deployment_hold(|hold, now| hold.end(named, now)) {
        None => ControlResponse::error(id, "unsupported request".into()),
        Some(released) => ControlResponse::ok(id, json!({ "released": released })),
    }
}

#[cfg(test)]
mod contract_tests;
