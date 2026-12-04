//! The web IDE's deploy task (specification 11, "Unified Web IDE deploy contract"): the IDE server
//! builds the active project for the connected runtime's CPU, has the runtime check the deployment,
//! stops the runtime's program, deploys the new one through the runtime's web deployment and starts
//! it cold. The browser only confirms, starts the task and shows its output.

use std::process::Command;
use std::time::Instant;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::Deserialize;

use super::*;

mod targets;

pub(super) use targets::{RemoteRuntime, ThisRuntimeTarget};

/// How long the task waits for the program to stop or to run, from its first question for the
/// runtime's state however long each answer takes, and the pause after each answer that is not the
/// state it waits for (specification 11, "Unified Web IDE deploy contract").
const STATE_WAIT: Duration = Duration::from_secs(10);
const STATE_POLL: Duration = Duration::from_millis(100);

/// The body of `POST /api/ide/deploy`. It has no `Debug`, which would print the password.
#[derive(Deserialize)]
pub(super) struct IdeDeployRequest {
    /// The other runtime's web address, `None` for the runtime that serves the IDE.
    pub target: Option<String>,
    /// The user name and password that the Online panel connected with.
    #[serde(default)]
    pub auth_basic: Option<ProxyBasicAuth>,
}

/// The runtime that a deployment goes to, as the task reaches it.
pub(super) trait DeployTarget {
    /// The result of the control request `request_type`, with `params` when it has any, or the
    /// runtime's error.
    fn control(&self, request_type: &str, params: Option<Value>) -> Result<Value, String>;

    /// The answer of the runtime's check of the deployment `request` (specification 11, `POST
    /// /api/deploy/check`), `None` for a runtime without the check, or why the runtime could not be
    /// asked.
    fn check(&self, request: Value) -> Result<Option<Value>, String>;

    /// The answer of the runtime's web deployment to `request` (specification 11, "A deployment
    /// through the web interface"), or why the runtime could not be asked.
    fn deploy(&self, request: Value) -> Result<Value, String>;
}

/// The time that the task's waits measure, and their pauses.
pub(super) trait Clock {
    /// The time since an instant that stays the same while the task runs.
    fn now(&self) -> Duration;

    /// Waits for `duration`.
    fn pause(&mut self, duration: Duration);
}

/// The computer's clock, from the instant it holds.
struct SystemClock(Instant);

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        thread::sleep(duration);
    }
}

/// The program that the build gave the deployment.
pub(super) struct BuiltProgram {
    /// The program image, base64.
    pub image_b64: String,
}

/// The state that a runtime's `status` reports, and its fault.
struct RuntimeState {
    state: String,
    fault: Option<String>,
}

impl RuntimeState {
    fn of(status: &Value) -> Self {
        Self {
            state: status["state"].as_str().unwrap_or("unknown").to_string(),
            fault: status["fault"]
                .as_str()
                .filter(|fault| !fault.is_empty())
                .map(str::to_string),
        }
    }

    /// The state as the task reports it, with its fault.
    fn describe(&self) -> String {
        match &self.fault {
            Some(fault) => format!("{} ({fault})", self.state),
            None => self.state.clone(),
        }
    }
}

/// The build target of a runtime on `platform` (specification 11, `status`): a device's board name,
/// or the `<arch>` of a computer's `<os>-<arch>`, when the build knows it (specification 44 §4.4);
/// `None` for any other platform. `host` names the IDE server's own CPU, never the runtime's.
fn target_of(platform: &str) -> Option<&str> {
    let known = |name: &str| {
        !name.eq_ignore_ascii_case("host") && crate::native::target_named(name).is_some()
    };
    if known(platform) {
        return Some(platform);
    }
    let (_, arch) = platform.split_once('-')?;
    known(arch).then_some(arch)
}

