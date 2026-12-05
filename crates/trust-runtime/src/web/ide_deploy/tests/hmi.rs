//! The HMI in the web IDE's deploy task (specification 11, "Unified Web IDE deploy contract";
//! specification 39 §16.3, §16.4 item 6): the project's HMI goes with its program, and a deployment
//! refused for the bindings of the runtime's HMI that the new program breaks lists them and may run
//! again accepting them.

use super::*;

/// The project's HMI bundle as the task reads it.
fn project_bundle() -> Value {
    json!({
        "format": 1,
        "version": "v1",
        "files": { "hmi/screen.toml": "title = \"Plant\"\n" },
    })
}

/// The binding of the example's page that a program without `P1.CounterLatched` breaks, as the
/// runtime names it (specification 39 §16.4 item 6).
fn broken_binding() -> Value {
    json!({
        "file": "hmi/pages/overview.toml",
        "line": 30,
        "message": "\"P1.CounterLatched\" is not a variable of the program",
    })
}

/// The task's output lines for `heading` and [`broken_binding`].
fn listed(heading: &str) -> [String; 2] {
    [
        heading.to_string(),
        String::from(
            "  hmi/pages/overview.toml:30: \"P1.CounterLatched\" is not a variable of the program",
        ),
    ]
}

/// The heading of the bindings of the runtime's HMI that the new program breaks.
const BROKEN: &str = "Bindings of the runtime's HMI that the new program breaks:";

/// The heading of the problems of the project's HMI with the new program.
const PROBLEMS: &str = "Problems of the project's HMI with the new program:";

/// The runtime's refusal of a program that breaks a binding of its HMI (specification 39 §16.4
/// item 6).
fn breaks_a_binding() -> Value {
    json!({
        "ok": false,
        "error": "the program would break bindings of the active HMI; deploy it with an updated HMI bundle, or accept the broken bindings",
        "broken": [broken_binding()],
    })
}

/// The check (`kind` "check") or the deployment ("deploy") of the built image, started cold, with
/// the members of `extra` after them, in their order.
fn request_with(kind: &str, extra: &Value) -> String {
    let mut body = json!({ "program_tpi_b64": IMAGE_B64, "restart": "cold" });
    for (member, value) in extra.as_object().expect("the members") {
        body[member] = value.clone();
    }
    format!("{kind} {body}")
}

/// The requests of a deployment to a running program that the runtime admits, with `extra` in
/// the check and the deployment, which also names the task's hold.
fn deployed_with(extra: &Value) -> Vec<String> {
    let mut deployed = extra.clone();
    deployed["hold"] = json!(HOLD);
    vec![
        "status".to_string(),
        request_with("check", extra),
        "deployment.hold".to_string(),
        "shutdown".to_string(),
        "status".to_string(),
        request_with("deploy", &deployed),
        "status".to_string(),
    ]
}

/// The lines of `log` after the line `after`.
fn lines_after<'a>(log: &'a [String], after: &str) -> &'a [String] {
    let at = log
        .iter()
        .position(|line| line == after)
        .unwrap_or_else(|| panic!("the output has '{after}': {log:?}"));
    &log[at + 1..]
}

#[test]
fn the_projects_hmi_goes_with_the_program_to_the_check_and_the_deployment() {
    // Steps 2, 3 and 5: a project that has an HMI sends its bundle as `hmi` with the image, to the
    // check before the stop and to the deployment, so that the runtime checks it against the new
    // program and activates both (specification 39 §16.3). Wrong behaviour: the bundle left out,
    // as before G402, so that the project's pages never reached the runtime; or the bundle sent
    // to the deployment alone, so that a bundle that does not fit is refused only after the stop.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped", "running"],
        json!({ "ok": true }),
    );
    let run = run_started(
        &runtime,
        Start {
            hmi: Some(project_bundle()),
            ..Start::default()
        },
    );
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(
        runtime.requests(),
        deployed_with(&json!({ "hmi": project_bundle() }))
    );
    assert_eq!(
        lines_after(&run.log, "Building the project for x86_64...")[0],
        "The project's HMI goes with the program."
    );
}

