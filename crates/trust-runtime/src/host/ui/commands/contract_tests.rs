use super::*;
use std::io::{BufRead, Write};

use super::super::tests::render_snapshot;
use super::control_config::{
    config_set, is_bool_value, parse_bool_value, parse_toml_value, runtime_toml_with_setting,
    set_simple_response, update_runtime_toml,
};
use super::io_nav::{handle_io_command, open_io_select};
use super::settings::{apply_setting, settings_menu_lines};

use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

fn state() -> UiState {
    UiState::new(
        vec![
            PanelKind::Cycle,
            PanelKind::Io,
            PanelKind::Status,
            PanelKind::Events,
        ],
        false,
        None,
    )
}

fn io_state() -> UiState {
    let mut state = state();
    state.data.io = vec![
        IoEntry {
            name: "Input".to_string(),
            address: "IX0.0".to_string(),
            value: "false".to_string(),
            direction: "IN".to_string(),
        },
        IoEntry {
            name: "OutputBool".to_string(),
            address: "QX0.0".to_string(),
            value: "Bool(false)".to_string(),
            direction: "OUT".to_string(),
        },
        IoEntry {
            name: "OutputWord".to_string(),
            address: "QW2".to_string(),
            value: "17".to_string(),
            direction: "out".to_string(),
        },
    ];
    state
}

fn output_text(state: &UiState) -> String {
    state
        .prompt
        .output
        .iter()
        .flat_map(|line| line.segments.iter().map(|(text, _)| text.as_str()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn scripted_client(
    responses: Vec<serde_json::Value>,
) -> (
    ControlClient,
    Arc<Mutex<Vec<serde_json::Value>>>,
    JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind command control server");
    let address = listener.local_addr().expect("read command server address");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&requests);
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept command client");
        let reader_stream = stream.try_clone().expect("clone command stream");
        let mut reader = io::BufReader::new(reader_stream);
        let mut writer = stream;
        let mut response_index = 0usize;
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let request =
                serde_json::from_str::<serde_json::Value>(&line).expect("decode command request");
            let id = request["id"].clone();
            captured.lock().expect("lock request log").push(request);
            let mut response = responses
                .get(response_index)
                .cloned()
                .unwrap_or_else(|| json!({"ok": true, "result": {}}));
            response_index += 1;
            // A runtime answers with its request's id (spec 11, section 6.8.1).
            response["id"] = id;
            writer
                .write_all(format!("{response}\n").as_bytes())
                .and_then(|_| writer.flush())
                .expect("write command response");
        }
    });
    let client = ControlClient::connect(ControlEndpoint::Tcp(address), None)
        .expect("connect command client");
    (client, requests, server)
}

fn finish_client(client: ControlClient, server: JoinHandle<()>) {
    drop(client);
    server.join().expect("join command control server");
}

#[test]
fn boolean_setting_aliases_are_trimmed_case_insensitive_and_closed() {
    for source in ["true", " TRUE ", "1", "yes", "On", "enable", "ENABLED"] {
        assert_eq!(parse_bool_value(source), Some(true), "source={source:?}");
    }
    for source in ["false", " FALSE ", "0", "no", "Off", "disable", "DISABLED"] {
        assert_eq!(parse_bool_value(source), Some(false), "source={source:?}");
    }
    for source in ["", "2", "truthy", "enabled later"] {
        assert_eq!(parse_bool_value(source), None, "source={source:?}");
    }
}

#[test]
fn toml_scalar_parser_preserves_boolean_integer_and_trimmed_string_types() {
    assert_eq!(parse_toml_value(" TRUE "), toml::Value::Boolean(true));
    assert_eq!(parse_toml_value("false"), toml::Value::Boolean(false));
    assert_eq!(parse_toml_value(" -42 "), toml::Value::Integer(-42));
    assert_eq!(
        parse_toml_value("  debug  "),
        toml::Value::String("debug".to_string())
    );
    assert_eq!(
        parse_toml_value("1.5"),
        toml::Value::String("1.5".to_string())
    );
}

