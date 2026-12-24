use std::collections::VecDeque;
use std::fs;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use anyhow::Context;
use serde::Serialize;
use trust_runtime::config::fleet_manifest::{
    interrupted_stop_probe, lifecycle_paths, load_manifest, managed_status, port_clash,
    read_control_auth_token, request_control_with_params, runtime_project_path,
    FleetManifestRuntime, FleetRuntimeLifecycleResponse, FleetStartFailure, SourcePlace,
    FLEET_MANIFEST_FILE, FLEET_MANIFEST_SCHEMA_VERSION,
};

use crate::check::{compile_issues, CheckIssue};

#[derive(Debug, Serialize)]
pub(super) struct FleetRuntimeLogsResponse {
    pub(super) schema_version: u32,
    pub(super) name: String,
    pub(super) log_path: String,
    pub(super) lines: Vec<String>,
}

/// Starts the runtime `name` with the restart mode `mode`, `cold` or `warm` (specification 11
/// §6.8.3). A start that a port of another program, an error of the program or the runtime's own end
/// stopped is an answer with its `failure`.
pub(super) fn start_runtime(
    fleet_root: &Path,
    name: &str,
    mode: &str,
) -> anyhow::Result<FleetRuntimeLifecycleResponse> {
    let (runtime, project_path) = resolve_manifest_runtime(fleet_root, name)?;
    let paths = lifecycle_paths(fleet_root, runtime.name.as_str());
    let stopped = FleetRuntimeLifecycleResponse {
        schema_version: FLEET_MANIFEST_SCHEMA_VERSION,
        name: runtime.name.clone(),
        path: project_path.display().to_string(),
        control_endpoint: runtime.control_endpoint.clone(),
        status: "stopped".to_string(),
        pid: None,
        log_path: paths.log.display().to_string(),
        message: String::new(),
        control_status: None,
        failure: None,
    };
    // Without a PID file this runtime was not started here, so whatever gave no right answer at its
    // endpoint is another program: its port is in use.
    let (current, no_answer) = match managed_status(fleet_root, &runtime) {
        Err(error) if !paths.pid.exists() => (stopped.clone(), Some(error)),
        status => (status?, None),
    };
    if current.status == "running" {
        if program_state(&current) == Some("stopped") {
            return start_stopped_program(fleet_root, &runtime, &project_path, mode, current);
        }
        return Ok(FleetRuntimeLifecycleResponse {
            message: "Runtime is already running.".to_string(),
            ..current
        });
    }

    let not_started = |failure: FleetStartFailure| FleetRuntimeLifecycleResponse {
        message: failure.reason.clone(),
        failure: Some(failure),
        ..stopped
    };
    if let Some(ports) = port_clash(fleet_root, &runtime)? {
        return Ok(not_started(FleetStartFailure::ports(ports)));
    }
    if let Some(error) = no_answer {
        return Err(error);
    }
    // The runtime runs what `trust-runtime build` builds (specification 44 NX-15).
    if let Err(error) = crate::build::build_project_program(&project_path) {
        return Ok(not_started(build_failure(&error)));
    }

    fs::create_dir_all(&paths.dir)
        .with_context(|| format!("failed to create {}", paths.dir.display()))?;
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.log)
        .with_context(|| format!("failed to open {}", paths.log.display()))?;
    let logged = log.metadata().map_or(0, |log| log.len());
    let stdout = log
        .try_clone()
        .with_context(|| format!("failed to clone {}", paths.log.display()))?;
    #[cfg(windows)]
    keep_standard_handles_from_children();
    let mut child =
        Command::new(std::env::current_exe().context("failed to locate trust-runtime")?)
            .arg("run")
            .arg("--project")
            .arg(&project_path)
            .args(["--restart", mode])
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(log))
            .spawn()
            .with_context(|| format!("failed to start runtime '{}'", runtime.name))?;
    if let Err(error) = fs::write(&paths.pid, child.id().to_string()) {
        terminate_started_child(&mut child, &paths.pid);
        return Err(error).with_context(|| format!("failed to write {}", paths.pid.display()));
    }

    let mut last = current;
    for _ in 0..30 {
        let exit_status = match child.try_wait() {
            Ok(exit_status) => exit_status,
            Err(error) => {
                terminate_started_child(&mut child, &paths.pid);
                return Err(error)
                    .with_context(|| format!("failed to inspect runtime '{}'", runtime.name));
            }
        };
        if let Some(exit_status) = exit_status {
            remove_pid_file(fleet_root, runtime.name.as_str());
            let reason = last_error(&paths.log, logged).unwrap_or_else(|| {
                format!("Its process ended before it answered ({exit_status}).")
            });
            return Ok(not_started(FleetStartFailure::because(reason)));
        }
        last = match managed_status(fleet_root, &runtime) {
            Ok(status) => status,
            Err(error) => {
                terminate_started_child(&mut child, &paths.pid);
                return Err(error).with_context(|| {
                    format!("failed to verify runtime '{}' startup", runtime.name)
                });
            }
        };
        if last.status == "running" {
            return Ok(FleetRuntimeLifecycleResponse {
                message: "Runtime started.".to_string(),
                ..last
            });
        }
        thread::sleep(Duration::from_millis(200));
    }
    Ok(FleetRuntimeLifecycleResponse {
        status: "starting".to_string(),
        message: "Runtime process started, but the control endpoint is not reachable yet."
            .to_string(),
        ..last
    })
}