#[test]
fn a_project_hmi_that_cannot_be_read_ends_the_task_before_anything_is_checked() {
    // Step 2: a bundle that cannot be read ends the task with the reason, and nothing is checked
    // or stopped. Wrong behaviour: the program deployed without the project's HMI, which leaves
    // the runtime's pages bound to a program that has changed, or the program stopped first.
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }));
    let run = run_started(
        &runtime,
        Start {
            hmi_unreadable: Some("the project's HMI cannot be read: the reason"),
            ..Start::default()
        },
    );
    assert_eq!(
        run.outcome,
        Err(String::from("the project's HMI cannot be read: the reason"))
    );
    assert!(!run.acceptable);
    assert_eq!(runtime.requests(), vec!["status".to_string()]);
}

#[test]
fn a_runtime_without_the_check_gets_the_program_without_the_projects_hmi() {
    // Step 3: a runtime of an earlier release answers the check with 404, and it does not check an
    // HMI that comes with a program image against the program (0.44.1 activates it unchecked).
    // The task deploys the program without the project's HMI and says so, and the runtime keeps
    // its own. Wrong behaviour: the project's pages activated on such a runtime unchecked.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped", "running"],
        json!({ "ok": true }),
    )
    .with_check(None);
    let run = run_started(
        &runtime,
        Start {
            hmi: Some(project_bundle()),
            ..Start::default()
        },
    );
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(
        runtime.requests(),
        vec![
            "status".to_string(),
            request_with("check", &json!({ "hmi": project_bundle() })),
            "deployment.hold".to_string(),
            "shutdown".to_string(),
            "status".to_string(),
            deploy_request(),
            "status".to_string(),
        ]
    );
    assert!(
        run.log.contains(&String::from(
            "Such a runtime does not check the project's HMI against the new program, so the \
             program goes without it, and the runtime keeps its HMI."
        )),
        "{:?}",
        run.log
    );
}

#[test]
fn a_refusal_for_the_bindings_that_the_program_breaks_lists_them_and_offers_to_accept_them() {
    // A project without an HMI sends none, and the runtime checks the bindings of its own HMI
    // against the new program. Its refusal for those it breaks ends the task before the stop, with
    // each binding listed as `<file>:<line>: <message>`, and offers to run the task again
    // accepting them. Wrong behaviour: the bindings not named, so that the user cannot tell what
    // breaks; no offer, so that a browser user has no way on; or the program stopped first.
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .with_check(Some(breaks_a_binding()));
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime refused the deployment when it checked it: the program would break \
             bindings of the active HMI; deploy it with an updated HMI bundle, or accept the \
             broken bindings; nothing was stopped or deployed"
        ))
    );
    assert!(run.acceptable);
    assert_eq!(
        runtime.requests(),
        vec!["status".to_string(), check_request()]
    );
    assert_eq!(
        lines_after(&run.log, "Checking the deployment with the runtime..."),
        listed(BROKEN)
    );
}

#[test]
fn a_project_hmi_that_does_not_fit_the_new_program_lists_its_problems_and_offers_nothing() {
    // The runtime refuses a project's bundle that does not fit the new program with its problems.
    // Such a bundle cannot be accepted (specification 39 §16.4 item 6): its pages are repaired in
    // the project, so the task lists the problems and offers nothing. Wrong behaviour: an offer to
    // deploy anyway, which the runtime would refuse again, or the problems not named.
    let refusal = json!({
        "ok": false,
        "error": "the HMI bundle does not fit the new program",
        "problems": [broken_binding()],
    });
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .with_check(Some(refusal));
    let run = run_started(
        &runtime,
        Start {
            hmi: Some(project_bundle()),
            ..Start::default()
        },
    );
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime refused the deployment when it checked it: the HMI bundle does not fit \
             the new program; nothing was stopped or deployed"
        ))
    );
    assert!(!run.acceptable);
    assert_eq!(
        lines_after(&run.log, "Checking the deployment with the runtime..."),
        listed(PROBLEMS)
    );
}

#[test]
fn a_refusal_that_also_names_problems_of_the_projects_hmi_offers_nothing() {
    // Only a refusal for the bindings of the runtime's HMI may be accepted: one that also names
    // problems of the project's HMI, which no acceptance overrides, offers nothing, and both lists
    // are in the output. Wrong behaviour: Deploy Anyway offered for a deployment that the runtime
    // refuses again for its problems.
    let refusal = json!({
        "ok": false,
        "error": "refused",
        "problems": [broken_binding()],
        "broken": [broken_binding()],
    });
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .with_check(Some(refusal));
    let run = run(&runtime, false);
    assert!(run.outcome.is_err());
    assert!(!run.acceptable);
    let [problems, problem] = listed(PROBLEMS);
    let [broken, binding] = listed(BROKEN);
    assert_eq!(
        lines_after(&run.log, "Checking the deployment with the runtime..."),
        [problems, problem, broken, binding]
    );
}