/// Carries out a deployment to `target` (specification 11, "Unified Web IDE deploy contract"):
/// `build` builds the project for the build target it is given, `log` takes each line of the task's
/// output and `clock` measures the waits for the runtime's state and pauses between their
/// questions.
///
/// # Errors
///
/// The step that ended the deployment, after the task restarted the program that ran when the
/// runtime refused the deployment.
pub(super) fn run_deploy(
    target: &dyn DeployTarget,
    build: &mut dyn FnMut(&str) -> Result<BuiltProgram, String>,
    log: &mut dyn FnMut(&str),
    clock: &mut dyn Clock,
) -> Result<(), String> {
    let status = target
        .control("status", None)
        .map_err(|error| format!("the runtime did not report its status: {error}"))?;
    let platform = status["platform"].as_str().unwrap_or_default();
    let before = RuntimeState::of(&status);
    let target_name = target_of(platform).ok_or_else(|| {
        format!("the runtime runs on '{platform}', whose programs the IDE does not build")
    })?;
    // A runtime whose `shutdown` ends its process could not start a program again (specification
    // 11, `status`), so its running program is not stopped.
    let program_control = status["program_control"].as_str().unwrap_or("unreported");
    if before.state != "stopped" && program_control != "keeps_control" {
        return Err(format!(
            "the runtime reports program_control '{program_control}': stopping its program would \
             end its process, so nothing is deployed; update the runtime to this release"
        ));
    }
    log(&format!(
        "The runtime runs on {platform}, and its program is {}.",
        before.describe()
    ));
    log(&format!("Building the project for {target_name}..."));
    let built = build(target_name)?;
    let request = json!({ "program_tpi_b64": built.image_b64, "restart": "cold" });

    // The runtime checks the deployment while its program still runs, so that what it would
    // refuse ends the task before anything is stopped.
    log("Checking the deployment with the runtime...");
    match target.check(request.clone()) {
        Ok(Some(answer)) if answer["ok"] == json!(true) => {}
        Ok(Some(answer)) => {
            return Err(format!(
                "the runtime refused the deployment when it checked it: {}; nothing was stopped \
                 or deployed",
                refusal_of(&answer)
            ))
        }
        Ok(None) => log(
            "The runtime cannot check a deployment, as a runtime of an earlier release cannot, \
             so it can refuse the deployment only after its program has stopped.",
        ),
        Err(error) => {
            return Err(format!(
                "the runtime did not answer the check of the deployment: {error}; nothing was \
                 stopped or deployed"
            ))
        }
    }

    if before.state != "stopped" {
        log("Stopping the runtime's program...");
        if let Err(error) = target.control("shutdown", None) {
            return Err(format!(
                "the runtime did not answer the stop: {error}; its program is {}",
                state_now(target)
            ));
        }
        wait_for(target, "stopped", clock).map_err(|state| {
            format!(
                "the runtime's program did not stop within 10 seconds: it is {}",
                state.describe()
            )
        })?;
    }

    log("Installing the new program...");
    let refusal = match target.deploy(request) {
        Ok(answer) if answer["ok"] == json!(true) => None,
        Ok(answer) => Some(refusal_of(&answer)),
        // Without an answer the runtime may have installed the program, so nothing is started
        // again.
        Err(error) => {
            return Err(format!(
                "the runtime did not answer the deployment: {error}; its program is {}",
                state_now(target)
            ))
        }
    };
    if let Some(refusal) = refusal {
        let mut error = format!("the runtime refused the deployment: {refusal}");
        // A refused deployment writes nothing, so the program that ran is still installed.
        if before.state == "running" {
            log("Starting the program that ran before again (warm)...");
            if let Err(restart) = target.control("restart", Some(json!({ "mode": "warm" }))) {
                log(&format!(
                    "The runtime did not restart its program: {restart}"
                ));
                error.push_str(&format!(
                    "; the runtime did not restart its program: {restart}"
                ));
            }
        }
        return Err(error);
    }

    log("Starting the new program (cold)...");
    wait_for(target, "running", clock).map_err(|state| {
        format!(
            "the new program did not start within 10 seconds: it is {}",
            state.describe()
        )
    })?;
    log("The new program runs.");
    Ok(())
}

/// The reason in a refusal `answer` of the runtime.
fn refusal_of(answer: &Value) -> String {
    answer["error"]
        .as_str()
        .unwrap_or("the runtime gave no reason")
        .to_string()
}

