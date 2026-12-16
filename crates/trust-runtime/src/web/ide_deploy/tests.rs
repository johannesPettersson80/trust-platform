//! The web IDE's deploy task (specification 11, "Unified Web IDE deploy contract"), against a runtime
//! that answers from a script and records each request.

use std::cell::{Cell, RefCell};

use super::*;
use crate::native::target_of_platform;

mod hmi;
mod hold;

/// The image that the fake build gives, base64.
const IMAGE_B64: &str = "aW1hZ2U=";

/// The deployment hold that the fake runtime gives (specification 34 §11.2).
const HOLD: &str = "3";

/// A runtime that answers `status` with the next of its states, holding the last one, and records
/// each request it is given. A state written `!<error>` is a `status` that fails with the error.
/// Each `status` takes `status_takes` of the task's clock, `time`; every other request takes none.
/// It gives the deployment hold [`HOLD`], which ends, as on a runtime, at an accepted start that
/// names it, a `restart` or a deployment's start, and at a release that names it.
struct FakeRuntime {
    platform: &'static str,
    /// The `program_control` that `status` reports; `None` for an older runtime that reports none.
    program_control: Option<&'static str>,
    states: RefCell<Vec<(&'static str, Option<&'static str>)>>,
    /// The answer to the check of a deployment; `None` for a runtime without the check.
    check_answer: Option<Value>,
    deploy_answer: Value,
    /// The requests that fail, each with its error.
    failing: Vec<(&'static str, &'static str)>,
    /// The answer to `deployment.hold`.
    hold_answer: Value,
    /// The deployment hold in force.
    held: RefCell<Option<String>>,
    requests: RefCell<Vec<String>>,
    status_takes: Duration,
    time: Cell<Duration>,
}

impl FakeRuntime {
    /// A runtime on `platform` whose `status` reports `states` in turn, each without a fault and
    /// at once, which admits the deployment when it checks it, and whose deployment answers
    /// `deploy_answer`.
    fn new(platform: &'static str, states: &[&'static str], deploy_answer: Value) -> Self {
        Self {
            platform,
            program_control: Some("keeps_control"),
            states: RefCell::new(states.iter().map(|state| (*state, None)).collect()),
            check_answer: Some(json!({ "ok": true })),
            deploy_answer,
            failing: Vec::new(),
            hold_answer: json!({ "hold": HOLD }),
            held: RefCell::new(None),
            requests: RefCell::new(Vec::new()),
            status_takes: Duration::ZERO,
            time: Cell::new(Duration::ZERO),
        }
    }

    /// The runtime with the check of a deployment answering `answer`, or without the check.
    fn with_check(mut self, answer: Option<Value>) -> Self {
        self.check_answer = answer;
        self
    }

    /// The runtime with each `status` taking `duration` to answer.
    fn answering_status_in(mut self, duration: Duration) -> Self {
        self.status_takes = duration;
        self
    }

    /// The runtime with its `status` reporting `program_control`, or none.
    fn with_program_control(mut self, program_control: Option<&'static str>) -> Self {
        self.program_control = program_control;
        self
    }

    /// The runtime with `deployment.hold` answering `answer`.
    fn with_hold_answer(mut self, answer: Value) -> Self {
        self.hold_answer = answer;
        self
    }

    /// The runtime with its `request` (`shutdown`, `restart`, `deployment.hold`,
    /// `deployment.release`, `check` or `deploy`) failing with `error`.
    fn failing(mut self, request: &'static str, error: &'static str) -> Self {
        self.failing.push((request, error));
        self
    }

    fn failure(&self, request: &str) -> Option<String> {
        self.failing
            .iter()
            .find(|(failing, _)| *failing == request)
            .map(|(_, error)| (*error).to_string())
    }

    fn requests(&self) -> Vec<String> {
        self.requests.borrow().clone()
    }

    /// The deployment hold in force.
    fn held(&self) -> Option<String> {
        self.held.borrow().clone()
    }

    /// Ends the hold that `params` names when it is the hold in force, and returns whether it was.
    fn end_hold(&self, params: Option<&Value>) -> bool {
        let named = params.and_then(|params| params["hold"].as_str());
        let mut held = self.held.borrow_mut();
        let ends = named.is_some() && held.as_deref() == named;
        if ends {
            *held = None;
        }
        ends
    }
}