#[test]
fn a_deployment_that_accepts_broken_bindings_says_so_to_the_check_and_the_deployment() {
    // The task run again from Deploy Anyway sends `accept_broken_bindings: true` with the check
    // and the deployment, is deployed, and lists the bindings that it accepted. Wrong behaviour:
    // the flag left out of the check, which then refuses again before the stop, or out of the
    // deployment; or the accepted bindings not named, so that the user cannot tell which values
    // the HMI lost.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped", "running"],
        json!({ "ok": true, "broken": [broken_binding()] }),
    );
    let run = run_started(
        &runtime,
        Start {
            accept_broken_bindings: true,
            ..Start::default()
        },
    );
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(
        runtime.requests(),
        deployed_with(&json!({ "accept_broken_bindings": true }))
    );
    assert_eq!(
        lines_after(&run.log, "Building the project for x86_64...")[0],
        "The deployment accepts the bindings of the runtime's HMI that the new program breaks."
    );
    assert_eq!(
        lines_after(&run.log, "Installing the new program...")[..2],
        listed(BROKEN)
    );
}

#[test]
fn a_deployment_that_brings_the_projects_hmi_accepts_no_bindings() {
    // The project's HMI replaces the runtime's, so a deployment that brings one has no bindings of
    // the runtime's HMI to accept: a task asked to accept them, as when the project gained an HMI
    // after Deploy Anyway was offered, sends the HMI without `accept_broken_bindings`. Wrong
    // behaviour: the task saying that it accepts broken bindings that the runtime never applies
    // to a deployment with its own HMI.
    let runtime = FakeRuntime::new(
        "linux-x86_64",
        &["running", "stopped", "running"],
        json!({ "ok": true }),
    );
    let run = run_started(
        &runtime,
        Start {
            hmi: Some(project_bundle()),
            accept_broken_bindings: true,
            ..Start::default()
        },
    );
    assert_eq!(run.outcome, Ok(()));
    assert_eq!(
        runtime.requests(),
        deployed_with(&json!({ "hmi": project_bundle() }))
    );
    assert!(
        !run.log
            .iter()
            .any(|line| line.contains("accepts the bindings")),
        "{:?}",
        run.log
    );
}

#[test]
fn a_deployment_refused_for_broken_bindings_after_its_check_lists_them_and_offers_them() {
    // Step 5: the runtime's HMI can change between the check and the deployment, as when the HMI
    // Builder deploys pages in between, so the deployment itself can be refused for the bindings
    // that the program breaks. The task lists them, starts the program that ran before again warm
    // and offers to accept them. Wrong behaviour: the plant left stopped, the bindings not named,
    // or no offer.
    let runtime = FakeRuntime::new("linux-x86_64", &["running", "stopped"], breaks_a_binding());
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(String::from(
            "the runtime refused the deployment: the program would break bindings of the active \
             HMI; deploy it with an updated HMI bundle, or accept the broken bindings"
        ))
    );
    assert!(run.acceptable);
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
    let [heading, binding] = listed(BROKEN);
    assert_eq!(
        lines_after(&run.log, "Installing the new program..."),
        [
            heading,
            binding,
            String::from("Starting the program that ran before again (warm)..."),
        ]
    );
}

#[test]
fn a_deployment_that_accepted_broken_bindings_is_never_offered_them_again() {
    // A refusal that names broken bindings although the deployment accepted them offers nothing
    // more, at the check and at the deployment, so that Deploy Anyway cannot loop. Wrong
    // behaviour: the same offer again.
    let refusals = [
        (Some(breaks_a_binding()), json!({ "ok": true })),
        (Some(json!({ "ok": true })), breaks_a_binding()),
    ];
    for (check, deployment) in refusals {
        let runtime =
            FakeRuntime::new("linux-x86_64", &["running", "stopped"], deployment).with_check(check);
        let run = run_started(
            &runtime,
            Start {
                accept_broken_bindings: true,
                ..Start::default()
            },
        );
        assert!(run.outcome.is_err(), "{:?}", run.log);
        assert!(!run.acceptable, "{:?}", run.log);
    }
}

