//! Program changes and the HMI (specification 39, §16.3, §16.4 item 6). Before a program
//! deployment through the runtime writes anything, the active bundle's bindings are checked
//! against the new program: the image the deployment brings, read by its symbol and type tables as
//! the running program is (§16.2 item 2). The bindings it breaks, those the current program takes
//! and the new one does not, refuse the deployment, unless it carries an updated bundle that
//! passes against the new program, or accepts them; then they show as "not in running program". A
//! deployment without an image installs no program, so only an updated bundle it carries is
//! checked, against the current program. The current program is the one the HMI's checks read:
//! the running program, and while the resource is Stopped the installed one (§16.2 item 2).

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::program::read;

use super::deploy::DeployRequest;
use crate::control::hmi_ports::CheckedImage;
use crate::hmi::access::config::HmiAccessConfig;
use crate::hmi::binding_checks::{CheckedProgram, RunningProgram};
use crate::hmi::bundle::checks::{check_bundle_with_remote, BundleProblem};
use crate::hmi::bundle::store::BundleStore;
use crate::hmi::bundle::HmiBundle;
use crate::hmi::catalogue::Catalogue;
use crate::hmi::program_change::broken_bindings;

/// What the check decided.
pub(super) enum ProgramCheck {
    /// Deploy the program, and the updated bundle if one came. `broken` names the bindings
    /// that stay broken because the deployment accepted them.
    Proceed {
        hmi: Option<HmiBundle>,
        broken: Vec<Value>,
    },
    /// The image that the deployment brings cannot be read, so nothing of it can be checked:
    /// nothing changes; answer with this status and body before any other check.
    Unreadable { status: u16, body: Value },
    /// The HMI refuses the deployment, for the bindings it breaks or an updated bundle that does not
    /// fit: nothing changes; answer with this status and body once every other check of the
    /// deployment has passed (§16.4 item 6).
    Refuse { status: u16, body: Value },
}

/// The check of a program deployment against the active bundle and `hmi`, the updated bundle that
/// it brings, as read from it; `current` is the image of the program that the HMI's checks read
/// now ([`crate::control::hmi_ports::checked_image`]), `None` while the runtime holds none.
pub(super) fn check_program_change(
    request: &DeployRequest,
    hmi: Option<HmiBundle>,
    current: &Result<Option<CheckedImage>, String>,
    store: &BundleStore,
    access: &HmiAccessConfig,
    remote: &std::collections::BTreeMap<String, Value>,
) -> ProgramCheck {
    let Some(encoded) = request.program_tpi_b64.as_deref() else {
        // No program is installed: the bindings of the active bundle stay as they are.
        let Some(updated) = hmi else {
            return ProgramCheck::Proceed {
                hmi: None,
                broken: Vec::new(),
            };
        };
        let current = match current {
            Ok(Some(current)) => current,
            Ok(None) => {
                return refuse(
                    503,
                    json!({ "ok": false, "error": "the running program cannot be read" }),
                )
            }
            Err(error) => return refuse(503, json!({ "ok": false, "error": error })),
        };
        return match current.program() {
            Ok(program) => check_updated(updated, &program, current.name(), access, remote),
            Err(error) => refuse(503, json!({ "ok": false, "error": error })),
        };
    };
    let bytes = match STANDARD.decode(encoded.trim()) {
        Ok(bytes) => bytes,
        Err(error) => return unreadable(&error),
    };
    let program = match Image::parse(&bytes) {
        Ok(image) => RunningProgram::new(image),
        Err(error) => {
            // A program of another release holds sections that this runtime does not know: its
            // header, which comes first (specification 44 §10.2), says to rebuild the project.
            let device = crate::native::runtime_device().ok().flatten();
            return match device.and_then(|device| read(&bytes, &device).err()) {
                Some(refusal) => unreadable(&refusal),
                None => unreadable(&error),
            };
        }
    };
    if let Some(updated) = hmi {
        return check_updated(updated, &program, "the new program", access, remote);
    }
    let compared = match current {
        Ok(current) => current
            .as_ref()
            .map(CheckedImage::program)
            .transpose()
            .and_then(|current| {
                broken_bindings(
                    store,
                    access,
                    remote,
                    &program,
                    current
                        .as_ref()
                        .map(|current| current as &dyn CheckedProgram),
                )
            }),
        Err(error) => Err(error.clone()),
    };
    let broken = match compared {
        Ok(broken) => broken,
        Err(error) => {
            return refuse(
                500,
                json!({ "ok": false, "error": format!("the HMI binding check could not run: {error}") }),
            )
        }
    };
    if broken.is_empty() {
        return ProgramCheck::Proceed {
            hmi: None,
            broken: Vec::new(),
        };
    }
    if request.accept_broken_bindings == Some(true) {
        return ProgramCheck::Proceed {
            hmi: None,
            broken: listed(&broken),
        };
    }
    refuse(
        409,
        json!({
            "ok": false,
            "error": "the program would break bindings of the active HMI; deploy it with an updated HMI bundle, or accept the broken bindings",
            "broken": listed(&broken),
        }),
    )
}

/// The updated bundle a deployment carries, checked against `program`, the program that runs
/// after the deployment, which `which` names in a refusal.
fn check_updated(
    updated: HmiBundle,
    program: &dyn CheckedProgram,
    which: &str,
    access: &HmiAccessConfig,
    remote: &std::collections::BTreeMap<String, Value>,
) -> ProgramCheck {
    let problems = check_bundle_with_remote(
        &updated,
        Catalogue::shipped(),
        program,
        &access.write,
        remote,
    );
    if !problems.is_empty() {
        return refuse(
            422,
            json!({ "ok": false, "error": format!("the HMI bundle does not fit {which}"), "problems": listed(&problems) }),
        );
    }
    ProgramCheck::Proceed {
        hmi: Some(updated),
        broken: Vec::new(),
    }
}

/// The refusal of an image that cannot be read, of which nothing can be checked.
fn unreadable(error: &dyn std::fmt::Display) -> ProgramCheck {
    ProgramCheck::Unreadable {
        status: 422,
        body: json!({ "ok": false, "error": format!("the program image cannot be read: {error}") }),
    }
}

fn refuse(status: u16, body: Value) -> ProgramCheck {
    ProgramCheck::Refuse { status, body }
}

fn listed(problems: &[BundleProblem]) -> Vec<Value> {
    problems.iter().map(|problem| json!({ "file": problem.file, "line": problem.line, "message": problem.message })).collect()
}
