//! `program.install {transfer, accept_broken_bindings, clients, sockets}`: the request rule of an
//! install on every runtime (specification 34 §11.2; decisions Q11 and G13; specification 39 §16.4 item 6).
//!
//! [`request`] refuses what the resource state or the platform does not allow, and takes the
//! complete transfer only after those checks pass. It then runs the shared checks of
//! [`super::install::check`], whose retained-value check the platform supplies, then the check of
//! the bindings of the HMI that the platform serves, and commits the container through the
//! platform's program store. An upload that a chip wrote into its store as it
//! arrived is checked where it lies in its slot, with the header the session kept, and its commit
//! programs only the header and the magic (specification 34 §5.1). The reply is the identity the
//! store gives the program. Nothing here holds a flash, a file or a clock.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde_json::{json, Value};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::retain::checkpoint::FlashError;
use trust_runtime_core::scheduler::ResourceState;

use super::deployment_hold::{self, named_hold};
use super::hmi_bindings::{self, Change};
use super::install::{self, InstallError};
use crate::dispatch::transfers::{take_upload, transfer_member};
use crate::installation::{Admitted, ContainerBytes};
use crate::ports::{BrokenBinding, ControlHost, ProgramIdentity};
use crate::project_clients::{ProjectClient, ProjectClients};
use crate::protocol::refused::Refused;
use crate::protocol::ControlResponse;
use crate::resource::replies::{hung_refusal, resource_not_running};
use crate::transfer::{wire, Complete};

/// The refusal of `program.install` for an upload written into the firmware slots.
pub const FIRMWARE_UPLOAD: &str =
    "the transfer is a firmware upload, which firmware.install installs";

/// Answers `program.install {transfer, accept_broken_bindings}`. The request pipeline refuses every
/// role below Admin before this runs.
///
/// The first failing check is the reply, in this order: the params (`missing params`, the
/// `transfer` member's refusal, an `accept_broken_bindings` that is not true or false, a `hold`
/// that is not a string, then `clients` or `sockets` that are not as specification 34 §11.2 writes
/// them); another client's deployment hold (`deployment_held`), an install
/// that names no hold then holding the runtime itself until it has been answered; a hung
/// resource; a resource that is not Stopped, refused as `resource_not_running` with its state;
/// a platform without a program store, which answers `unsupported request`; the complete transfer;
/// the checks of [`install::check`]; the HMI's bindings, which the new program must not break
/// unless the request accepts it (`hmi_bindings_broken`); and the commit.
/// The transfer is taken only once the state and store checks have passed, so those refusals leave
/// it open. A refusal after it uses the transfer up, as `bytecode.reload {transfer}` does.
#[must_use]
pub fn request<H: ControlHost>(id: u64, params: Option<&Value>, host: &H) -> ControlResponse {
    let Some(params) = params else {
        return ControlResponse::error(id, "missing params".to_string());
    };
    let transfer = match transfer_member(id, params) {
        Ok(transfer) => transfer,
        Err(refusal) => return refusal,
    };
    let accept_broken_bindings =
        match hmi_bindings::accepted(id, params.get("accept_broken_bindings")) {
            Ok(accept) => accept,
            Err(refusal) => return refusal,
        };
    let named = match named_hold(id, Some(params)) {
        Ok(named) => named,
        Err(refusal) => return refusal,
    };
    let project = match ProjectClients::of_request(id, params) {
        Ok(project) => project,
        Err(refusal) => return refusal,
    };
    // Another client's deployment hold refuses the install before anything is checked or taken,
    // and an install that names no hold holds the runtime itself until it has been answered
    // (specification 34 §11.2, "The deployment hold").
    let _held = match deployment_hold::admit_change(id, named, host) {
        Ok(held) => held,
        Err(refusal) => return refusal,
    };
    if host.is_hung() {
        return hung_refusal(id, host);
    }
    let resource = host.resource_state();
    if !matches!(resource, ResourceState::Stopped) {
        return resource_not_running(id, resource);
    }
    if !host.has_program_store() {
        return ControlResponse::error(id, "unsupported request".to_string());
    }
    // A firmware upload is installed by `firmware.install` and stays open (specification 34
    // TARGET-04).
    if host.is_firmware_upload(transfer) {
        return ControlResponse::error(id, FIRMWARE_UPLOAD.to_string());
    }
    let upload = match take_upload(id, transfer, host) {
        Ok(upload) => upload,
        Err(refusal) => return refusal,
    };
    let device = host.device_descriptor();
    let mut bindings = Ok(Vec::new());
    let committed = match upload {
        Complete::Memory(container, _) => {
            let checked = install::check(&container, &device, |admitted| {
                host_checks(host, admitted, &mut bindings)
            });
            let broken = match passed(id, checked, bindings, accept_broken_bindings) {
                Ok((_, broken)) => broken,
                Err(refusal) => return refusal,
            };
            host.commit_program(container, &project)
                .map(|(identity, taken)| (identity, broken, taken))
        }
        Complete::Store(stored) => {
            let Some(region) = host.stored_upload(&stored) else {
                return ControlResponse::error(
                    id,
                    InstallError::Flash(FlashError::Read).to_string(),
                );
            };
            let container = ContainerBytes {
                header: &stored.header,
                region,
            };
            let checked = install::check_bytes(container, &device, |admitted| {
                host_checks(host, admitted, &mut bindings)
            });
            let (checked, broken) = match passed(id, checked, bindings, accept_broken_bindings) {
                Ok(passed) => passed,
                Err(refusal) => return refusal,
            };
            // Only a chip writes an upload into its store, and a chip has none of these clients.
            host.commit_stored(stored, checked)
                .map(|identity| (identity, broken, Vec::new()))
        }
    };
    match committed {
        Ok((identity, broken, taken)) => {
            let mut result = installed_result(identity, &broken);
            if project.files.is_some() {
                let taken: Vec<&str> = taken.into_iter().map(ProjectClient::name).collect();
                result["clients"] = json!(taken);
            }
            ControlResponse::ok(id, result)
        }
        Err(error) => ControlResponse::error(id, error),
    }
}

