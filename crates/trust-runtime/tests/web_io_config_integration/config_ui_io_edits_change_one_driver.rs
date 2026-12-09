//! Specification 11, I/O configuration routes: `POST /api/config-ui/io/edit` changes parameters of
//! one driver of a runtime's `io.toml` in place, at the revision that its caller read, as the
//! standalone IDE's Hardware canvas saves a module's field. Until checklist G524 (9 December 2026)
//! the canvas saved the whole configuration rebuilt from its modules, which kept one driver of each
//! name and dropped the comments.

use super::config_ui_io_saves_name_the_revision::{read, revision_of, serve_runtime_a};
use super::web_io_config_integration_part_21::{create_runtime_project, runtime_toml};
use super::*;

/// Two Modbus/TCP couplers of one name, with comments.
const TWO_COUPLERS: &str = r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1

# The capping station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2
"#;

/// The status and JSON answer of an edit of `body` through the configuration route.
fn edit(base: &str, body: Value) -> (u16, Value) {
    let mut response = ureq::post(&format!("{base}/api/config-ui/io/edit"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .expect("edit io.toml");
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().expect("answer");
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// An edit of runtime-a's second coupler at the revision that a read gave changes that one value
/// of that runtime's `io.toml`, and gives the revision that it wrote; one at a stale revision is a
/// conflict and writes nothing. Wrong behaviour caught: the route missing, an edit of the first
/// driver of the name, a write that rebuilds the file, and an edit over a change that its caller
/// never read.
#[test]
fn an_edit_through_the_configuration_route_changes_one_parameter_in_place() {
    let (base, project) = serve_runtime_a("config-ui-io-edit", Some(TWO_COUPLERS));
    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");
    let set = json!({ "set": { "driver": 1, "name": "modbus-tcp", "params": { "unit_id": 5 } } });

    let (status, answer) = edit(
        &base,
        json!({ "runtime_id": "runtime-a", "expected_revision": revision_of("an older text"), "edit": set }),
    );
    assert_eq!(status, 409, "{answer}");
    let io_toml = || std::fs::read_to_string(project.join("io.toml")).expect("io.toml");
    assert_eq!(io_toml(), TWO_COUPLERS);

    let (status, answer) = edit(&base, json!({ "runtime_id": "runtime-a", "edit": set }));
    assert_eq!(status, 400, "{answer}");
    assert_eq!(io_toml(), TWO_COUPLERS);

    let (status, answer) = edit(
        &base,
        json!({ "runtime_id": "runtime-a", "expected_revision": read["revision"], "edit": set }),
    );
    assert_eq!(status, 200, "{answer}");
    let written = io_toml();
    assert_eq!(written, TWO_COUPLERS.replace("unit_id = 2", "unit_id = 5"));
    assert_eq!(answer["revision"], json!(revision_of(&written)));
    assert_eq!(answer["runtime_id"], json!("runtime-a"));
    // The configuration that a read now gives, which the canvas holds in place of what it read.
    let (_, read) = super::config_ui_io_saves_name_the_revision::read(&base);
    assert_eq!(answer["config"], read["config"]);
    assert_eq!(
        answer["config"]["drivers"][1]["params"]["unit_id"],
        json!(5)
    );
}

/// In a workspace of two runtimes, an edit that names runtime-b changes runtime-b's `io.toml`, and
/// runtime-a's stays as it is, as does the workspace's folder. Wrong behaviour caught: an edit of the
/// workspace's own folder, or of another runtime than the one that the edit names.
#[test]
fn an_edit_changes_the_io_toml_of_the_runtime_that_it_names() {
    let workspace = make_project("config-ui-io-edit-two-runtimes");
    for (runtime, host_group) in [
        ("runtime-a", "cell-a-edge-ipc"),
        ("runtime-b", "cell-b-edge-ipc"),
    ] {
        create_runtime_project(
            &workspace,
            runtime,
            &runtime_toml(runtime, host_group, ""),
            TWO_COUPLERS,
        );
    }
    let base = start_test_server_config_ui(
        control_state_named(source_fixture(), "runtime-a"),
        workspace.clone(),
    );

    let (status, answer) = edit(
        &base,
        json!({
            "runtime_id": "runtime-b",
            "expected_revision": revision_of(TWO_COUPLERS),
            "edit": { "set": { "driver": 1, "name": "modbus-tcp", "params": { "unit_id": 5 } } },
        }),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["runtime_id"], json!("runtime-b"));
    let io_toml = |runtime: &str| {
        std::fs::read_to_string(workspace.join(runtime).join("io.toml")).expect("io.toml")
    };
    assert_eq!(
        io_toml("runtime-b"),
        TWO_COUPLERS.replace("unit_id = 2", "unit_id = 5")
    );
    assert_eq!(io_toml("runtime-a"), TWO_COUPLERS);
    assert!(!workspace.join("io.toml").exists());
}

/// An edit of a runtime without `io.toml` starts from what this route's read gives, which lists no
/// driver, so there is no driver to edit. Wrong behaviour caught: an edit that starts from the
/// host's own I/O configuration, which the canvas never showed, and writes it as the runtime's.
#[test]
fn without_an_io_toml_the_configuration_routes_edit_has_no_driver_to_edit() {
    let (base, project) = serve_runtime_a("config-ui-io-edit-no-file", None);
    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");

    let (status, answer) = edit(
        &base,
        json!({
            "runtime_id": "runtime-a",
            "expected_revision": read["revision"],
            "edit": { "set": { "driver": 0, "name": "loopback", "params": { "scan_ms": 10 } } },
        }),
    );
    assert_eq!(status, 400, "{answer}");
    assert_eq!(answer["error_code"], json!("io_write_failed"));
    assert_eq!(
        answer["message"],
        json!("invalid config 'io.toml has no driver 0: read the I/O configuration again'")
    );
    assert!(!project.join("io.toml").exists());
}

/// A standalone IDE that serves with token authentication and a token of `role`, whose runtime-a
/// has two couplers.
fn served_with_token(name: &str, role: AccessRole) -> (String, std::path::PathBuf, String) {
    let project = make_project(name);
    std::fs::write(
        project.join("runtime.toml"),
        super::web_io_config_integration_part_21::runtime_toml("runtime-a", "test", ""),
    )
    .expect("write runtime.toml");
    std::fs::write(project.join("io.toml"), TWO_COUPLERS).expect("write io.toml");
    let (pairing, token) = create_pairing_token(project.join("pairings.json"), role);
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Token,
        tls: false,
        hmi: Default::default(),
    };
    let server = trust_runtime::web::start_web_server_with_mode(
        &config,
        control_state_named(source_fixture(), "runtime-a"),
        Some(Arc::new(DiscoveryState::new())),
        Some(pairing),
        Some(project.clone()),
        None,
        trust_runtime::web::WebServerMode::StandaloneIde,
    )
    .expect("start the standalone IDE");
    let base = format!("http://{}", server.listen);
    wait_for_server(&base);
    (base, project, token)
}

/// The status of an edit of runtime-a's second coupler through the configuration route with
/// `token`, at the revision of the two couplers.
fn edit_with_token(base: &str, token: Option<&str>) -> u16 {
    let request = ureq::post(&format!("{base}/api/config-ui/io/edit"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("Content-Type", "application/json");
    let request = match token {
        Some(token) => request.header("X-Trust-Token", token),
        None => request,
    };
    let body = json!({
        "runtime_id": "runtime-a",
        "expected_revision": revision_of(TWO_COUPLERS),
        "edit": { "set": { "driver": 1, "name": "modbus-tcp", "params": { "unit_id": 5 } } },
    });
    request
        .send(body.to_string())
        .expect("edit io.toml")
        .status()
        .as_u16()
}

/// An edit through the configuration route needs the web authentication of an Engineer, as the
/// route's save of the whole configuration does. Wrong behaviour caught: an edit taken without a
/// token or from a Viewer, who may read the configuration but not change it.
#[test]
fn an_edit_through_the_configuration_route_needs_an_engineer() {
    let (base, project, viewer) = served_with_token("config-ui-io-edit-viewer", AccessRole::Viewer);
    assert_eq!(edit_with_token(&base, None), 401);
    assert_eq!(edit_with_token(&base, Some(viewer.as_str())), 403);
    let io_toml = std::fs::read_to_string(project.join("io.toml")).expect("io.toml");
    assert_eq!(io_toml, TWO_COUPLERS);

    let (base, project, engineer) =
        served_with_token("config-ui-io-edit-engineer", AccessRole::Engineer);
    assert_eq!(edit_with_token(&base, Some(engineer.as_str())), 200);
    let io_toml = std::fs::read_to_string(project.join("io.toml")).expect("io.toml");
    assert_eq!(io_toml, TWO_COUPLERS.replace("unit_id = 2", "unit_id = 5"));
}

/// Specification 11, I/O configuration routes (checklist G524b): the standalone IDE's canvas adds a
/// module as an edit of the runtime's `io.toml`: an add writes a third coupler after the last and
/// names its place, 2, and the palette's OPC UA module, which names no I/O driver, is refused with
/// that reason and writes nothing. Wrong behaviour caught: the configuration route refusing the
/// edit kind, an add that rewrites the file, and an `opcua` driver written that every later save
/// refuses.
#[test]
fn an_add_through_the_configuration_route_writes_the_driver_after_the_last() {
    let (base, project) = serve_runtime_a("config-ui-io-add", Some(TWO_COUPLERS));
    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");
    let io_toml = || std::fs::read_to_string(project.join("io.toml")).expect("io.toml");

    let (status, answer) = edit(
        &base,
        json!({
            "runtime_id": "runtime-a",
            "expected_revision": read["revision"],
            "edit": { "add": { "name": "opcua" } },
        }),
    );
    assert_eq!(status, 400, "{answer}");
    assert!(
        answer.to_string().contains("`opcua` is not an I/O driver"),
        "{answer}"
    );
    assert_eq!(io_toml(), TWO_COUPLERS);

    let (status, answer) = edit(
        &base,
        json!({
            "runtime_id": "runtime-a",
            "expected_revision": read["revision"],
            "edit": { "add": { "name": "modbus-tcp" } },
        }),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["driver"], json!(2));
    let written = io_toml();
    assert!(written.starts_with(TWO_COUPLERS), "{written}");
    assert_eq!(answer["revision"], json!(revision_of(&written)));
    assert_eq!(answer["config"]["drivers"][2]["name"], json!("modbus-tcp"));
}