/// Why the project does not build: its first error with its place, and how many more there are.
fn build_failure(error: &anyhow::Error) -> FleetStartFailure {
    let issues: Vec<CheckIssue> = compile_issues(error)
        .into_iter()
        .flatten()
        .filter(CheckIssue::is_error)
        .collect();
    let Some(first) = issues.first() else {
        return FleetStartFailure::because(format!("{error:#}"));
    };
    let more = match issues.len() - 1 {
        0 => String::new(),
        1 => " (and 1 more error)".to_owned(),
        more => format!(" (and {more} more errors)"),
    };
    let place = first.place().map(|(file, line)| SourcePlace {
        file: file.to_owned(),
        line,
    });
    FleetStartFailure {
        place,
        ..FleetStartFailure::because(format!("{}{more}", first.message()))
    }
}

/// The error that ended the runtime, from what it logged after `start` bytes of its log.
fn last_error(log: &Path, start: u64) -> Option<String> {
    let mut file = fs::File::open(log).ok()?;
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut text = Vec::new();
    file.read_to_end(&mut text).ok()?;
    String::from_utf8_lossy(&text)
        .lines()
        .rev()
        .find_map(|line| line.trim().strip_prefix("Error: ").map(str::to_owned))
}

/// The state of the program that a managed runtime's `status` answer reports, when it reports one.
fn program_state(response: &FleetRuntimeLifecycleResponse) -> Option<&str> {
    response.control_status.as_ref()?.get("state")?.as_str()
}

