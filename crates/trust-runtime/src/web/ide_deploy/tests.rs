//! The web IDE's deploy task (specification 11, "Unified Web IDE deploy contract"), against a runtime
//! that answers from a script and records each request.

use std::cell::{Cell, RefCell};

use super::*;

/// The image that the fake build gives, base64.
const IMAGE_B64: &str = "aW1hZ2U=";

/// A runtime that answers `status` with the next of its states, holding the last one, and records
/// each request it is given. A state written `!<error>` is a `status` that fails with the error.
struct FakeRuntime {
    platform: &'static str,
    /// The `program_control` that `status` reports; `None` for an older runtime that reports none.
    program_control: Option<&'static str>,
    states: RefCell<Vec<(&'static str, Option<&'static str>)>>,
    deploy_answer: Value,
    /// The requests that fail, each with its error.
    failing: Vec<(&'static str, &'static str)>,
    requests: RefCell<Vec<String>>,
}

impl FakeRuntime {
    /// A runtime on `platform` whose `status` reports `states` in turn, each without a fault, and
    /// whose deployment answers `deploy_answer`.
    fn new(platform: &'static str, states: &[&'static str], deploy_answer: Value) -> Self {
        Self {
            platform,
            program_control: Some("keeps_control"),
            states: RefCell::new(states.iter().map(|state| (*state, None)).collect()),
            deploy_answer,
            failing: Vec::new(),
            requests: RefCell::new(Vec::new()),
        }
    }

    /// The runtime with its `status` reporting `program_control`, or none.
    fn with_program_control(mut self, program_control: Option<&'static str>) -> Self {
        self.program_control = program_control;
        self
    }

    /// The runtime with its `request` (`shutdown`, `restart` or `deploy`) failing with `error`.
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
}

impl DeployTarget for FakeRuntime {
    fn control(&self, request_type: &str, params: Option<Value>) -> Result<Value, String> {
        self.requests.borrow_mut().push(match params {
            Some(params) => format!("{request_type} {params}"),
            None => request_type.to_string(),
        });
        if let Some(error) = self.failure(request_type) {
            return Err(error);
        }
        match request_type {
            "status" => {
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
            "shutdown" | "restart" => Ok(json!({ "status": "ok" })),
            other => Err(format!("unexpected request {other}")),
        }
    }

    fn deploy(&self, request: Value) -> Result<Value, String> {
        self.requests.borrow_mut().push(format!("deploy {request}"));
        match self.failure("deploy") {
            Some(error) => Err(error),
            None => Ok(self.deploy_answer.clone()),
        }
    }
}

/// The deployment that the task sends: the built image, started cold.
fn deploy_request() -> String {
    format!(
        "deploy {}",
        json!({ "program_tpi_b64": IMAGE_B64, "restart": "cold" })
    )
}

/// The outcome of a deployment to `runtime` whose build gives [`IMAGE_B64`], the targets it was
/// asked to build for, the lines it wrote and the pauses it made.
struct Run {
    outcome: Result<(), String>,
    built_for: Vec<String>,
    log: Vec<String>,
    pauses: u32,
}

fn run(runtime: &FakeRuntime, build_fails: bool) -> Run {
    let mut built_for = Vec::new();
    let mut log = Vec::new();
    let pauses = Cell::new(0);
    let outcome = run_deploy(
        runtime,
        &mut |target: &str| {
            built_for.push(target.to_string());
            if build_fails {
                Err(String::from("the build failed with exit code 1"))
            } else {
                Ok(BuiltProgram {
                    image_b64: String::from(IMAGE_B64),
                })
            }
        },
        &mut |line: &str| log.push(line.to_string()),
        &mut |pause: Duration| {
            assert_eq!(pause, Duration::from_millis(100));
            pauses.set(pauses.get() + 1);
        },
    );
    Run {
        outcome,
        built_for,
        log,
        pauses: pauses.get(),
    }
}

#[test]
fn a_running_program_is_stopped_then_the_new_one_is_deployed_and_started_cold() {
    // Steps 1 to 5: the status names the build target, the build comes first, the program is stopped and
    // reported stopped before the image is deployed with a cold restart, and the task waits until
    // the new program runs. Wrong behaviour: the deployment sent to a running program (which the
    // runtime refuses), sent before the stop is reported, carrying sources or another restart, or
    // the task ending before the program runs.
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
            "shutdown".to_string(),
            "status".to_string(),
            "status".to_string(),
            deploy_request(),
            "status".to_string(),
            "status".to_string(),
        ]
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
            "Stopping the runtime's program...",
            "Installing the new program...",
            "Starting the new program (cold)...",
            "The new program runs.",
        ]
    );
}

#[test]
fn a_stopped_program_is_deployed_without_a_stop() {
    // Step 3: a runtime that reports its program stopped is not stopped again. Wrong behaviour: a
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
        vec!["status".to_string(), deploy_request(), "status".to_string()]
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
    // A refused deployment writes nothing, so the task starts the program that ran before again
    // with `restart warm`, and ends with the refusal. Wrong behaviour: the plant left stopped, the
    // old program started cold (its RETAIN variables lost), or the refusal reported as a success.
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
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            deploy_request(),
            format!("restart {}", json!({ "mode": "warm" })),
        ]
    );
}

#[test]
fn a_refused_deployment_to_a_stopped_program_starts_nothing() {
    // The program that ran before is started again only when it was running. Wrong behaviour: a
    // stopped program started by a deployment that failed.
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
        vec!["status".to_string(), deploy_request()]
    );
}

#[test]
fn a_program_that_does_not_stop_within_ten_seconds_gets_no_deployment() {
    // Step 3: the task asks 100 times, 100 ms apart, then ends with the state, and nothing is
    // deployed. Wrong behaviour: a deployment sent to a program that still runs, or a wait without
    // end.
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }));
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime's program did not stop within 10 seconds: it is running"
        ))
    );
    assert_eq!(run.pauses, 100);
    let requests = runtime.requests();
    assert_eq!(requests.len(), 102, "status, shutdown and 100 polls");
    assert!(!requests.iter().any(|request| request.starts_with("deploy")));
}

#[test]
fn a_new_program_that_does_not_run_ends_the_task_with_its_state_and_fault() {
    // Step 5: a program that faults when it starts ends the task with the state and the fault that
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
    for platform in ["rp2040", "linux-armv7", "host", "linux-host"] {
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
    assert_eq!(target_of("linux-x86_64"), Some("x86_64"));
    assert_eq!(target_of("windows-x86_64"), Some("x86_64"));
    assert_eq!(target_of("macos-aarch64"), Some("aarch64"));
    assert_eq!(target_of("linux-aarch64"), Some("aarch64"));
    assert_eq!(target_of("esp32c6"), Some("esp32c6"));
    assert_eq!(target_of("stm32u5a9"), Some("stm32u5a9"));
    assert_eq!(target_of("host"), None);
    assert_eq!(target_of("linux-host"), None);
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
    // Step 3: a `shutdown` that fails ends the task with the error and the state that the runtime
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
    assert_eq!(runtime.requests(), vec!["status", "shutdown", "status"]);
}

#[test]
fn a_deployment_without_an_answer_starts_nothing_again() {
    // Step 4: a deployment whose answer does not come may have been installed, so the task starts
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
            "shutdown".to_string(),
            "status".to_string(),
            deploy_request(),
            "status".to_string(),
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
    // Step 5: a `status` that fails while the task waits counts as the state "not answering" with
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
