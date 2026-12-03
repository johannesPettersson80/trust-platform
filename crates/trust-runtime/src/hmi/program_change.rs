//! A new program checked against the bindings of the HMI that the runtime serves (specification
//! 39, §16.4 item 6). Every way to install a program asks the same question before it writes
//! anything: which bindings of the active bundle would the new program break? A deployment through
//! the web server asks [`broken_bindings`] directly; an installation through the control protocol
//! (`program.install`, specification 34 §11.2) asks through [`ProgramChangeCheck`], which the web
//! server fills when it starts to serve the HMI. A runtime whose web server is off serves no HMI,
//! so its check finds nothing to break.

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

/// The bindings of the active bundle in `store` that `program` breaks, checked with the write
/// rules of `access` and the remote values of `remote`, as a deployment checks a bundle (§16.2).
/// An empty store, which holds no bundle, has none.
pub fn broken_bindings(
    store: &BundleStore,
    access: &HmiAccessConfig,
    remote: &BTreeMap<String, Json>,
    program: &dyn CheckedProgram,
) -> Vec<BundleProblem> {
    let active = store.read(HmiBundle::read).unwrap_or_default();
    if active.files.is_empty() {
        return Vec::new();
    }
    check_bundle_with_remote(
        &active,
        Catalogue::shipped(),
        program,
        &access.write,
        remote,
    )
}

type Check = dyn Fn(&dyn CheckedProgram) -> Vec<BundleProblem> + Send + Sync;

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
    /// The bindings of the served HMI that `program` breaks; none while no HMI is served.
    ///
    /// # Errors
    ///
    /// `the HMI binding check is unavailable` when the check cannot be read.
    pub fn broken(&self, program: &dyn CheckedProgram) -> Result<Vec<BundleProblem>, String> {
        let check = self
            .check
            .lock()
            .map_err(|_| String::from("the HMI binding check is unavailable"))?
            .clone();
        Ok(check.map(|check| check(program)).unwrap_or_default())
    }
}

/// Has the HMI that the web server serves from `store`, with the write rules of `access`, checked
/// by every installation of a program into the runtime of `exchange` (§16.4 item 6). The remote
/// values are read when a program is checked, as the web server's own deployment reads them.
pub fn serve(exchange: &Arc<HmiExchange>, store: Arc<BundleStore>, access: Arc<HmiAccessConfig>) {
    // The check lives in the exchange, so it holds the exchange weakly.
    let weak = Arc::downgrade(exchange);
    let check: Arc<Check> = Arc::new(move |program| {
        let remote = weak
            .upgrade()
            .map(|exchange| exchange.remote_values.catalogue())
            .unwrap_or_default();
        broken_bindings(&store, &access, &remote, program)
    });
    if let Ok(mut slot) = exchange.program_change.check.lock() {
        *slot = Some(check);
    }
}