/// Starts the program of a managed runtime whose process answers while its program is stopped
/// (specification 11 section 6.8.3; specification 34 STATE-08): `restart` with the mode that a new
/// process would have got, and then the wait for the state `running`. A program that faults on
/// its start is an error naming the fault.
fn start_stopped_program(
    fleet_root: &Path,
    runtime: &FleetManifestRuntime,
    project_path: &Path,
    mode: &str,
    current: FleetRuntimeLifecycleResponse,
) -> anyhow::Result<FleetRuntimeLifecycleResponse> {
    let auth = read_control_auth_token(project_path)?;
    request_control_with_params(
        runtime.control_endpoint.as_str(),
        auth.as_deref(),
        "restart",
        Some(serde_json::json!({ "mode": mode })),
    )
    .with_context(|| format!("failed to start the program of runtime '{}'", runtime.name))?;

    let mut last = current;
    for attempt in 0..=30 {
        last = managed_status(fleet_root, runtime)?;
        let state = program_state(&last).map(str::to_owned);
        match state.as_deref() {
            Some("running") => {
                return Ok(FleetRuntimeLifecycleResponse {
                    message: "Runtime program started.".to_string(),
                    ..last
                });
            }
            Some("faulted") => {
                let fault = last
                    .control_status
                    .as_ref()
                    .and_then(|status| status.get("fault"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("unknown fault");
                anyhow::bail!(
                    "runtime '{}' did not start its program: {fault}",
                    runtime.name
                );
            }
            _ => {}
        }
        if attempt < 30 {
            thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(FleetRuntimeLifecycleResponse {
        status: "starting".to_string(),
        message: "Restart was accepted, but the program is not running yet.".to_string(),
        ..last
    })
}

/// Keeps this process's standard handles out of the processes it starts, on Windows, which hands a
/// started process every handle that may be inherited, not only the ones named for it: the runtime
/// started in the background would hold the pipes of the caller that reads this command's answer,
/// and the caller would wait for them to close for as long as the runtime runs.
#[cfg(windows)]
fn keep_standard_handles_from_children() {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};

    for handle in [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        // SAFETY: the process's own standard handles, open while it runs; the call only clears
        // their inherit flag, and Windows refuses a null or closed handle without effect.
        let _ = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

fn terminate_started_child(child: &mut Child, pid_path: &Path) {
    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_file(pid_path);
}

pub(super) fn stop_runtime(
    fleet_root: &Path,
    name: &str,
) -> anyhow::Result<FleetRuntimeLifecycleResponse> {
    let (runtime, project_path) = resolve_manifest_runtime(fleet_root, name)?;
    let current = managed_status(fleet_root, &runtime)?;
    if current.status != "running" {
        remove_pid_file(fleet_root, runtime.name.as_str());
        return Ok(FleetRuntimeLifecycleResponse {
            status: "stopped".to_string(),
            message: "Runtime was not running.".to_string(),
            ..current
        });
    }

    let auth = read_control_auth_token(&project_path)?;
    // This command ends the managed process, so it sends the explicit exit. A plain `shutdown`
    // would leave the process running with its program stopped (specification 34 STATE-08).
    request_control_with_params(
        runtime.control_endpoint.as_str(),
        auth.as_deref(),
        "shutdown",
        Some(serde_json::json!({ "exit": true })),
    )
    .with_context(|| format!("failed to stop runtime '{}'", runtime.name))?;

    let mut last = current;
    for attempt in 0..=30 {
        match managed_status(fleet_root, &runtime) {
            Ok(status) => last = status,
            Err(error) if interrupted_stop_probe(&error) => {}
            Err(error) => return Err(error),
        }
        if last.status != "running" {
            remove_pid_file(fleet_root, runtime.name.as_str());
            return Ok(FleetRuntimeLifecycleResponse {
                status: "stopped".to_string(),
                message: "Runtime stopped.".to_string(),
                ..last
            });
        }
        if attempt < 30 {
            thread::sleep(Duration::from_millis(200));
        }
    }

    Ok(FleetRuntimeLifecycleResponse {
        status: "stopping".to_string(),
        message: "Stop was acknowledged, but endpoint shutdown is not confirmed.".to_string(),
        ..last
    })
}

pub(super) fn status_runtime(
    fleet_root: &Path,
    name: &str,
) -> anyhow::Result<FleetRuntimeLifecycleResponse> {
    let (runtime, _project_path) = resolve_manifest_runtime(fleet_root, name)?;
    managed_status(fleet_root, &runtime)
}

pub(super) fn runtime_logs(
    fleet_root: &Path,
    name: &str,
    lines: usize,
) -> anyhow::Result<FleetRuntimeLogsResponse> {
    let (runtime, _project_path) = resolve_manifest_runtime(fleet_root, name)?;
    let paths = lifecycle_paths(fleet_root, runtime.name.as_str());
    if lines == 0 {
        return Ok(FleetRuntimeLogsResponse {
            schema_version: FLEET_MANIFEST_SCHEMA_VERSION,
            name: runtime.name,
            log_path: paths.log.display().to_string(),
            lines: Vec::new(),
        });
    }
    let file = match fs::File::open(&paths.log) {
        Ok(file) => Some(file),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(error).with_context(|| format!("failed to read {}", paths.log.display()))
        }
    };
    let mut tail = VecDeque::new();
    if let Some(file) = file {
        for line in BufReader::new(file).lines() {
            let line = line.with_context(|| format!("failed to read {}", paths.log.display()))?;
            if tail.len() == lines {
                tail.pop_front();
            }
            tail.push_back(line);
        }
    }
    Ok(FleetRuntimeLogsResponse {
        schema_version: FLEET_MANIFEST_SCHEMA_VERSION,
        name: runtime.name,
        log_path: paths.log.display().to_string(),
        lines: tail.into_iter().collect(),
    })
}

fn resolve_manifest_runtime(
    fleet_root: &Path,
    name: &str,
) -> anyhow::Result<(FleetManifestRuntime, PathBuf)> {
    let manifest = load_manifest(&fleet_root.join(FLEET_MANIFEST_FILE))?;
    let runtime = manifest
        .runtime
        .into_iter()
        .find(|runtime| runtime.name == name)
        .with_context(|| format!("fleet runtime '{name}' is not registered"))?;
    let path = runtime_project_path(fleet_root, runtime.path.as_str());
    Ok((runtime, path))
}

fn remove_pid_file(fleet_root: &Path, name: &str) {
    let paths = lifecycle_paths(fleet_root, name);
    let _ = fs::remove_file(paths.pid);
}

#[cfg(test)]
#[path = "lifecycle/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "lifecycle/stop_confirmation_tests.rs"]
mod stop_confirmation_tests;