impl DeployTarget for FakeRuntime {
    fn control(&self, request_type: &str, params: Option<Value>) -> Result<Value, String> {
        self.requests.borrow_mut().push(match &params {
            Some(params) => format!("{request_type} {params}"),
            None => request_type.to_string(),
        });
        if let Some(error) = self.failure(request_type) {
            return Err(error);
        }
        match request_type {
            "status" => {
                self.time.set(self.time.get() + self.status_takes);
                let mut states = self.states.borrow_mut();
                let (state, fault) = if states.len() > 1 {
                    states.remove(0)
                } else {
                    states[0]
                };
                if let Some(error) = state.strip_prefix('!') {
                    return Err(error.to_string());
                }
                Ok(json!({
                    "platform": self.platform,
                    "program_control": self.program_control,
                    "state": state,
                    "fault": fault,
                }))
            }
            "shutdown" => Ok(json!({ "status": "ok" })),
            "restart" => {
                self.end_hold(params.as_ref());
                Ok(json!({ "status": "ok" }))
            }
            "deployment.hold" => {
                *self.held.borrow_mut() = self.hold_answer["hold"].as_str().map(str::to_string);
                Ok(self.hold_answer.clone())
            }
            "deployment.release" => Ok(json!({ "released": self.end_hold(params.as_ref()) })),
            other => Err(format!("unexpected request {other}")),
        }
    }

    fn check(&self, request: Value) -> Result<Option<Value>, String> {
        self.requests.borrow_mut().push(format!("check {request}"));
        match self.failure("check") {
            Some(error) => Err(error),
            None => Ok(self.check_answer.clone()),
        }
    }

    fn deploy(&self, request: Value) -> Result<Value, String> {
        self.requests.borrow_mut().push(format!("deploy {request}"));
        match self.failure("deploy") {
            Some(error) => Err(error),
            None => {
                // An admitted deployment's start ends the hold it names.
                if self.deploy_answer["ok"] == json!(true) {
                    self.end_hold(Some(&request));
                }
                Ok(self.deploy_answer.clone())
            }
        }
    }
}

/// The task's clock in a test: the runtime's `time`, which each pause moves on, and the number of
/// pauses, each of which must be the 100 ms of the specification.
struct FakeClock<'a> {
    time: &'a Cell<Duration>,
    pauses: u32,
}

impl Clock for FakeClock<'_> {
    fn now(&self) -> Duration {
        self.time.get()
    }

    fn pause(&mut self, duration: Duration) {
        assert_eq!(duration, Duration::from_millis(100));
        self.pauses += 1;
        self.time.set(self.time.get() + duration);
    }
}

/// The deployment that the task sends: the built image, started cold, with the task's hold.
fn deploy_request() -> String {
    format!(
        "deploy {}",
        json!({ "program_tpi_b64": IMAGE_B64, "restart": "cold", "hold": HOLD })
    )
}

/// The release of the task's hold.
fn release_request() -> String {
    format!("deployment.release {}", json!({ "hold": HOLD }))
}

/// The warm start of the program that ran before, with the task's hold.
fn warm_restart_request() -> String {
    format!("restart {}", json!({ "mode": "warm", "hold": HOLD }))
}

/// The check of the deployment that the task asks for: the body of [`deploy_request`].
fn check_request() -> String {
    format!(
        "check {}",
        json!({ "program_tpi_b64": IMAGE_B64, "restart": "cold" })
    )
}

/// The outcome of a deployment to `runtime` whose build gives [`IMAGE_B64`], the message that
/// ended it, whether it offers to accept broken bindings, the targets it was asked to build for,
/// the lines it wrote, the pauses it made and the time it took.
struct Run {
    outcome: Result<(), String>,
    acceptable: bool,
    built_for: Vec<String>,
    log: Vec<String>,
    pauses: u32,
    took: Duration,
}