/// Asks for the runtime's state until it is `wanted`, for [`STATE_WAIT`] from the first question
/// however long each answer takes: after each other answer it pauses [`STATE_POLL`], or until the
/// wait ends when that comes sooner, and asks again, and the first answer that comes once the wait
/// has ended is the last.
///
/// # Errors
///
/// The last state reported when the runtime never reported `wanted`.
fn wait_for(
    target: &dyn DeployTarget,
    wanted: &str,
    clock: &mut dyn Clock,
) -> Result<(), RuntimeState> {
    let end = clock.now() + STATE_WAIT;
    loop {
        let last = match target.control("status", None) {
            Ok(status) => RuntimeState::of(&status),
            // The last state is that the runtime does not answer, not one it reported before.
            Err(error) => RuntimeState {
                state: String::from("not answering"),
                fault: Some(error),
            },
        };
        if last.state == wanted {
            return Ok(());
        }
        let now = clock.now();
        if now >= end {
            return Err(last);
        }
        clock.pause(STATE_POLL.min(end - now));
    }
}

/// The runtime's state as it reports it now, or that it does not answer.
fn state_now(target: &dyn DeployTarget) -> String {
    match target.control("status", None) {
        Ok(status) => RuntimeState::of(&status).describe(),
        Err(error) => format!("unknown, as the runtime does not answer ({error})"),
    }
}

/// Starts the deploy task of the project in `project_root` to `target`, as a task of the IDE, unless
/// a deployment runs: then the number of the task that runs (specification 11, "Unified Web IDE
/// deploy contract").
pub(super) fn start_ide_deploy_job(
    project_root: PathBuf,
    target: Box<dyn DeployTarget + Send>,
    store: Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    seq: Arc<AtomicU64>,
) -> Result<IdeTaskSnapshot, u64> {
    let job = begin_sole_ide_task_job("deploy", &store, &seq)?;
    let job_id = job.job_id;
    thread::spawn(move || {
        let mut log =
            |line: &str| ide_task_append_output(&store, job_id, format!("{line}\n").as_str());
        let mut build = |target: &str| build_for(&project_root, target, &store, job_id);
        let mut clock = SystemClock(Instant::now());
        match run_deploy(&*target, &mut build, &mut log, &mut clock) {
            Ok(()) => ide_task_finish(&store, job_id, true, "\n[done] deployed\n"),
            Err(error) => {
                ide_task_finish(
                    &store,
                    job_id,
                    false,
                    format!("\n[failed] {error}\n").as_str(),
                );
            }
        }
    });
    Ok(ide_task_to_snapshot(&job))
}

/// Builds the project in `project_root` for `target` as `trust-runtime build --target` builds it, its
/// output in the task `job_id`, and gives the image that the build wrote for `target`.
fn build_for(
    project_root: &Path,
    target: &str,
    store: &Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    job_id: u64,
) -> Result<BuiltProgram, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("cannot resolve the runtime executable: {error}"))?;
    let mut command = Command::new(exe);
    command
        .arg("build")
        .arg("--project")
        .arg(project_root)
        .arg("--target")
        .arg(target)
        .current_dir(project_root);
    let status = run_ide_task_process(command, store, job_id)
        .map_err(|tail| tail.trim().trim_start_matches("[error] ").to_string())?;
    if !status.success() {
        return Err(format!(
            "the build failed with exit code {}",
            status.code().unwrap_or(-1)
        ));
    }
    built_image(project_root, target)
}

/// The image that the task's build wrote for `target`, `build/program.<triple>.tpi`
/// (specification 11, "Unified Web IDE deploy contract", step 5). Never the image that the
/// project's build report names: every build of the project rewrites `build/build.json`, so a
/// build that ran after the task's own, for this computer or for another target, names its own
/// image there.
///
/// # Errors
///
/// The build knows no target `target`, or the image cannot be read.
fn built_image(project_root: &Path, target: &str) -> Result<BuiltProgram, String> {
    let target = crate::native::target_named(target)
        .ok_or_else(|| format!("the build knows no target '{target}'"))?;
    let image_path = crate::bundle_builder::target_image_path(project_root, target);
    let image = std::fs::read(&image_path)
        .map_err(|error| format!("cannot read {}: {error}", image_path.display()))?;
    Ok(BuiltProgram {
        image_b64: STANDARD.encode(image),
    })
}

#[cfg(test)]
mod tests;
