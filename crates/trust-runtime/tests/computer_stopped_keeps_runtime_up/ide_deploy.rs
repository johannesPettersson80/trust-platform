//! The web IDE's deploy on the real runtime (specification 11, "Unified Web IDE deploy contract"):
//! the IDE server builds the edited project for the runtime's CPU, stops the runtime's program,
//! installs the new one and starts it cold, on the runtime that serves the IDE and on another one.

use std::time::Instant;

use super::*;

/// How long a deploy task may take: it builds the project's native program first.
const DEPLOY_WAIT: Duration = Duration::from_secs(600);

/// The lines that the task writes for each step of a deployment to a running program, in order
/// (specification 11, "Unified Web IDE deploy contract", steps 1 to 5). The runtime runs on this
/// computer and names its platform `<os>-<arch>` (specification 11, `status`), and the IDE builds
/// the project for that CPU.
fn steps() -> [String; 7] {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    [
        format!("The runtime runs on {os}-{arch}, and its program is running."),
        format!("Building the project for {arch}..."),
        "Stopping the runtime's program...".to_string(),
        "Installing the new program...".to_string(),
        "Starting the new program (cold)...".to_string(),
        "The new program runs.".to_string(),
        "[done] deployed".to_string(),
    ]
}

/// The JSON answer of the IDE to `body` posted to `url`, with the IDE session `session` when it has
/// one.
fn post_to_ide(url: &str, session: Option<&str>, body: &Value) -> Value {
    let mut request = ureq::post(url).header("Content-Type", "application/json");
    if let Some(session) = session {
        request = request.header("X-Trust-Ide-Session", session);
    }
    let text = request
        .send(body.to_string())
        .expect("the IDE answers")
        .body_mut()
        .read_to_string()
        .expect("read the answer");
    serde_json::from_str(&text).expect("the answer is JSON")
}

/// Starts the deploy task of `runtime`'s web IDE with `body` through an Editor session, waits until
/// the task ends and gives it.
fn deploy_through_the_ide(runtime: &Runtime, body: Value) -> Value {
    let base = runtime.web_base();
    let session = post_to_ide(
        &format!("{base}/api/ide/session"),
        None,
        &json!({"role": "editor"}),
    );
    let session = session["result"]["token"]
        .as_str()
        .expect("a session token")
        .to_string();
    let started = post_to_ide(&format!("{base}/api/ide/deploy"), Some(&session), &body);
    assert_eq!(started["ok"], json!(true), "{started}");
    assert_eq!(started["result"]["kind"], json!("deploy"));
    let job = started["result"]["job_id"].as_u64().expect("a task id");
    let deadline = Instant::now() + DEPLOY_WAIT;
    loop {
        let text = ureq::get(&format!("{base}/api/ide/task?id={job}"))
            .header("X-Trust-Ide-Session", &session)
            .call()
            .expect("the IDE reports the task")
            .body_mut()
            .read_to_string()
            .expect("read the task");
        let task: Value = serde_json::from_str(&text).expect("the task is JSON");
        if task["result"]["status"] == json!("completed") {
            return task["result"].clone();
        }
        assert!(
            Instant::now() < deadline,
            "the deploy task ended within {DEPLOY_WAIT:?}: {task}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Asserts that the task succeeded and that its output holds the lines of [`steps`] in order.
fn assert_deployed(task: &Value) {
    let output = task["output"].as_str().expect("the task's output");
    assert_eq!(task["success"], json!(true), "{output}");
    let mut rest = output;
    for step in steps() {
        let at = rest.find(step.as_str()).unwrap_or_else(|| {
            panic!("the output names '{step}' after the steps before it:\n{output}")
        });
        rest = &rest[at + step.len()..];
    }
}

/// Writes the second step into `project`'s `src/Main.st`, as an edit in the IDE saves it.
fn edit_to_step_two(project: &std::path::Path) {
    let main = project.join("src/Main.st");
    let text = fs::read_to_string(&main).expect("read src/Main.st");
    assert!(text.contains(STEP_ONE), "{text}");
    fs::write(&main, text.replace(STEP_ONE, STEP_TWO)).expect("edit src/Main.st");
}

#[test]
fn the_ide_deploys_the_edited_project_to_the_running_runtime_that_serves_it() {
    // Steps 1 to 5 on the runtime that serves the IDE, whose project is the IDE's: while the
    // program runs, the edited project is built, the program stopped, the new one installed and
    // started cold, and the task succeeds once it runs; the IDE's badge then finds the runtime in
    // sync. Wrong behaviour: the deployment refused because the program runs, as the browser's
    // flow met it, or the old program started again.
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    let before = run_until_the_counter_is_high(&runtime);
    edit_to_step_two(runtime.project());

    let task = deploy_through_the_ide(&runtime, json!({"target": null}));

    assert_deployed(&task);
    assert_eq!(runtime.status().state, "running");
    assert_climbs_by(&runtime, before, 2);
    let program = program_sources(&runtime, 9);
    assert_eq!(
        ide_sync_status(&runtime, &program, json!([])),
        json!({"state": "in_sync", "changed": [], "complete": true})
    );
}

#[test]
fn the_ide_deploys_to_another_runtime_through_its_web_interface() {
    // The task reaches another runtime through its web interface: that runtime stops its program,
    // installs the one built from the IDE's edited project and runs it, while the runtime that
    // serves the IDE keeps running its own program. The deployment sends no sources, so the other
    // runtime's `src/Main.st` stays as it was. Wrong behaviour: the other runtime keeping its old
    // program, as the browser's flow left a stopped runtime, the IDE's own runtime stopped or given
    // the program, or the IDE's sources written into the other runtime's project.
    let ide = ExampleRuntime::new(EXAMPLE).web().start();
    let other = ExampleRuntime::new(EXAMPLE).web().start();
    let ide_before = run_until_the_counter_is_high(&ide);
    let other_before = run_until_the_counter_is_high(&other);
    let ide_program = fs::read(ide.project().join("program.tpi")).expect("the IDE's program.tpi");
    let other_main = fs::read(other.project().join("src/Main.st")).expect("the other src/Main.st");
    edit_to_step_two(ide.project());

    let task = deploy_through_the_ide(&ide, json!({"target": other.web_base()}));

    assert_deployed(&task);
    assert_climbs_by(&other, other_before, 2);
    assert_eq!(
        fs::read(other.project().join("src/Main.st")).expect("the other src/Main.st"),
        other_main,
        "the deployment sends no sources"
    );
    assert_eq!(ide.status().state, "running");
    assert_eq!(
        fs::read(ide.project().join("program.tpi")).expect("the IDE's program.tpi"),
        ide_program,
        "the build for the other runtime leaves the IDE's own program"
    );
    let first = ide.wait_for_snapshot(WAIT, "a later scan", |s| s.scan() > ide_before);
    let second = ide.wait_for_snapshot(WAIT, "a later scan", |s| s.scan() >= first.scan() + 3);
    assert_eq!(
        second.int("%MW0") - first.int("%MW0"),
        second.scan() as i64 - first.scan() as i64,
        "the IDE's own runtime still climbs by one in each scan, never stopped"
    );
}
