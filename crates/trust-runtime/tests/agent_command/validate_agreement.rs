/// The green project's `io.toml` with a second, disabled driver whose parameters the Modbus/TCP
/// driver refuses: the start leaves a disabled driver alone (specification 11).
const IO_WITH_A_DISABLED_DRIVER: &str = r#"[[io.drivers]]
name = "simulated"
params = {}

[[io.drivers]]
name = "modbus-tcp"
enabled = false
params = { address = "not an address" }

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// A configuration whose one resource is `Line1`. The project is built with `runtime.toml` naming
/// `Line1`, since the build refuses another name, and then names `Res` again.
const CONFIGURATION_OF_ANOTHER_RESOURCE: &str = "CONFIGURATION Plant
RESOURCE Line1 ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM P1 WITH MainTask : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The start's error for the green project with [`CONFIGURATION_OF_ANOTHER_RESOURCE`].
const ANOTHER_RESOURCE_ERROR: &str =
    "resource 'Res' of runtime.toml is not the RESOURCE the program declares ('Line1')";

/// Builds `project` with `trust-runtime build`.
fn build_project(project: &Path) {
    let build = trust_runtime_command_with_dev_alias()
        .args(["build", "--project"])
        .arg(project)
        .output()
        .expect("run trust-runtime build");
    assert!(
        build.status.success(),
        "trust-runtime build: {}",
        String::from_utf8_lossy(&build.stderr)
    );
}

/// The answer of the Agent API's `method` for `project`, from a `trust-dev agent serve` of its own.
fn agent_answer(project: &Path, method: &str) -> JsonValue {
    let mut child = trust_dev_command()
        .args(["agent", "serve", "--project"])
        .arg(project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn trust-dev agent serve");
    let mut stdin = child.stdin.take().expect("agent stdin");
    let mut reader = BufReader::new(child.stdout.take().expect("agent stdout"));
    write_request(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "id": 1, "method": method }),
    );
    let answer = read_response(&mut reader);
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    answer
}

/// The Agent API's `runtime.validate` makes the checks of `trust-runtime validate` and answers its
/// report (specification 20 §7, specification 11 "validate"). With a disabled driver whose
/// parameters are wrong, both accept the project and the agent answers exactly the report that
/// `trust-runtime validate --ci` prints; with a configuration that declares another resource than
/// `runtime.toml` names, both refuse it with the start's error. Catches the agent's own copy of
/// the checks, which refused the first project for its disabled driver and accepted the second,
/// which the start refuses (G362), and a report of the agent that parts from the runtime's.
#[test]
fn agent_runtime_validate_answers_what_trust_runtime_validate_reports() {
    let project = copy_fixture("green");
    fs::write(project.join("io.toml"), IO_WITH_A_DISABLED_DRIVER).expect("write io.toml");
    build_project(&project);
    let validate = trust_runtime_command_with_dev_alias()
        .args(["validate", "--ci", "--project"])
        .arg(&project)
        .output()
        .expect("run trust-runtime validate");
    assert!(
        validate.status.success(),
        "trust-runtime validate accepts the project: {}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let mut report: JsonValue =
        serde_json::from_slice(&validate.stdout).expect("trust-runtime validate's report");
    let answer = agent_answer(&project, "runtime.validate");
    let mut answered = answer["result"].clone();
    // The agent resolves the project to its canonical path (specification 20 §7) where the command
    // names it as given: one folder, in another form on macOS (`/private/var`) and on Windows (a
    // verbatim `\\?\` path against a short name).
    let project_of = |report: &mut JsonValue| {
        let named = report
            .as_object_mut()
            .and_then(|fields| fields.remove("project"))
            .and_then(|project| project.as_str().map(PathBuf::from))
            .expect("the report names the project");
        canonicalize_for_assert(&named)
    };
    assert_eq!(
        project_of(&mut answered),
        project_of(&mut report),
        "the agent names the project trust-runtime validate names"
    );
    assert_eq!(
        answered, report,
        "the agent answers trust-runtime validate's report: {answer}"
    );

    fs::write(
        project.join("src").join("config.st"),
        CONFIGURATION_OF_ANOTHER_RESOURCE,
    )
    .expect("write config.st");
    let runtime_toml = project.join("runtime.toml");
    let configured = fs::read_to_string(&runtime_toml).expect("read runtime.toml");
    assert!(configured.contains("name = \"Res\""), "{configured}");
    fs::write(&runtime_toml, configured.replace("name = \"Res\"", "name = \"Line1\""))
        .expect("name Line1 in runtime.toml");
    build_project(&project);
    fs::write(&runtime_toml, configured).expect("name Res in runtime.toml again");
    let refused = trust_runtime_command_with_dev_alias()
        .args(["validate", "--project"])
        .arg(&project)
        .output()
        .expect("run trust-runtime validate");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success() && stderr.contains(ANOTHER_RESOURCE_ERROR),
        "trust-runtime validate refuses the project with the start's error: {stderr}"
    );
    let answer = agent_answer(&project, "runtime.validate");
    let message = answer["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains(ANOTHER_RESOURCE_ERROR),
        "the agent refuses the project with the same error: {answer}"
    );
}