/// How a test starts the task: whether its build fails, the project's HMI bundle, why that bundle
/// cannot be read, and whether the deployment accepts broken bindings.
#[derive(Default)]
struct Start {
    build_fails: bool,
    hmi: Option<Value>,
    hmi_unreadable: Option<&'static str>,
    accept_broken_bindings: bool,
}

fn run(runtime: &FakeRuntime, build_fails: bool) -> Run {
    run_started(
        runtime,
        Start {
            build_fails,
            ..Start::default()
        },
    )
}

fn run_started(runtime: &FakeRuntime, start: Start) -> Run {
    let mut built_for = Vec::new();
    let mut log = Vec::new();
    let mut clock = FakeClock {
        time: &runtime.time,
        pauses: 0,
    };
    let outcome = run_deploy(
        runtime,
        start.accept_broken_bindings,
        &mut |target: &str| {
            built_for.push(target.to_string());
            if start.build_fails {
                Err(String::from("the build failed with exit code 1"))
            } else {
                Ok(BuiltProgram {
                    image_b64: String::from(IMAGE_B64),
                })
            }
        },
        &mut || match start.hmi_unreadable {
            Some(reason) => Err(reason.to_string()),
            None => Ok(start.hmi.clone()),
        },
        &mut |line: &str| log.push(line.to_string()),
        &mut clock,
    );
    Run {
        acceptable: outcome
            .as_ref()
            .is_err_and(|failure| failure.bindings_acceptable),
        outcome: outcome.map_err(|failure| failure.message),
        built_for,
        log,
        pauses: clock.pauses,
        took: runtime.time.get(),
    }
}

#[test]
fn a_running_program_is_stopped_then_the_new_one_is_deployed_and_started_cold() {
    // Steps 1 to 6: the status names the build target, the build comes first, the runtime checks
    // the deployment before its program is stopped, the task takes the runtime's deployment hold
    // before the stop, the program is stopped and reported stopped before the image is deployed
    // with a cold restart and the hold, whose start ends the hold, and the task waits until the
    // new program runs. Wrong behaviour: the deployment sent to a running program (which the
    // runtime refuses), sent before the stop is reported, carrying sources or another restart,
    // the check left out or asked after the stop, the hold taken only after the stop or not named
    // by the deployment, or the task ending before the program runs.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "running", "stopped", "stopped", "running"],
        json!({ "ok": true }),
    );
    let run = run(&runtime, false);
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(run.built_for, vec!["x86_64"]);
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            "status".to_string(),
            deploy_request(),
            "status".to_string(),
            "status".to_string(),
        ]
    );
    assert_eq!(
        runtime.held(),
        None,
        "the new program's start ended the hold"
    );
    assert_eq!(
        run.pauses, 2,
        "one pause after each answer that was not yet wanted"
    );
    assert_eq!(
        run.log,
        vec![
            "The runtime runs on linux-x86_64, and its program is running.",
            "Building the project for x86_64...",
            "Checking the deployment with the runtime...",
            "Taking the runtime's deployment hold...",
            "Stopping the runtime's program...",
            "Installing the new program...",
            "Starting the new program (cold)...",
            "The new program runs.",
        ]
    );
}

#[test]
fn a_stopped_program_is_deployed_without_a_stop() {
    // Step 4: a runtime that reports its program stopped is not stopped again. Wrong behaviour: a
    // `shutdown` sent to it.
    let runtime = FakeRuntime::new(
        "linux-aarch64",
        &["stopped", "running"],
        json!({ "ok": true }),
    );
    let run = run(&runtime, false);
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(run.built_for, vec!["aarch64"]);
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            deploy_request(),
            "status".to_string()
        ]
    );
}

#[test]
fn a_failed_build_leaves_the_program_running() {
    // Step 2: a failed build ends the task, and the runtime keeps running its program. Wrong
    // behaviour: the program stopped before the build, and left stopped by the failed build.
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }));
    let run = run(&runtime, true);
    assert_eq!(
        run.outcome,
        Err(String::from("the build failed with exit code 1"))
    );
    assert_eq!(runtime.requests(), vec!["status"]);
}