/// The console writes a setting that it changed at its key of `runtime.toml` and keeps the rest of
/// the file as it is written (specification 11, the `trust-runtime ui` console): the lines that the
/// descriptions give the examples, the user's comments, the comment after the replaced value and
/// the blank lines. Wrong behaviour caught: the file written again from its values, which dropped
/// every comment, as the console did until G587 C2, or a whole number written as text.
#[test]
fn a_console_setting_is_written_at_its_key_and_every_comment_stays() {
    let text = "## runtime.toml: the runtime's settings. Reference: https://example.invalid/\n\
                ## The resource this runtime runs.\n\
                [resource]\n\
                name = \"MainRes\" # the cell's resource\n\
                cycle_interval_ms = 10\n\
                \n\
                # Logging, as the line's other runtimes log.\n\
                [runtime.log]\n\
                level = \"info\"\n";
    assert_eq!(
        runtime_toml_with_setting(text, "resource.cycle_interval_ms", "20").expect("written"),
        text.replace("cycle_interval_ms = 10", "cycle_interval_ms = 20")
    );
    assert_eq!(
        runtime_toml_with_setting(text, "resource.name", " Line2 ").expect("written"),
        text.replace("\"MainRes\"", "\"Line2\"")
    );
}

/// The console persists a setting into a project's real `runtime.toml`, the room_heating
/// example's, which the runtime loads: the file gets the new value at its key and stays as it is
/// written otherwise. Wrong behaviour caught: the file read as one TOML value, which fails at its
/// first line, so that the menu answered "Failed to persist setting" for every setting and the
/// runtime lost the change at its next start, as the console did until G587 C2.
#[test]
fn a_console_setting_is_persisted_into_the_projects_runtime_toml() {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/room_heating/runtime.toml");
    let text = std::fs::read_to_string(example).expect("the example's runtime.toml");
    assert!(text.contains("\ncycle_interval_ms = 10\n"), "{text}");
    let root = trust_test_support::unique_temp_path("console-persists-a-setting");
    std::fs::create_dir_all(&root).expect("a project folder");
    std::fs::write(root.join("runtime.toml"), &text).expect("the project's runtime.toml");

    update_runtime_toml(&root, "resource.cycle_interval_ms", "20").expect("persisted");

    assert_eq!(
        std::fs::read_to_string(root.join("runtime.toml")).expect("read runtime.toml"),
        text.replace("\ncycle_interval_ms = 10\n", "\ncycle_interval_ms = 20\n")
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A setting whose table the file lacks creates the table, and the other keys stay. Wrong
/// behaviour caught: a missing table refused, a sibling key lost, or a Boolean written as text.
#[test]
fn nested_toml_update_creates_tables_and_preserves_siblings() {
    let text = "title = \"line-a\"\n[runtime]\nkeep = 7\n";
    let written = runtime_toml_with_setting(text, "runtime.web.auth", "token").expect("written");
    let written = runtime_toml_with_setting(&written, "runtime.enabled", "true").expect("written");
    let document: toml::Value = toml::from_str(&written).expect("parse TOML");

    assert_eq!(document["title"].as_str(), Some("line-a"));
    assert_eq!(document["runtime"]["keep"].as_integer(), Some(7));
    assert_eq!(document["runtime"]["web"]["auth"].as_str(), Some("token"));
    assert_eq!(document["runtime"]["enabled"].as_bool(), Some(true));
}

/// A setting whose path passes through a value is refused, and a name without a table too. Wrong
/// behaviour caught: the value replaced by a table, or a key written outside every table.
#[test]
fn nested_toml_update_rejects_traversing_a_scalar() {
    let text = "runtime = \"not-a-table\"\n";
    let error = runtime_toml_with_setting(text, "runtime.web.auth", "token")
        .expect_err("scalar traversal must fail");
    assert!(error.to_string().contains("holds no table"), "{error}");
    let error =
        runtime_toml_with_setting(text, "name", "Line2").expect_err("a key without a table");
    assert!(error.to_string().contains("invalid toml path"), "{error}");
}

#[test]
fn boolean_io_detection_accepts_only_canonical_boolean_renderings() {
    for source in ["true", " FALSE ", "Bool(true)", "Bool(false)"] {
        assert!(is_bool_value(source), "source={source:?}");
    }
    for source in ["", "1", "not Bool(true)", "MyBool(false)", "Boolish(true)"] {
        assert!(!is_bool_value(source), "source={source:?}");
    }
}

#[test]
fn simple_response_distinguishes_success_protocol_error_and_transport_error() {
    let mut state = state();
    set_simple_response(
        &mut state,
        Ok(json!({"ok": true, "result": {}})),
        "accepted",
    );
    assert_eq!(output_text(&state), "accepted");

    set_simple_response(
        &mut state,
        Ok(json!({"ok": false, "error": "denied"})),
        "must not appear",
    );
    assert_eq!(output_text(&state), "denied");

    set_simple_response(
        &mut state,
        Err(anyhow::anyhow!("connection closed")),
        "must not appear",
    );
    assert!(output_text(&state).contains("connection closed"));
}

#[test]
fn config_set_preserves_error_and_restart_required_truth() {
    let (mut client, requests, server) = scripted_client(vec![
        json!({"ok": false, "error": "read only"}),
        json!({"ok": true, "result": {"restart_required": ["control.mode"]}}),
    ]);
    let denied = config_set(&mut client, json!({"control.mode": "rw"}));
    assert!(!denied.ok);
    assert!(!denied.restart_required);
    assert_eq!(denied.error.as_deref(), Some("read only"));

    let accepted = config_set(&mut client, json!({"control.mode": "rw"}));
    assert!(accepted.ok);
    assert!(accepted.restart_required);
    assert_eq!(accepted.error, None);
    assert_eq!(requests.lock().expect("lock request log").len(), 2);
    finish_client(client, server);
}

#[test]
fn settings_navigation_wraps_over_all_entries() {
    let mut state = state();
    state.settings_index = 0;
    move_settings_selection(&mut state, -1);
    assert_eq!(state.settings_index, 8);
    move_settings_selection(&mut state, 1);
    assert_eq!(state.settings_index, 0);
    assert_eq!(settings_menu_lines(&state, 0).len(), 11);
}

#[test]
fn settings_selection_is_one_based_and_invalid_choice_retains_mode() {
    let (mut client, _, server) = scripted_client(Vec::new());
    let mut state = state();
    state.prompt.mode = PromptMode::SettingsSelect;
    assert!(!handle_settings_select("999", &mut client, &mut state)
        .expect("reject invalid setting selection"));
    assert_eq!(state.prompt.mode, PromptMode::SettingsSelect);
    assert!(output_text(&state).contains("Invalid choice."));

    assert!(!handle_settings_select("1", &mut client, &mut state).expect("select first setting"));
    assert_eq!(
        state.prompt.mode,
        PromptMode::SettingsValue(SettingKey::PlcName)
    );
    assert!(state.prompt.active);
    finish_client(client, server);
}

#[test]
fn project_owned_settings_fail_without_project_path() {
    let (mut client, requests, server) = scripted_client(Vec::new());
    let mut state = state();
    let name = apply_setting(SettingKey::PlcName, "line-a", &mut client, &mut state)
        .expect("apply PLC name");
    assert!(!name.ok);
    assert!(!name.restart_required);
    assert!(name.message.contains("Project path required"));

    let cycle = apply_setting(SettingKey::CycleInterval, "20", &mut client, &mut state)
        .expect("apply cycle interval");
    assert!(!cycle.ok);
    assert!(!cycle.restart_required);
    assert!(cycle.message.contains("Project path required"));
    assert!(requests.lock().expect("lock request log").is_empty());
    finish_client(client, server);
}

#[test]
fn invalid_boolean_setting_fails_before_control_request() {
    let (mut client, requests, server) = scripted_client(Vec::new());
    let mut state = state();
    for key in [SettingKey::DiscoveryEnabled, SettingKey::MeshEnabled] {
        let result = apply_setting(key, "sometimes", &mut client, &mut state)
            .expect("reject invalid Boolean");
        assert!(!result.ok);
        assert!(!result.restart_required);
        assert_eq!(result.message, "Use true/false.");
    }
    assert!(requests.lock().expect("lock request log").is_empty());
    finish_client(client, server);
}

#[test]
fn live_setting_does_not_report_saved_after_control_rejection() {
    let (mut client, requests, server) =
        scripted_client(vec![json!({"ok": false, "error": "policy denied"})]);
    let mut state = state();
    let result = apply_setting(SettingKey::LogLevel, "debug", &mut client, &mut state)
        .expect("apply live log level");
    assert!(!result.ok);
    assert!(!result.restart_required);
    assert!(result.message.contains("policy denied"));
    assert_eq!(requests.lock().expect("lock request log").len(), 1);
    finish_client(client, server);
}

#[test]
fn restart_setting_does_not_open_restart_path_after_control_rejection() {
    let (mut client, _, server) = scripted_client(vec![json!({"ok": false, "error": "read only"})]);
    let mut state = state();
    let result = apply_setting(SettingKey::ControlMode, "rw", &mut client, &mut state)
        .expect("apply control mode");
    assert!(!result.ok);
    assert!(!result.restart_required);
    assert!(result.message.contains("read only"));
    finish_client(client, server);
}

#[test]
fn watch_command_requires_name_and_duplicate_watch_is_idempotent() {
    let (mut client, _, server) = scripted_client(Vec::new());
    let mut state = state();
    execute_command("/watch", &mut client, &mut state).expect("missing watch name");
    assert!(output_text(&state).contains("Usage: /watch <name>"));

    execute_command("/watch MAIN.count", &mut client, &mut state).expect("add watch");
    execute_command("/watch MAIN.count", &mut client, &mut state).expect("repeat watch");
    assert_eq!(state.watch_list, ["MAIN.count"]);
    execute_command("/unwatch all", &mut client, &mut state).expect("clear watches");
    assert!(state.watch_list.is_empty());
    assert!(state.watch_values.is_empty());
    finish_client(client, server);
}

#[test]
fn beginner_mode_blocks_non_beginner_command_before_mutation() {
    let (mut client, requests, server) = scripted_client(Vec::new());
    let mut state = state();
    state.beginner_mode = true;
    state
        .alerts
        .push_back(PromptLine::plain("retain", Style::default().fg(COLOR_INFO)));
    execute_command("/clear", &mut client, &mut state).expect("block advanced clear");
    assert_eq!(state.alerts.len(), 1);
    assert!(output_text(&state).contains("Beginner mode"));
    assert!(requests.lock().expect("lock request log").is_empty());
    finish_client(client, server);
}

#[test]
fn io_selection_filters_mutating_actions_to_outputs_and_wraps() {
    let mut state = io_state();
    open_io_select(IoActionKind::Set, &mut state);
    assert_eq!(state.prompt.mode, PromptMode::IoSelect(IoActionKind::Set));
    let text = output_text(&state);
    assert!(!text.contains("IX0.0"));
    assert!(text.contains("QX0.0"));
    assert!(text.contains("QW2"));

    state.io_index = 0;
    move_io_selection(&mut state, IoActionKind::Set, -1);
    assert_eq!(state.io_index, 1);
    move_io_selection(&mut state, IoActionKind::Set, 1);
    assert_eq!(state.io_index, 0);

    open_io_select(IoActionKind::Read, &mut state);
    assert!(output_text(&state).contains("IX0.0"));
}

#[test]
fn io_selection_zero_and_out_of_range_are_explicit_errors() {
    let (mut client, _, server) = scripted_client(Vec::new());
    let mut state = io_state();
    open_io_select(IoActionKind::Set, &mut state);
    handle_io_select("0", IoActionKind::Set, &mut client, &mut state)
        .expect("reject zero selection");
    assert_eq!(state.prompt.mode, PromptMode::IoSelect(IoActionKind::Set));
    assert!(output_text(&state).contains("Invalid choice."));

    handle_io_select("3", IoActionKind::Set, &mut client, &mut state)
        .expect("reject out-of-range selection");
    assert_eq!(state.prompt.mode, PromptMode::IoSelect(IoActionKind::Set));
    assert!(output_text(&state).contains("Invalid choice."));
    finish_client(client, server);
}

#[test]
fn boolean_and_non_boolean_outputs_choose_distinct_value_paths() {
    let (mut client, _, server) = scripted_client(Vec::new());
    let mut state = io_state();
    open_io_select(IoActionKind::Set, &mut state);
    handle_io_select("1", IoActionKind::Set, &mut client, &mut state)
        .expect("select Boolean output");
    assert_eq!(state.prompt.mode, PromptMode::IoValueSelect);
    assert_eq!(state.io_pending_address.as_deref(), Some("QX0.0"));
    assert!(output_text(&state).contains("TRUE"));
    assert!(output_text(&state).contains("FALSE"));

    open_io_select(IoActionKind::Set, &mut state);
    handle_io_select("2", IoActionKind::Set, &mut client, &mut state)
        .expect("select non-Boolean output");
    assert_eq!(state.prompt.mode, PromptMode::Normal);
    assert!(state.prompt.active);
    assert_eq!(state.prompt.input, "/io set QW2 ");
    assert!(output_text(&state).contains("Enter value:"));
    finish_client(client, server);
}

#[test]
fn force_marker_changes_only_after_successful_control_response() {
    let (mut client, _, server) = scripted_client(vec![
        json!({"ok": false, "error": "denied"}),
        json!({"ok": true, "result": {}}),
    ]);
    let mut state = io_state();
    handle_io_command(vec!["force", "QX0.0", "true"], &mut client, &mut state)
        .expect("rejected force");
    assert!(!state.forced_io.contains("QX0.0"));
    assert!(output_text(&state).contains("denied"));

    handle_io_command(vec!["force", "QW2", "17"], &mut client, &mut state).expect("accepted force");
    assert!(state.forced_io.contains("QW2"));
    assert!(output_text(&state).contains("I/O forced."));
    finish_client(client, server);
}

#[test]
fn unforce_marker_is_retained_until_control_response_succeeds() {
    let (mut client, _, server) = scripted_client(vec![
        json!({"ok": false, "error": "denied"}),
        json!({"ok": true, "result": {}}),
    ]);
    let mut state = io_state();
    state.forced_io.insert("QX0.0".to_string());
    state.forced_io.insert("QW2".to_string());

    handle_io_command(vec!["unforce", "QX0.0"], &mut client, &mut state).expect("rejected unforce");
    assert!(state.forced_io.contains("QX0.0"));
    handle_io_command(vec!["unforce", "QW2"], &mut client, &mut state).expect("accepted unforce");
    assert!(!state.forced_io.contains("QW2"));
    finish_client(client, server);
}

#[test]
fn unforce_all_retains_failed_markers_and_reports_partial_failure() {
    let (mut client, _, server) = scripted_client(vec![
        json!({"ok": true, "result": {}}),
        json!({"ok": false, "error": "release denied"}),
    ]);
    let mut state = io_state();
    state.forced_io.insert("QX0.0".to_string());
    state.forced_io.insert("QW2".to_string());
    handle_io_command(vec!["unforce", "all"], &mut client, &mut state)
        .expect("partially rejected unforce-all");
    assert_eq!(state.forced_io.len(), 1);
    assert!(output_text(&state).contains("release denied"));
    assert!(!output_text(&state).contains("All forced I/O released."));
    finish_client(client, server);
}

#[test]
fn unknown_io_subcommand_is_visible_and_does_not_issue_request() {
    let (mut client, requests, server) = scripted_client(Vec::new());
    let mut state = io_state();
    handle_io_command(vec!["mystery"], &mut client, &mut state)
        .expect("reject unknown I/O command");
    assert!(output_text(&state).contains("Unknown /io command."));
    assert!(requests.lock().expect("lock request log").is_empty());
    finish_client(client, server);
}

/// The binding that the program of the `/reload` test breaks, as a runtime's reply lists it.
fn reload_broken_level() -> serde_json::Value {
    json!([{
        "file": "hmi/pages/overview.toml",
        "line": 11,
        "message": "\"Main.Level\" is not a variable of the program",
    }])
}

/// The refusal of an online change that breaks `reload_broken_level`, as specification 39 §16.4
/// item 6 writes it: 217 characters.
const RELOAD_REFUSAL: &str = "the online change would break bindings of the active HMI: hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of the program; accept the broken bindings to change the program, then deploy the HMI updated for it";

/// A project folder, new for the test `label`, whose program image is the five bytes `image`.
fn reload_project(label: &str) -> std::path::PathBuf {
    let root = trust_test_support::unique_temp_path(label);
    std::fs::create_dir_all(&root).expect("a project folder");
    std::fs::write(root.join(crate::native::PROGRAM_IMAGE_FILE), b"image").expect("an image");
    root
}

/// The last `count` rows of the console as `render_snapshot` shows it.
fn bottom_rows(shown: &str, count: usize) -> Vec<&str> {
    let rows: Vec<&str> = shown.lines().collect();
    rows[rows.len().saturating_sub(count)..].to_vec()
}

#[test]
fn reload_accepting_broken_bindings_sends_it_and_lists_each_binding() {
    // Specification 34 ("Online change as a request") and specification 39 §16.4 item 6: `/reload`
    // sends the project's program image alone, and a refusal with `hmi_bindings_broken` shows the
    // runtime's text and the command that accepts. `/reload --accept-broken-bindings` sends
    // `accept_broken_bindings: true`, and the console shows `Reloaded.` and one line
    // `broken <file>:<line>: <message>` for each binding that the reply lists, as `ctl install`
    // prints them. Another argument sends nothing. Wrong behaviour: the flag is not sent, so the
    // runtime refuses the change again; the console hides which bindings broke; or a mistyped
    // flag, or the flag with more after it, changes the program without the acceptance.
    let root = reload_project("trust-console-reload");
    let (mut client, requests, server) = scripted_client(vec![
        json!({"ok": false, "error": RELOAD_REFUSAL, "error_code": "hmi_bindings_broken", "result": {"broken": reload_broken_level()}}),
        json!({"ok": true, "result": {"status": "reloaded", "broken": reload_broken_level()}}),
    ]);
    let mut state = state();
    state.bundle_root = Some(root.clone());

    for mistyped in ["/reload --accept", "/reload --accept-broken-bindings now"] {
        execute_command(mistyped, &mut client, &mut state).expect("a mistyped command");
        assert_eq!(
            output_text(&state),
            "Usage: /reload [--accept-broken-bindings]",
            "{mistyped}"
        );
    }
    assert!(requests.lock().expect("lock request log").is_empty());

    execute_command("/reload", &mut client, &mut state).expect("the refused change");
    assert_eq!(
        output_text(&state),
        format!("{RELOAD_REFUSAL}\nTo change the program anyway: /reload --accept-broken-bindings")
    );
    execute_command("/reload --accept-broken-bindings", &mut client, &mut state)
        .expect("the accepted change");
    assert_eq!(
        output_text(&state),
        "Reloaded.\nbroken hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of the program"
    );

    let sent: Vec<serde_json::Value> = requests
        .lock()
        .expect("lock request log")
        .iter()
        .map(|request| request["params"].clone())
        .collect();
    // `aW1hZ2U=` is the five bytes `image` in standard base64.
    assert_eq!(
        sent,
        [
            json!({"bytes": "aW1hZ2U="}),
            json!({"bytes": "aW1hZ2U=", "accept_broken_bindings": true}),
        ]
    );
    finish_client(client, server);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn reload_refusal_shows_in_full_and_offers_the_acceptance_only_for_broken_bindings() {
    // Specification 11, the terminal console contract: the prompt panel takes the rows that its
    // text wraps to, so the whole refusal and the command that accepts show. Wrapped word by word,
    // the refusal's 217 characters take two rows at 120 columns (119 and 97 characters) and four
    // at 80 (57, 74, 77 and 6); the command takes one row more, and the input line the last.
    // Specification 39 §16.4 item 6: only a refusal for broken bindings (`hmi_bindings_broken`)
    // offers that command. Wrong behaviour: the panel is sized by its count of lines, so the
    // wrapped refusal pushes the command out of sight; or the console offers to accept broken
    // bindings for a refusal about something else, here a resource that stopped.
    let root = reload_project("trust-console-reload-refusal");
    let (mut client, requests, server) = scripted_client(vec![
        json!({"ok": false, "error": RELOAD_REFUSAL, "error_code": "hmi_bindings_broken", "result": {"broken": reload_broken_level()}}),
        json!({"ok": false, "error": "resource stopped before the reload was applied", "error_code": "resource_not_running"}),
    ]);
    let mut state = state();
    state.bundle_root = Some(root.clone());
    let accepting = "To change the program anyway: /reload --accept-broken-bindings";

    execute_command("/reload", &mut client, &mut state).expect("the refused change");
    assert_eq!(
        bottom_rows(&render_snapshot(&state, false, 120, 30), 4),
        [
            "the online change would break bindings of the active HMI: hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of",
            "the program; accept the broken bindings to change the program, then deploy the HMI updated for it",
            accepting,
            "Press / to type command",
        ]
    );
    assert_eq!(
        bottom_rows(&render_snapshot(&state, false, 80, 30), 6),
        [
            "the online change would break bindings of the active HMI:",
            "hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of the program;",
            "accept the broken bindings to change the program, then deploy the HMI updated",
            "for it",
            accepting,
            "Press / to type command",
        ]
    );

    execute_command("/reload", &mut client, &mut state).expect("the stopped resource");
    assert_eq!(
        output_text(&state),
        "resource stopped before the reload was applied"
    );
    assert_eq!(requests.lock().expect("lock request log").len(), 2);
    finish_client(client, server);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn reload_lists_every_broken_binding_and_the_panel_counts_those_it_leaves_out() {
    // Specification 39 §16.4 item 6 and specification 11: `/reload --accept-broken-bindings` shows
    // `Reloaded.` and one line for each binding that the reply lists, in the reply's order. Here
    // thirteen lines of one row each do not fit the seven rows that the prompt panel has above its
    // input line (eight rows at most), so it shows the first six and `… 7 more lines` in the
    // seventh. Wrong behaviour: the console drops or reorders a binding, or the panel cuts the
    // list without saying so.
    let root = reload_project("trust-console-reload-many");
    let broken: Vec<serde_json::Value> = (1..=12)
        .map(|n| {
            json!({
                "file": "hmi/pages/tank.toml",
                "line": n + 2,
                "message": format!("\"Main.V{n}\" is not a variable of the program"),
            })
        })
        .collect();
    let (mut client, _requests, server) = scripted_client(vec![
        json!({"ok": true, "result": {"status": "reloaded", "broken": broken}}),
    ]);
    let mut state = state();
    state.bundle_root = Some(root.clone());

    execute_command("/reload --accept-broken-bindings", &mut client, &mut state)
        .expect("the accepted change");
    let listed: Vec<String> = (1..=12)
        .map(|n| {
            format!(
                "broken hmi/pages/tank.toml:{}: \"Main.V{n}\" is not a variable of the program",
                n + 2
            )
        })
        .collect();
    assert_eq!(
        output_text(&state),
        format!("Reloaded.\n{}", listed.join("\n"))
    );
    let mut shown = vec!["Reloaded."];
    shown.extend(listed[..5].iter().map(String::as_str));
    shown.extend(["… 7 more lines", "Press / to type command"]);
    assert_eq!(
        bottom_rows(&render_snapshot(&state, false, 80, 24), 8),
        shown
    );
    finish_client(client, server);
    let _ = std::fs::remove_dir_all(&root);
}

/// Specification 11, `config.get` and the terminal console: `config.get` reports `mesh.subscribe`
/// as the table of `[runtime.mesh.subscribe]`, the console reads it, and its
/// `/linking subscribe <topic> <variable>` sends that table with the new entry. The runtime
/// subscribes `plant/level` to `Level` and `plant/flow` to `Flow`; the console reads both, and
/// adding `plant/pump` for `Pump.Run` sends all three in one `config.set`. Wrong behaviour caught:
/// the console read a list of `{topic, alias}` objects, which `config.get` never sends, so it read
/// no subscription and sent `plant/pump` alone, which removed the runtime's other subscriptions
/// (checklist G712).
#[test]
fn linking_subscribe_adds_a_subscription_and_keeps_the_runtimes_others() {
    let settings = super::super::parsing::parse_settings(&json!({
        "result": {
            "mesh.subscribe": { "plant/level": "Level", "plant/flow": "Flow" }
        }
    }))
    .expect("settings object");
    assert_eq!(
        settings
            .mesh_subscribe
            .iter()
            .cloned()
            .collect::<std::collections::BTreeMap<_, _>>(),
        std::collections::BTreeMap::from([
            ("plant/flow".to_string(), "Flow".to_string()),
            ("plant/level".to_string(), "Level".to_string()),
        ])
    );
    let mut state = state();
    state.data.settings = Some(settings);
    let (mut client, requests, server) = scripted_client(Vec::new());

    handle_linking_command(
        vec!["subscribe", "plant/pump", "Pump.Run"],
        &mut client,
        &mut state,
    )
    .expect("the linking command runs");
    finish_client(client, server);

    let requests = requests.lock().expect("lock request log");
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0]["type"], json!("config.set"));
    assert_eq!(
        requests[0]["params"],
        json!({
            "mesh.subscribe": {
                "plant/flow": "Flow",
                "plant/level": "Level",
                "plant/pump": "Pump.Run"
            }
        })
    );
}
