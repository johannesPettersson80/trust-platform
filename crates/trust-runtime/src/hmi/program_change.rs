//! A new program checked against the bindings of the HMI that the runtime serves (specification
//! 39, §16.4 item 6). Every way to install a program asks the same question before it writes
//! anything: which bindings of the active bundle would the new program break, those that the
//! running program takes and the new one does not? A deployment through
//! the web server asks [`broken_bindings`] directly; an installation through the control protocol
//! (`program.install`, specification 34 §11.2) and an online change (`bytecode.reload`, §11.3) ask
//! through [`ProgramChangeCheck`], which the web server fills when it starts to serve the HMI. A
//! runtime whose web server is off serves no HMI, so its check finds nothing to break.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::Value as Json;

use super::access::config::HmiAccessConfig;
use super::binding_checks::CheckedProgram;
use super::bundle::checks::{check_bundle_with_remote, BundleProblem};
use super::bundle::store::BundleStore;
use super::bundle::HmiBundle;
use super::catalogue::Catalogue;
use super::exchange::HmiExchange;

/// The bindings of the active bundle in `store` that `program` breaks: the problems the bundle has
/// against `program` and not against `current`, the program that the HMI's checks read now (the
/// running program, and while the resource is Stopped the installed one, §16.2 item 2), checked
/// with the write rules of `access` and the remote values of `remote`, as a deployment checks a
/// bundle (§16.2). A problem the bundle has already, such as a binding of a variable the current
/// program lacks or a remote value whose owner has not declared it lately, is not the new
/// program's and is not listed. While the runtime holds no program no binding works, so `program`
/// breaks none. An empty store holds no bundle.
///
/// # Errors
///
/// When the active bundle cannot be read, so its bindings cannot be checked.
pub fn broken_bindings(
    store: &BundleStore,
    access: &HmiAccessConfig,
    remote: &BTreeMap<String, Json>,
    program: &dyn CheckedProgram,
    current: Option<&dyn CheckedProgram>,
) -> Result<Vec<BundleProblem>, String> {
    let Some(current) = current else {
        return Ok(Vec::new());
    };
    let active = store
        .read(HmiBundle::read)
        .map_err(|error| format!("the active HMI bundle cannot be read: {error}"))?;
    if active.files.is_empty() {
        return Ok(Vec::new());
    }
    let problems = |program: &dyn CheckedProgram| {
        check_bundle_with_remote(
            &active,
            Catalogue::shipped(),
            program,
            &access.write,
            remote,
        )
    };
    let before = problems(current);
    Ok(problems(program)
        .into_iter()
        .filter(|problem| !before.contains(problem))
        .collect())
}

type Check = dyn Fn(&dyn CheckedProgram, Option<&dyn CheckedProgram>) -> Result<Vec<BundleProblem>, String>
    + Send
    + Sync;

/// The check of a new program against the HMI that the runtime serves, for the installations that
/// do not go through the web server. Empty until the web server serves the HMI.
#[derive(Default)]
pub struct ProgramChangeCheck {
    check: Mutex<Option<Arc<Check>>>,
}

impl std::fmt::Debug for ProgramChangeCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgramChangeCheck").finish_non_exhaustive()
    }
}

impl ProgramChangeCheck {
    /// The bindings of the served HMI that `program` breaks, against the program that the HMI's
    /// checks read now, `current` (see [`broken_bindings`]); none while no HMI is served.
    ///
    /// # Errors
    ///
    /// `the HMI binding check is unavailable` when the check cannot be read, and why the active
    /// bundle cannot be read when it cannot.
    pub fn broken(
        &self,
        program: &dyn CheckedProgram,
        current: Option<&dyn CheckedProgram>,
    ) -> Result<Vec<BundleProblem>, String> {
        let check = self
            .check
            .lock()
            .map_err(|_| String::from("the HMI binding check is unavailable"))?
            .clone();
        check.map_or_else(|| Ok(Vec::new()), |check| check(program, current))
    }
}

/// Has the HMI that the web server serves from `store`, with the write rules of `access`, checked
/// by every installation of a program and every online change in the runtime of `exchange`
/// (§16.4 item 6). The remote
/// values are read when a program is checked, as the web server's own deployment reads them.
pub fn serve(exchange: &Arc<HmiExchange>, store: Arc<BundleStore>, access: Arc<HmiAccessConfig>) {
    // The check lives in the exchange, so it holds the exchange weakly.
    let weak = Arc::downgrade(exchange);
    let check: Arc<Check> = Arc::new(move |program, current| {
        let remote = weak
            .upgrade()
            .map(|exchange| exchange.remote_values.catalogue())
            .unwrap_or_default();
        broken_bindings(&store, &access, &remote, program, current)
    });
    if let Ok(mut slot) = exchange.program_change.check.lock() {
        *slot = Some(check);
    }
}

#[cfg(test)]
mod tests;