#[test]
fn a_refused_deployment_starts_the_program_that_ran_again_warm() {
    // A deployment that the runtime refuses after its check passed, as when something changed in
    // between, writes nothing, so the task starts the program that ran before again with `restart
    // warm` and the task's hold, which that start ends, gives the hold back, and ends with the
    // refusal. Wrong behaviour: the plant left stopped, the old program started cold (its RETAIN
    // variables lost), its start refused for the task's own hold, or the refusal reported as a
    // success.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped"],
        json!({ "ok": false, "error": "deploy signature required" }),
    );
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime refused the deployment: deploy signature required"
        ))
    );
    assert!(!run.acceptable, "only broken bindings may be accepted");
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            deploy_request(),
            warm_restart_request(),
            release_request(),
        ]
    );
    assert_eq!(runtime.held(), None);
}

#[test]
fn a_refused_deployment_to_a_stopped_program_starts_nothing() {
    // The program that ran before is started again only when it was running, and the task gives
    // its hold back. Wrong behaviour: a stopped program started by a deployment that failed, or
    // the runtime left held for a minute after it.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["stopped"],
        json!({ "ok": false, "error": "invalid image" }),
    );
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime refused the deployment: invalid image"
        ))
    );
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            deploy_request(),
            release_request(),
        ]
    );
    assert_eq!(runtime.held(), None);
}

#[test]
fn a_program_that_does_not_stop_within_ten_seconds_gets_no_deployment() {
    // Step 4: with answers that take no time, the task asks at 0 s, 0.1 s and so on, 100 ms apart,
    // until the answer at 10 s, the first once the 10 seconds have ended: 101 questions and 100
    // pauses. It then ends with the state, and nothing is deployed. Wrong behaviour: a deployment
    // sent to a program that still runs, or a wait without end.
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }));
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime's program did not stop within 10 seconds: it is running"
        ))
    );
    assert_eq!(run.pauses, 100);
    assert_eq!(run.took, Duration::from_secs(10));
    let requests = runtime.requests();
    assert_eq!(
        requests.len(),
        106,
        "status, check, hold, shutdown, 101 questions and the release"
    );
    assert!(!requests
        .iter()
        .any(|request| request.starts_with("deploy ")));
    assert_eq!(requests.last(), Some(&release_request()));
    assert_eq!(runtime.held(), None);
}

#[test]
fn a_new_program_that_does_not_run_ends_the_task_with_its_state_and_fault() {
    // Step 6: a program that faults when it starts ends the task with the state and the fault that
    // the runtime reports. Wrong behaviour: the task reporting a deployment whose program never
    // ran as a success.
    let runtime = FakeRuntime::new("linux-x86_64", &["stopped"], json!({ "ok": true }));
    runtime
        .states
        .borrow_mut()
        .push(("faulted", Some("division by zero in Main")));
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the new program did not start within 10 seconds: it is faulted (division by zero in Main)"
        ))
    );
    assert_eq!(run.pauses, 100);
}

#[test]
fn a_device_gets_the_project_built_for_its_board() {
    // Step 1: a device reports its board name as its platform, and the project is built for that
    // board, as for a computer's CPU (specification 34: a board works as trust-runtime on a
    // computer does). Wrong behaviour: a board refused, or the project built for a computer.
    let runtime = FakeRuntime::new(
        "esp32c6",
        &["running", "stopped", "running"],
        json!({ "ok": true }),
    );
    let run = run(&runtime, false);
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(run.built_for, vec!["esp32c6"]);
    assert_eq!(run.log[1], "Building the project for esp32c6...");
}