#[test]
fn the_tasks_report_offers_to_accept_broken_bindings_only_after_such_a_refusal() {
    // `GET /api/ide/task` reports `accept_broken_bindings_offered: true` for a deployment that the
    // runtime refused for the bindings that it breaks, and `false` for every other task, a
    // deployment refused for another reason and one that succeeded included. Wrong behaviour:
    // the offer after every failed deployment, so that Deploy Anyway follows a refused signature
    // or a failed build, or after none.
    let store = Arc::new(Mutex::new(HashMap::new()));
    let seq = AtomicU64::new(1);
    let ended = |outcome: Result<(), DeployFailure>| {
        let job = begin_sole_ide_task_job("deploy", &store, &seq).expect("no deployment runs");
        finish_deploy_task(&store, job.job_id, outcome);
        let guard = store.lock().expect("the task store");
        let snapshot = ide_task_to_snapshot(&guard[&job.job_id]);
        (
            snapshot.status,
            snapshot.success,
            snapshot.accept_broken_bindings_offered,
        )
    };
    let refused = |bindings_acceptable| {
        Err(DeployFailure {
            message: String::from("refused"),
            bindings_acceptable,
        })
    };
    let completed = String::from("completed");
    assert_eq!(ended(refused(true)), (completed.clone(), Some(false), true));
    assert_eq!(
        ended(refused(false)),
        (completed.clone(), Some(false), false)
    );
    assert_eq!(ended(Ok(())), (completed, Some(true), false));
}

/// A folder for one test, removed after it.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        loop {
            let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = trust_test_support::unique_temp_path(&format!(
                "trust-ide-deploy-hmi-{}-{next}",
                std::process::id()
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create the project folder: {error}"),
            }
        }
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
        std::fs::write(path, text).expect("write the file");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_project_has_an_hmi_when_it_has_hmi_screen_toml_and_sends_all_of_hmi() {
    // Step 2: a project has an HMI when it has `hmi/screen.toml` (specification 39 §11.1 item 1),
    // and its bundle is the one document of §16.4 item 1: format 1, every file under `hmi/`, and
    // the version, the SHA-256 of the files in path order, each written as its path, a zero byte,
    // its contents and a zero byte. Wrong behaviour: the pages of a project without a screen sent,
    // which would replace the runtime's HMI with a bundle that shows nothing; or a page left out.
    let project = Folder::new();
    project.write("hmi/pages/overview.toml", "format = 1\n");
    assert_eq!(project_hmi(&project.0), Ok(None));

    project.write("hmi/screen.toml", "title = \"Plant\"\n");
    let files = [
        ("hmi/pages/overview.toml", "format = 1\n"),
        ("hmi/screen.toml", "title = \"Plant\"\n"),
    ];
    let mut version = sha2::Sha256::new();
    for (path, text) in files {
        version.update(path.as_bytes());
        version.update([0]);
        version.update(text.as_bytes());
        version.update([0]);
    }
    assert_eq!(
        project_hmi(&project.0),
        Ok(Some(json!({
            "format": 1,
            "version": hex::encode(version.finalize()),
            "files": {
                "hmi/pages/overview.toml": "format = 1\n",
                "hmi/screen.toml": "title = \"Plant\"\n",
            },
        })))
    );
}

#[test]
fn a_project_hmi_that_cannot_be_read_names_why() {
    // Step 2: a bundle that cannot be read ends the task with the reason. The bundle reader takes
    // at most 64 MiB, so a file one byte over makes this project's bundle unreadable. Wrong
    // behaviour: the bundle taken as no HMI, so that the program goes without it, or a panic.
    let project = Folder::new();
    project.write("hmi/screen.toml", "title = \"Plant\"\n");
    let large = std::fs::File::create(project.0.join("hmi/large.bin")).expect("create the file");
    large.set_len(64 * 1024 * 1024 + 1).expect("size the file");
    drop(large);
    let error = project_hmi(&project.0).expect_err("the bundle cannot be read");
    assert!(
        error.starts_with("the project's HMI cannot be read: "),
        "{error}"
    );
}
