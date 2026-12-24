//! Download and Online Change from the controller bar (specification 25 §6.1; specification 34
//! §11.2 and §11.3). `controllerDeploy` checks the target as `controllerAct` does, builds the saved
//! project with the extension's `trust-runtime` for the platform that the target's `status`
//! reports, and reads the target again: only then does it install the build into the stopped
//! program, or change the running program to it between two cycles. Each request is sent once. A
//! Download brings the project's clients and allowed addresses along, and its message names the
//! devices that the runtime could not take.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trust_devices::controller::{download, refused};
use trust_devices::texts::controller as texts;
use trust_runtime::deployment::clients::{self, ProjectClients};
use trust_runtime::deployment::install;
use trust_runtime::deployment::refusal::Refusal;
use trust_runtime::native;
use trust_runtime_client::{ControlClient, ControlEndpoint, RELOAD_REPLY_WAIT};

use super::super::run_targets::{decode, non_blank};
use super::{enabled_control, observe, Target};
use crate::state::ServerState;

/// The wait for the connection to the target, and for each reply but the install's and the
/// change's.
const REPLY_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeployArgs {
    #[serde(flatten)]
    target: Target,
    #[serde(default)]
    control: String,
    #[serde(default)]
    expected: Value,
    #[serde(default)]
    confirmed: bool,
    /// The `trust-runtime` that builds the project: the extension's.
    #[serde(default)]
    runtime: Option<String>,
}

/// `controllerDeploy`: the Download or the Online Change that the user confirmed, built with the
/// extension's `trust-runtime`.
pub(in crate::handlers::commands) fn deploy(
    state: &ServerState,
    argument: Value,
) -> Result<Value, String> {
    let args: DeployArgs = decode(argument)?;
    let runtime = non_blank(args.runtime.as_deref()).ok_or(texts::NO_RUNTIME)?;
    transfer(state, &args, |folder, target, online| {
        build(Path::new(&runtime), folder, target, online)
    })
}

/// The Download or the Online Change of `args`, with the program that `build` makes from the saved
/// project in a folder for a target: the install container for a Download, the program image for
/// an Online Change.
fn transfer(
    state: &ServerState,
    args: &DeployArgs,
    build: impl FnOnce(&Path, native::Target, bool) -> Result<Vec<u8>, String>,
) -> Result<Value, String> {
    let _one = state.controller.command.try_lock().ok_or(texts::BUSY)?;
    let _sending = super::sending(state, &args.target)?;
    let observed = observe(state, &args.target)?;
    let control = enabled_control(&args.target, &observed, &args.control, &args.expected)?;
    // The Simulator's Online Change is the extension's update of the running simulation (§6.3).
    let online = match (control.id, &control.request) {
        ("download", Some(_)) => false,
        ("onlineChange", Some(_)) => true,
        _ => return Err(texts::OWN_COMMAND.to_owned()),
    };
    if control.confirm.is_some() && !args.confirmed {
        return Err(texts::CONFIRM_FIRST.to_owned());
    }
    let platform = observed
        .status
        .as_ref()
        .and_then(|status| non_blank(status["platform"].as_str()))
        .ok_or(texts::NO_PLATFORM)?;
    let target = native::target_of_platform(&platform)
        .and_then(native::target_named)
        .ok_or_else(|| texts::unknown_platform(&platform))?;
    let folder = non_blank(args.target.folder.as_deref()).ok_or(texts::NO_PROJECT)?;
    let program = build(Path::new(&folder), target, online)?;
    // A build takes its time: the program goes only to the target as the user confirmed it.
    if observe(state, &args.target)?.expected() != args.expected {
        return Err(texts::CHANGED.to_owned());
    }
    let super::Reach { endpoint, token } = super::reach(state, &args.target);
    let endpoint = endpoint.ok_or(texts::CHANGED)?;
    let failed = |error: String| texts::transfer_failed(control.label, &error);
    let project = Path::new(&folder);
    let name = args.target.name.trim();
    // A chip has none of the clients (specification 34 §11.2).
    let brought = if online || download::is_a_chip(&platform) {
        ProjectClients::default()
    } else {
        clients::of_project(project).map_err(|error| failed(error.to_string()))?
    };
    let mut client = connect(&endpoint, token.as_deref()).map_err(failed)?;
    let refused = |error| {
        let known = Refusal::of(&error).map(|refusal| refused::reason(name, project, &refusal));
        failed(known.unwrap_or_else(|| format!("{error:#}")))
    };
    if online {
        let kept = install::online_change(&mut client, &program, REPLY_WAIT, RELOAD_REPLY_WAIT)
            .map_err(refused)?;
        let message = match kept {
            install::ChangeKept::Installed { .. } => texts::CHANGED_ONLINE_INSTALLED.to_owned(),
            install::ChangeKept::NotInstalled(reason) => {
                texts::changed_online_not_installed(&reason)
            }
            install::ChangeKept::InMemory => texts::CHANGED_ONLINE.to_owned(),
        };
        return Ok(json!({ "ok": true, "message": message }));
    }
    let installed = install::program(
        &mut client,
        &program,
        &brought,
        false,
        REPLY_WAIT,
        install::INSTALL_REPLY_TIMEOUT,
    )
    .map_err(refused)?;
    verify_installed(&mut client, &installed)?;
    let answered = installed.clients.is_some();
    let left = download::left_behind(name, project, &endpoint, &platform, &brought, answered);
    let message = left.map_or_else(
        || texts::DOWNLOADED.to_owned(),
        |left| format!("{} {left}", texts::DOWNLOADED),
    );
    Ok(json!({ "ok": true, "message": message }))
}

