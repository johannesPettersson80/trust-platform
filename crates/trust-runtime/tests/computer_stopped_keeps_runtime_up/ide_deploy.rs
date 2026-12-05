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
fn steps() -> [String; 8] {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    [
        format!("The runtime runs on {os}-{arch}, and its program is running."),
        format!("Building the project for {arch}..."),
        "Taking the runtime's deployment hold...".to_string(),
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

/// Asserts that `runtime` gives `next` as its next deployment hold, so that every hold before it
/// has ended, and releases it (specification 34 §11.2).
fn assert_next_hold(runtime: &Runtime, next: &str) {
    let hold = runtime.control_request(json!({"id": 30, "type": "deployment.hold"}));
    assert_eq!(
        result_of(&hold)["hold"],
        json!(next),
        "the task's hold ended at its start"
    );
    let released = runtime
        .control_request(json!({"id": 31, "type": "deployment.release", "params": {"hold": next}}));
    assert_eq!(result_of(&released), &json!({"released": true}));
}

/// Writes the second step into `project`'s `src/Main.st`, as an edit in the IDE saves it.
fn edit_to_step_two(project: &std::path::Path) {
    replace_in(project, "src/Main.st", STEP_ONE, STEP_TWO);
}

/// Replaces `old`, which the file holds, with `new` in `project`'s file `path`, as an edit in the
/// IDE saves it.
fn replace_in(project: &std::path::Path, path: &str, old: &str, new: &str) {
    let file = project.join(path);
    let text = fs::read_to_string(&file).unwrap_or_else(|error| panic!("read {path}: {error}"));
    assert!(text.contains(old), "{path} holds '{old}': {text}");
    fs::write(&file, text.replace(old, new)).unwrap_or_else(|error| panic!("edit {path}: {error}"));
}

/// The title of the page `overview` of the HMI that `runtime` serves.
fn page_title(runtime: &Runtime) -> Value {
    let text = ureq::get(&format!(
        "{}/api/hmi/page?name=overview",
        runtime.web_base()
    ))
    .call()
    .expect("the runtime serves its HMI's page")
    .body_mut()
    .read_to_string()
    .expect("read the page");
    let page: Value = serde_json::from_str(&text).expect("the page is JSON");
    page["page"]["model"]["title"].clone()
}

/// The message of the runtime's binding check for the example's `P1.CounterLatched` in a program
/// that has no such variable (specification 39 §16.4 item 6).
const LATCHED_BROKEN: &str = "\"P1.CounterLatched\" is not a variable of the program";

/// The lines of the task's output that list the two bindings of the example's page to
/// `P1.CounterLatched`, a value on line 30 and a trend's series on line 42.
fn latched_bindings_listed() -> String {
    format!(
        "Bindings of the runtime's HMI that the new program breaks:\n  \
         hmi/pages/overview.toml:30: {LATCHED_BROKEN}\n  \
         hmi/pages/overview.toml:42: {LATCHED_BROKEN}\n"
    )
}

#[test]
fn the_ide_deploys_the_edited_project_to_the_running_runtime_that_serves_it() {
    // Steps 1 to 5 on the runtime that serves the IDE, whose project is the IDE's: while the
    // program runs, the edited project is built, the task takes the runtime's first deployment
    // hold, the program is stopped, the new one installed and started cold under the hold, and
    // the task succeeds once it runs; the start ended the hold, so the next is "2", and the IDE's
    // badge then finds the runtime in sync. Wrong behaviour: the deployment refused because the
    // program runs, as the browser's flow met it, or for the task's own hold; the old program
    // started again; or the runtime left held after the deployment.
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    let before = run_until_the_counter_is_high(&runtime);
    edit_to_step_two(runtime.project());

    let task = deploy_through_the_ide(&runtime, json!({"target": null}));

    assert_deployed(&task);
    assert_eq!(runtime.status().state, "running");
    assert_climbs_by(&runtime, before, 2);
    assert_next_hold(&runtime, "2");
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
    // runtime's `src/Main.st` stays as it was, and it sends the project's HMI, whose edited page
    // title the other runtime then shows (specification 39 §16.3). The task holds the other
    // runtime for the deployment, so that runtime gives its next hold as "2". Wrong behaviour: the
    // other runtime keeping its old program, as the browser's flow left a stopped runtime, the
    // IDE's own runtime stopped or given the program, the IDE's sources written into the other
    // runtime's project, the project's pages left behind, as before G402, or the hold taken on
    // the IDE's own runtime and not on the one deployed to.
    let ide = ExampleRuntime::new(EXAMPLE).web().start();
    let other = ExampleRuntime::new(EXAMPLE).web().start();
    let ide_before = run_until_the_counter_is_high(&ide);
    let other_before = run_until_the_counter_is_high(&other);
    let ide_program = fs::read(ide.project().join("program.tpi")).expect("the IDE's program.tpi");
    let other_main = fs::read(other.project().join("src/Main.st")).expect("the other src/Main.st");
    assert_eq!(page_title(&other), json!("Overview"));
    edit_to_step_two(ide.project());
    replace_in(
        ide.project(),
        "hmi/pages/overview.toml",
        "title = \"Overview\"",
        "title = \"Overview, step two\"",
    );

    let task = deploy_through_the_ide(&ide, json!({"target": other.web_base()}));

    assert_deployed(&task);
    assert_climbs_by(&other, other_before, 2);
    assert_next_hold(&other, "2");
    assert_next_hold(&ide, "1");
    assert_eq!(page_title(&other), json!("Overview, step two"));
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

#[test]
fn a_program_that_breaks_the_other_runtimes_hmi_is_deployed_once_it_is_accepted() {
    // A project without an HMI (no `hmi/screen.toml`) sends none, so the other runtime checks the
    // bindings of its own HMI against the new program before anything is stopped (steps 2 and 3).
    // Its page binds `P1.CounterLatched` on lines 30 and 42, and the edited project renames the
    // variable `Latched`: the task ends with both bindings listed and offers to accept them, while
    // the other runtime keeps running its old program. Started again with
    // `accept_broken_bindings: true`, as Deploy anyway starts it, the task deploys the new program,
    // which runs, and lists the bindings that it accepted. Wrong behaviour: the bindings not named,
    // no offer, so that a browser user has no way on, as before G402; the program stopped before
    // the refusal; or the accepted deployment refused again.
    let ide = ExampleRuntime::new(EXAMPLE).web().start();
    let other = ExampleRuntime::new(EXAMPLE).web().start();
    let other_before = run_until_the_counter_is_high(&other);
    let other_program = fs::read(other.project().join("program.tpi")).expect("the other program");
    fs::remove_file(ide.project().join("hmi/screen.toml")).expect("remove the IDE's HMI");
    replace_in(ide.project(), "src/Main.st", "CounterLatched", "Latched");
    replace_in(
        ide.project(),
        "src/Configuration.st",
        "P1.CounterLatched",
        "P1.Latched",
    );
    edit_to_step_two(ide.project());

    let refused = deploy_through_the_ide(&ide, json!({"target": other.web_base()}));

    let output = refused["output"].as_str().expect("the task's output");
    assert_eq!(refused["success"], json!(false), "{output}");
    assert_eq!(
        refused["accept_broken_bindings_offered"],
        json!(true),
        "{output}"
    );
    assert!(output.contains(&latched_bindings_listed()), "{output}");
    assert!(
        output.contains("nothing was stopped or deployed"),
        "{output}"
    );
    assert!(
        !output.contains("Stopping the runtime's program..."),
        "{output}"
    );
    assert_eq!(
        fs::read(other.project().join("program.tpi")).expect("the other program"),
        other_program,
        "the refused deployment installs nothing"
    );
    let first = other.wait_for_snapshot(WAIT, "a later scan", |s| s.scan() > other_before);
    let second = other.wait_for_snapshot(WAIT, "a later scan", |s| s.scan() >= first.scan() + 3);
    assert_eq!(
        second.int("%MW0") - first.int("%MW0"),
        second.scan() as i64 - first.scan() as i64,
        "the other runtime still runs its old program, which climbs by one in each scan"
    );

    let accepted = deploy_through_the_ide(
        &ide,
        json!({"target": other.web_base(), "accept_broken_bindings": true}),
    );

    assert_deployed(&accepted);
    assert_eq!(accepted["accept_broken_bindings_offered"], json!(false));
    let output = accepted["output"].as_str().expect("the task's output");
    assert!(output.contains(&latched_bindings_listed()), "{output}");
    assert_climbs_by(&other, second.scan(), 2);
}