/// The checks of the admitted program that the platform supplies: its retained values, then the
/// bindings of its HMI, which `bindings` keeps for [`passed`] to judge once every other check has
/// passed (specification 34 §11.2).
fn host_checks<H: ControlHost>(
    host: &H,
    admitted: &Admitted<'_>,
    bindings: &mut Result<Vec<BrokenBinding>, String>,
) -> Result<(), RuntimeError> {
    host.check_retained_values(admitted)?;
    *bindings = host.broken_hmi_bindings(admitted.program);
    Ok(())
}

/// What the install's checks decided: `checked` and the bindings the install accepts as broken, or
/// the reply that refuses it. The bindings are judged last, so a program refused for another
/// reason is refused for that reason (specification 39 §16.4 item 6).
fn passed<T>(
    id: u64,
    checked: Result<T, InstallError>,
    bindings: Result<Vec<BrokenBinding>, String>,
    accept_broken_bindings: bool,
) -> Result<(T, Vec<BrokenBinding>), ControlResponse> {
    let checked = checked.map_err(|error| Refused::from(&error).reply(id))?;
    let broken = hmi_bindings::judged(id, Change::Install, bindings, accept_broken_bindings)?;
    Ok((checked, broken))
}

/// The result of an install that committed: `status` and the identity of the program, as
/// `program.active` reports it, and the bindings it accepted as broken, when there are any
/// (specification 34 §11.2).
fn installed_result(identity: ProgramIdentity, broken: &[BrokenBinding]) -> Value {
    let mut result = json!({
        "status": "installed",
        "sequence": identity.sequence,
        "program_sha256": wire::hex_text(&identity.program_sha256),
        "bytes": identity.bytes,
    });
    if !broken.is_empty() {
        result["broken"] = hmi_bindings::listed(broken);
    }
    result
}

#[cfg(test)]
pub(crate) mod contract_tests;
