// The bindings of the served HMI and an online change through the control protocol (specification
// 39 §16.4 item 6; specification 34, "Online change as a request"). A real scan runs the program
// whose `Main.Level` the served HMI shows. An online change to a program without it is refused
// before it is queued, unless the request accepts the broken bindings; the change then runs, and
// its reply and its audit record list them.

/// The running program: `Main.Level`, which the served HMI shows. `marker` is a constant, which an
/// online change takes from the new program (specification 11 §6.7.1), so its value tells whether
/// the change ran.
const RELOAD_HMI_RUNNING: &str = r#"
VAR_GLOBAL CONSTANT
    marker : DINT := DINT#1;
END_VAR

PROGRAM Main
VAR
    Level : REAL;
END_VAR
END_PROGRAM
"#;

/// The changed program: `Level` renamed `Height`, so the HMI's value of `Main.Level` breaks.
const RELOAD_HMI_RENAMED: &str = r#"
VAR_GLOBAL CONSTANT
    marker : DINT := DINT#2;
END_VAR

PROGRAM Main
VAR
    Height : REAL;
END_VAR
END_PROGRAM
"#;

/// The binding that the renamed program breaks, as the replies list it: the overview's value, on
/// line 11 of its page.
fn reload_hmi_broken() -> serde_json::Value {
    json!([{
        "file": "hmi/pages/overview.toml",
        "line": 11,
        "message": "\"Main.Level\" is not a variable of the program",
    }])
}

/// Serves, in the runtime of `state`, an HMI whose overview shows `Main.Level` on line 11 of its
/// page, as the web server does when it starts to serve the HMI.
fn reload_hmi_serve(state: &ControlState) {
    let root = trust_test_support::unique_temp_path("trust-control-reload-hmi");
    std::fs::create_dir_all(&root).expect("a project folder");
    let screen = b"format = 1\nsize = [1280, 720]\ntheme = \"dark\"\nsymbols = \"flat\"\n";
    let overview = b"format = 1\ntitle = \"Overview\"\n\n[[object]]\nid = \"level\"\ntype = \"value\"\nat = [0, 0]\nsize = [160, 48]\n\n[object.bind]\nvalue = \"Main.Level\"\n";
    crate::hmi::bundle::HmiBundle {
        files: [
            ("hmi/screen.toml".to_string(), screen.to_vec()),
            ("hmi/pages/overview.toml".to_string(), overview.to_vec()),
        ]
        .into_iter()
        .collect(),
    }
    .write(&root)
    .expect("the active bundle");
    crate::hmi::program_change::serve(
        &state.resource.hmi_exchange(),
        Arc::new(crate::hmi::bundle::store::BundleStore::new(root)),
        Arc::new(crate::hmi::access::config::HmiAccessConfig::default()),
    );
}

/// Worked by hand: the served HMI shows `Main.Level`, which the running program has and the renamed
/// one lacks. The online change is refused with `hmi_bindings_broken`, which names the binding by
/// file, line and message and lists it, and the program that runs keeps `marker` 1. Bytes that are
/// no program image (`eA==`, the one byte `x`) break no binding and reach the scan, which refuses
/// them with its own reason (specification 11 §6.7.1). With `accept_broken_bindings`, the change
/// runs (`marker` 2), its reply lists the binding beside `reloaded`, and its audit record lists it
/// as accepted, where the refused requests' records list none. Catches an online change that is
/// queued unchecked, so that the HMI shows the binding as "not in running program" only after the
/// change (until 6 December 2026, checklist G408), a check that runs after the change is queued, a
/// check that hides the scan's reason for an unreadable image, an acceptance that is ignored, and a
/// reply or audit record that hides what broke.
#[test]
fn an_online_change_that_breaks_the_served_hmi_is_refused_unless_it_is_accepted() {
    use base64::Engine as _;
    let harness = crate::harness::TestHarness::from_source(RELOAD_HMI_RUNNING)
        .expect("compile the running program");
    let renamed =
        base64::engine::general_purpose::STANDARD.encode(program_image(RELOAD_HMI_RENAMED));
    let (mut state, handle) = concurrent_control_state(RELOAD_HMI_RUNNING, harness, None);
    let (audit_tx, audit) = std::sync::mpsc::channel();
    state.audit_tx = Some(audit_tx);
    reload_hmi_serve(&state);
    concurrent_wait_until("the scan runs", || {
        state.resource.state() == crate::scheduler::ResourceState::Running
    });

    let refused = handle_request_value(
        json!({"id": 1, "type": "bytecode.reload", "params": {"bytes": renamed}}),
        &state,
        None,
    );
    assert!(!refused.ok, "{refused:?}");
    assert_eq!(
        refused.error.as_deref(),
        Some(
            "the online change would break bindings of the active HMI: hmi/pages/overview.toml:11: \
             \"Main.Level\" is not a variable of the program; accept the broken bindings to change \
             the program, then deploy the HMI updated for it"
        )
    );
    assert_eq!(refused.error_code.as_deref(), Some("hmi_bindings_broken"));
    assert_eq!(
        refused.result,
        Some(json!({ "broken": reload_hmi_broken() }))
    );
    assert_eq!(
        reload_withdrawal_marker(&state),
        crate::value::Value::DInt(1),
        "a refused change is never queued"
    );

    let unreadable = handle_request_value(
        json!({"id": 2, "type": "bytecode.reload", "params": {"bytes": "eA=="}}),
        &state,
        None,
    );
    assert!(!unreadable.ok, "{unreadable:?}");
    assert_eq!(unreadable.error_code, None);
    assert!(
        unreadable
            .error
            .as_deref()
            .is_some_and(|error| error.starts_with("invalid project folder '")),
        "the scan refuses an image that it cannot read with its own reason: {unreadable:?}"
    );

    let accepted = handle_request_value(
        json!({"id": 3, "type": "bytecode.reload", "params": {"bytes": renamed, "accept_broken_bindings": true}}),
        &state,
        None,
    );
    assert!(accepted.ok, "{accepted:?}");
    assert_eq!(
        accepted.result,
        Some(json!({ "status": "reloaded", "broken": reload_hmi_broken() }))
    );
    assert_eq!(
        reload_withdrawal_marker(&state),
        crate::value::Value::DInt(2),
        "the accepted change runs"
    );

    let records: Vec<ControlAuditEvent> = audit.try_iter().collect();
    let reloads: Vec<(bool, Option<serde_json::Value>)> = records
        .iter()
        .filter(|record| record.request_type == "bytecode.reload")
        .map(|record| (record.ok, record.details.clone()))
        .collect();
    assert_eq!(
        reloads,
        vec![
            (false, None),
            (false, None),
            (
                true,
                Some(json!({ "accepted_broken_bindings": reload_hmi_broken() }))
            ),
        ]
    );
    concurrent_stop_and_join(handle);
}