#[test]
fn a_runtime_whose_programs_the_ide_does_not_build_gets_nothing() {
    // Step 1: a platform whose target the build does not know ends the task before anything is
    // built or stopped. Wrong behaviour: the project built for the IDE server's own CPU and sent
    // to a runtime that cannot run it.
    for platform in ["rp2040", "linux-riscv64", "host", "linux-host"] {
        let runtime = FakeRuntime::new(platform, &["running"], json!({ "ok": true }));
        let run = run(&runtime, false);
        assert_eq!(
            run.outcome,
            Err(format!(
                "the runtime runs on '{platform}', whose programs the IDE does not build"
            ))
        );
        assert!(run.built_for.is_empty(), "{platform}");
        assert_eq!(runtime.requests(), vec!["status"], "{platform}");
    }
}

#[test]
fn the_target_is_a_computers_arch_or_a_devices_board() {
    // Specification 11 `status`: a computer reports `<os>-<arch>`, whose module is built for its
    // CPU on every operating system (specification 44 §4.4), and a device its board name. Wrong
    // behaviour: the operating system taken for the CPU, a Windows or macOS runtime refused, a
    // board refused, or `host`, the IDE server's own CPU, taken for the runtime's.
    assert_eq!(target_of_platform("linux-x86_64"), Some("x86_64"));
    assert_eq!(target_of_platform("windows-x86_64"), Some("x86_64"));
    assert_eq!(target_of_platform("macos-aarch64"), Some("aarch64"));
    assert_eq!(target_of_platform("linux-aarch64"), Some("aarch64"));
    assert_eq!(target_of_platform("esp32c6"), Some("esp32c6"));
    assert_eq!(target_of_platform("stm32u5a9"), Some("stm32u5a9"));
    assert_eq!(target_of_platform("host"), None);
    assert_eq!(target_of_platform("linux-host"), None);
}

#[test]
fn a_runtime_on_linux_armv7_gets_a_program_built_for_armv7() {
    // Specification 11 `status` and step 1: a runtime on Linux ARMv7 reports `linux-arm`, in Rust's
    // name of its CPU, and `arm` names the ARMv7 target (specification 44 §4.4). Wrong behaviour:
    // the runtime refused as one whose programs the IDE does not build, since no target is named
    // `arm`, or its program built for another CPU.
    assert_eq!(target_of_platform("linux-arm"), Some("armv7"));
    assert_eq!(target_of_platform("arm"), None);
    let runtime = FakeRuntime::new("linux-arm", &["stopped", "running"], json!({ "ok": true }));
    let run = run(&runtime, false);
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(run.built_for, vec!["armv7"]);
}

#[test]
fn the_task_deploys_the_image_its_build_wrote_for_the_target_not_the_one_the_report_names() {
    // Step 4: the task deploys the image that its build wrote for the runtime's target,
    // `build/program.<triple>.tpi` (specification 11 §6.8.1d; the ESP32-C6's triple is
    // `riscv32imac-unknown-none-elf` and the STM32U5A9's `thumbv8m.main-none-eabihf`,
    // specification 44 §4.4). A Build for this computer that ran after the task's build leaves
    // `build/build.json` naming `program.tpi`. Wrong behaviour: the task takes the image that the
    // shared report names, and sends a board this computer's image (G399).
    use base64::Engine as _;

    let project = trust_test_support::unique_temp_path("ide-deploy-target-image");
    std::fs::create_dir_all(project.join("build")).expect("create the build folder");
    std::fs::write(
        project.join("build/program.riscv32imac-unknown-none-elf.tpi"),
        b"the board's image",
    )
    .expect("write the board's image");
    std::fs::write(project.join("program.tpi"), b"this computer's image")
        .expect("write this computer's image");
    std::fs::write(
        project.join("build/build.json"),
        json!({
            "command": "build",
            "target": "x86_64-unknown-linux-gnu",
            "image": project.join("program.tpi").display().to_string(),
        })
        .to_string(),
    )
    .expect("write the later build's report");

    let built = built_image(&project, "esp32c6").expect("the board's image");
    assert_eq!(built.image_b64, STANDARD.encode(b"the board's image"));
    // No image was built for the STM32U5A9, whatever the report names. The path is formed as the
    // task forms it, one part at a time, so that it names the file with this system's separator.
    let missing = project
        .join("build")
        .join("program.thumbv8m.main-none-eabihf.tpi");
    let error = built_image(&project, "stm32u5a9")
        .err()
        .expect("no image for the STM32U5A9");
    assert!(
        error.starts_with(&format!("cannot read {}: ", missing.display())),
        "{error}"
    );
    let _ = std::fs::remove_dir_all(&project);
}