/// Builds the saved project in `folder` for `target` with the `trust-runtime` at `runtime`, and
/// reads what the build reports that it wrote: the program image for an Online Change, the install
/// container for a Download. A failed build sends nothing, and no file of an earlier build is sent.
fn build(
    runtime: &Path,
    folder: &Path,
    target: native::Target,
    online: bool,
) -> Result<Vec<u8>, String> {
    let triple = native::triple(target);
    let output = Command::new(runtime)
        .arg("build")
        .arg("--project")
        .arg(folder)
        .args(["--target", triple, "--json"])
        .output()
        .map_err(|error| {
            texts::build_not_started(&runtime.display().to_string(), &error.to_string())
        })?;
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    if !output.status.success() || report["status"] != "ok" {
        return Err(build_failure(&report, &output.stderr));
    }
    built_file(&report, triple, online)
}

/// The bytes of the file that the build's `report` names for the transfer, when it reports the build for
/// `triple`: the program image for an Online Change, the install container for a Download. Another build can
/// replace the file as soon as ours releases the project's lock, so they must be the ones it reported.
fn built_file(report: &Value, triple: &str, online: bool) -> Result<Vec<u8>, String> {
    let (file, digest) = if online {
        ("image", "image_sha256")
    } else {
        ("install", "install_sha256")
    };
    let path = report[file]
        .as_str()
        .filter(|path| !path.is_empty() && report["target"] == triple)
        .ok_or(texts::BUILD_UNREPORTED)?;
    let expected = report[digest].as_str().ok_or(texts::BUILD_UNREPORTED)?;
    let bytes =
        std::fs::read(path).map_err(|error| texts::build_unreadable(path, &error.to_string()))?;
    if hex::encode(Sha256::digest(&bytes)) != expected {
        return Err(texts::BUILD_REPLACED.to_owned());
    }
    Ok(bytes)
}

/// Why the build failed: its first error with its place, else what it wrote to its error output.
fn build_failure(report: &Value, stderr: &[u8]) -> String {
    let error = report["issues"]
        .as_array()
        .and_then(|issues| issues.iter().find(|issue| issue["severity"] == "error"));
    if let Some(issue) = error {
        let message = issue["message"].as_str().unwrap_or_default();
        let place = match (issue["file"].as_str(), issue["line"].as_u64()) {
            (Some(file), Some(line)) => format!("{file}:{line}: "),
            (Some(file), None) => format!("{file}: "),
            _ => String::new(),
        };
        return texts::build_failed(&format!("{place}{message}"));
    }
    texts::build_failed(String::from_utf8_lossy(stderr).trim())
}

/// A connection to the target's control endpoint with its token.
fn connect(endpoint: &str, token: Option<&str>) -> Result<ControlClient, String> {
    let parsed = ControlEndpoint::parse(endpoint.trim())
        .ok_or_else(|| format!("invalid control endpoint '{endpoint}'"))?;
    let client =
        ControlClient::connect(&parsed, token, REPLY_WAIT).map_err(|error| error.to_string())?;
    client
        .set_timeout(REPLY_WAIT)
        .map_err(|error| error.to_string())?;
    Ok(client)
}

/// Reads `program.active` and `status` after a Download: the installed program must be the one
/// that the install's reply named, and the program must still be stopped.
fn verify_installed(
    client: &mut ControlClient,
    installed: &install::Installed,
) -> Result<(), String> {
    let active = client
        .request("program.active", None)
        .map_err(|error| texts::unverified(&error.to_string()))?;
    let active = &active["active"];
    if active["sequence"].as_u64() != Some(installed.sequence)
        || active["program_sha256"].as_str() != Some(installed.program_sha256.as_str())
    {
        return Err(texts::INSTALLED_ANOTHER.to_owned());
    }
    let status = client
        .request("status", None)
        .map_err(|error| texts::unverified(&error.to_string()))?;
    if status["state"] != "stopped" {
        return Err(texts::NOT_STOPPED_AFTER_DOWNLOAD.to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
