//! Program changes and the HMI (specification 39, §16.3, §16.4 item 6). Before a program
//! deployment through the runtime writes anything, the active bundle's bindings are checked
//! against the new program: the image the deployment brings, read by its symbol and type tables as
//! the running program is (§16.2 item 2). The bindings it breaks, those the running program takes
//! and the new one does not, refuse the deployment, unless it carries an updated bundle that
//! passes against the new program, or accepts them; then they show as "not in running program". A
//! deployment without an image installs no program, so only an updated bundle it carries is
//! checked, against the running program.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::program::AdmittedImage;

use super::deploy::DeployRequest;
use crate::hmi::access::config::HmiAccessConfig;
use crate::hmi::binding_checks::{CheckedProgram, RunningProgram};
use crate::hmi::bundle::checks::{check_bundle_with_remote, BundleProblem};
use crate::hmi::bundle::store::BundleStore;
use crate::hmi::bundle::HmiBundle;
use crate::hmi::catalogue::Catalogue;

/// What the check decided.
pub(super) enum ProgramCheck {
    /// Deploy the program, and the updated bundle if one came. `broken` names the bindings
    /// that stay broken because the deployment accepted them.
    Proceed {
        hmi: Option<HmiBundle>,
        broken: Vec<Value>,
    },
    /// Nothing changes; answer with this status and body.
    Refuse { status: u16, body: Value },
}

/// The check of a program deployment against the active bundle and an updated one; `running` is
/// the image of the program the runtime runs, `None` while it holds none.
pub(super) fn check_program_change(
    request: &DeployRequest,
    running: Option<&AdmittedImage>,
    store: &BundleStore,
    access: &HmiAccessConfig,
    remote: &std::collections::BTreeMap<String, Value>,
) -> ProgramCheck {
    let hmi = match request.hmi.as_ref().map(HmiBundle::from_json).transpose() {
        Ok(hmi) => hmi,
        Err(error) => {
            return refuse(
                400,
                json!({ "ok": false, "error": format!("the HMI bundle: {error}") }),
            )
        }
    };
    let Some(encoded) = request.program_tpi_b64.as_deref() else {
        // No program is installed: the bindings of the active bundle stay as they are.
        let Some(updated) = hmi else {
            return ProgramCheck::Proceed {
                hmi: None,
                broken: Vec::new(),
            };
        };
        let Some(running) = running else {
            return refuse(
                503,
                json!({ "ok": false, "error": "the running program cannot be read" }),
            );
        };
        return check_updated(
            updated,
            &RunningProgram::new(running.image()),
            "the running program",
            access,
            remote,
        );
    };
    let bytes = match STANDARD.decode(encoded.trim()) {
        Ok(bytes) => bytes,
        Err(error) => return unreadable(&error),
    };
    let program = match Image::parse(&bytes) {
        Ok(image) => RunningProgram::new(image),
        Err(error) => return unreadable(&error),
    };
    if let Some(updated) = hmi {
        return check_updated(updated, &program, "the new program", access, remote);
    }
    let broken = match broken_bindings(store, access, remote, &program, running) {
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

/// The bindings of the active bundle in `store` that `program` breaks: the problems the bundle has
/// against `program` and not against the program that runs, `running`. A problem the bundle has
/// already, such as a binding of a variable the running program lacks or a remote value whose
/// owner has not declared it lately, is not the deployment's and refuses nothing. While the
/// runtime holds no program no binding works, so `program` breaks none. An empty store holds no
/// bundle.
///
/// # Errors
///
/// When the active bundle cannot be read, so its bindings cannot be checked.
fn broken_bindings(
    store: &BundleStore,
    access: &HmiAccessConfig,
    remote: &std::collections::BTreeMap<String, Value>,
    program: &dyn CheckedProgram,
    running: Option<&AdmittedImage>,
) -> Result<Vec<BundleProblem>, String> {
    let Some(running) = running else {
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
    let before = problems(&RunningProgram::new(running.image()));
    Ok(problems(program)
        .into_iter()
        .filter(|problem| !before.contains(problem))
        .collect())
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
    refuse(
        422,
        json!({ "ok": false, "error": format!("the program image cannot be read: {error}") }),
    )
}

fn refuse(status: u16, body: Value) -> ProgramCheck {
    ProgramCheck::Refuse { status, body }
}

fn listed(problems: &[BundleProblem]) -> Vec<Value> {
    problems.iter().map(|problem| json!({ "file": problem.file, "line": problem.line, "message": problem.message })).collect()
}