#[test]
fn a_runtime_whose_stop_ends_its_process_gets_nothing_stopped_or_built() {
    // Step 1: a runtime that reports `program_control` other than `keeps_control`, or none, ends
    // its process at `shutdown` (specification 11, `status`), so its running program is not
    // stopped: the task ends before anything is built or stopped. A stopped program needs no stop,
    // so it is deployed. Wrong behaviour: a `shutdown` that ends an older runtime's process, after
    // which nothing can start a program on it.
    for (reported, named) in [(Some("process"), "process"), (None, "unreported")] {
        let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
            .with_program_control(reported);
        let run = run(&runtime, false);
        assert_eq!(
            run.outcome,
            Err(format!(
                "the runtime reports program_control '{named}': stopping its program would end \
                 its process, so nothing is deployed; update the runtime to this release"
            ))
        );
        assert!(run.built_for.is_empty());
        assert_eq!(runtime.requests(), vec!["status"]);
    }
    let stopped = FakeRuntime::new(
        "linux-x86_64",
        &["stopped", "running"],
        json!({ "ok": true }),
    )
    .with_program_control(Some("process"));
    assert_eq!(run(&stopped, false).outcome, Ok(()));
}

#[test]
fn a_stop_that_the_runtime_does_not_answer_ends_the_task_with_the_state_it_then_reports() {
    // Step 4: a `shutdown` that fails ends the task with the error and the state that the runtime
    // reports when asked once more, and nothing is deployed or restarted. Wrong behaviour: "did not
    // stop" said of a program that the stop did reach (here it reports stopped), or a deployment
    // sent after a failed stop.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped"],
        json!({ "ok": true }),
    )
    .failing("shutdown", "no response within 5000 ms");
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime did not answer the stop: no response within 5000 ms; its program is stopped"
        ))
    );
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            release_request(),
        ]
    );
    assert_eq!(runtime.held(), None);
}

#[test]
fn a_deployment_without_an_answer_starts_nothing_again() {
    // Step 5: a deployment whose answer does not come may have been installed, so the task starts
    // nothing again and ends with the error and the state that the runtime then reports. Wrong
    // behaviour: the error reported as a refusal and the program started again warm, which may be
    // the new program that the runtime installed and started.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped", "running"],
        json!({ "ok": true }),
    )
    .failing("deploy", "proxy request failed: timed out");
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime did not answer the deployment: proxy request failed: timed out; its \
             program is running"
        ))
    );
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            deploy_request(),
            "status".to_string(),
            release_request(),
        ]
    );
}

#[test]
fn a_refusal_whose_warm_restart_fails_says_both() {
    // A refused deployment starts the program that ran before again warm; when the runtime does not
    // answer that restart, the task's error says so after the refusal. Wrong behaviour: an error
    // that names only the refusal, as if the program that ran before were running again.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped"],
        json!({ "ok": false, "error": "invalid image" }),
    )
    .failing("restart", "connection refused");
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime refused the deployment: invalid image; the runtime did not restart its \
             program: connection refused"
        ))
    );
}

#[test]
fn a_runtime_that_stops_answering_while_the_task_waits_is_reported_so() {
    // Step 6: a `status` that fails while the task waits counts as the state "not answering" with
    // the error, so the task never reports a state that the runtime reported before. Wrong
    // behaviour: "it is stopped" said of a runtime that no longer answers.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["stopped", "stopped", "!connection refused"],
        json!({ "ok": true }),
    );
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the new program did not start within 10 seconds: it is not answering (connection \
             refused)"
        ))
    );
    assert_eq!(run.pauses, 100);
}

#[test]
fn a_deployment_that_the_runtime_refuses_when_it_checks_it_stops_nothing() {
    // Step 3: the runtime checks the deployment while its program runs, and a refusal ends the task
    // before anything is stopped, with the refusal, so the program keeps running. Here a runtime
    // without a project folder and one whose policy requires a signed deployment. Wrong behaviour:
    // the refusal coming only after the stop, so the plant restarts warm and its non-RETAIN values
    // reset (G420).
    for refusal in [
        "project folder unavailable",
        "signed deploy required by runtime.deploy.require_signed",
    ] {
        let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
            .with_check(Some(json!({ "ok": false, "error": refusal })));
        let run = run(&runtime, false);
        assert_eq!(
            run.outcome,
            Err(format!(
                "the runtime refused the deployment when it checked it: {refusal}; nothing was \
                 stopped or deployed"
            ))
        );
        assert_eq!(
            runtime.requests(),
            vec!["status".to_string(), check_request()],
            "{refusal}"
        );
    }
}

#[test]
fn a_check_that_the_runtime_does_not_answer_stops_nothing() {
    // Step 3: a check whose answer does not come ends the task with the error before anything is
    // stopped. Wrong behaviour: the program stopped without knowing whether the runtime would take
    // the deployment.
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .failing("check", "proxy request failed: timed out");
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime did not answer the check of the deployment: proxy request failed: timed \
             out; nothing was stopped or deployed"
        ))
    );
    assert_eq!(
        runtime.requests(),
        vec!["status".to_string(), check_request()]
    );
}

#[test]
fn a_runtime_without_the_check_is_named_so_and_deployed_to() {
    // Step 3: a runtime of an earlier release has no check; the task says so in its output and goes
    // on, so such a runtime refuses only at step 5. Wrong behaviour: a deployment to an older
    // runtime refused because it cannot check, or the output silent about the later refusal.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped", "running"],
        json!({ "ok": true }),
    )
    .with_check(None);
    let run = run(&runtime, false);
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            deploy_request(),
            "status".to_string(),
        ]
    );
    assert_eq!(
        run.log[3],
        "The runtime cannot check a deployment, as a runtime of an earlier release cannot, so it \
         can refuse the deployment only after its program has stopped."
    );
}

#[test]
fn a_wait_lasts_ten_seconds_however_long_the_runtime_takes_to_answer() {
    // Step 4 and the waits' rule: each `status` takes 5 seconds, the most that another runtime has
    // to answer. Worked by hand: the first status answers at 5 s; the wait begins then and ends at
    // 15 s; its first answer comes at 10 s, the pause takes it to 10.1 s, and the second answer, at
    // 15.1 s, is the first once the wait has ended, so the task ends at 15.1 s after two questions
    // and one pause. Wrong behaviour: a wait that counts its questions, here 100 of 5.1 s each, so
    // the task holds the runtime stopped, or still running, for minutes (G420).
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .answering_status_in(Duration::from_secs(5));
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime's program did not stop within 10 seconds: it is running"
        ))
    );
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            check_request(),
            "deployment.hold".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            "status".to_string(),
            release_request(),
        ]
    );
    assert_eq!((run.pauses, run.took), (1, Duration::from_millis(15_100)));
}

#[test]
fn another_runtime_that_answers_the_check_with_404_has_no_check() {
    // Step 3: a runtime of an earlier release answers the check's route with 404, its answer to a
    // route it does not have, which no answer of the check has; every other answer is the check's,
    // a refusal included. Wrong behaviour: an older runtime's 404 taken for a refusal, so that the
    // IDE could no longer deploy to it, or a refusal such as a runtime without a project folder
    // (400) taken for a missing check, so that it comes only after the stop.
    use super::targets::check_answer;
    let missing = json!({ "ok": false, "error": "invalid remote response" });
    let folder = json!({ "ok": false, "error": "project folder unavailable" });
    assert_eq!(check_answer(404, missing), None);
    assert_eq!(check_answer(400, folder.clone()), Some(folder));
    assert_eq!(
        check_answer(200, json!({ "ok": true })),
        Some(json!({ "ok": true }))
    );
    assert_eq!(
        check_answer(403, json!({ "error": "forbidden" })),
        Some(json!({ "ok": false, "error": "forbidden" }))
    );
}
