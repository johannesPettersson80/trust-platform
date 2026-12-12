//! `config.set` and `config.get` of the socket lists, `sockets.connect` and `sockets.listen`
//! (specification 49 §3 item 5). Each expected value is the specification's. The tests need the
//! toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::mpsc::Receiver;

use serde_json::{json, Value};
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry, SocketAllowList};

use super::*;
use crate::control::tests::control_test_state;
use crate::scheduler::{ResourceCommand, ResourceControl, StdClock, RESOURCE_COMMAND_CAPACITY};

const SOURCE: &str = r#"
PROGRAM Main
VAR
    run : BOOL := TRUE;
END_VAR
END_PROGRAM
"#;

/// A state whose resource keeps the commands a request sends, for the test to read.
fn state() -> (ControlState, Receiver<ResourceCommand>) {
    let mut state = control_test_state(SOURCE);
    let (control, queued) = ResourceControl::stub(StdClock::new());
    state.resource = control;
    (state, queued)
}

fn set(state: &ControlState, params: Value) -> ControlResponse {
    handle_config_set(1, Some(params), state)
}

/// The lists the settings hold.
fn lists(state: &ControlState) -> SocketAllowList {
    state.settings.lock().expect("settings").sockets.clone()
}

fn connect(entries: &[&str]) -> Vec<ConnectEntry> {
    entries
        .iter()
        .map(|entry| entry.parse().expect("a connect entry"))
        .collect()
}

/// Catches a list that claims a restart, one stored but never sent to the scan, an entry kept
/// untrimmed, and a port of `listen` shown as text: both lists apply at once, travel to the scan
/// in one command, and `config.get` shows them as `runtime.toml` writes them (§3 items 4 and 5).
#[test]
fn both_lists_apply_at_once_and_config_get_shows_them_as_runtime_toml_writes_them() {
    let (state, queued) = state();
    let response = set(
        &state,
        json!({
            "sockets.connect": ["10.0.0.5:44818", " 10.0.1.0/24:102 ", "PLC7.Plant.Local.:48898"],
            "sockets.listen": [2000, " 192.168.10.5:2222 "]
        }),
    );
    assert!(response.ok, "{:?}", response.error);
    assert_eq!(
        response.result,
        Some(json!({"updated": ["sockets.connect", "sockets.listen"], "restart_required": []}))
    );

    let expected = SocketAllowList::new(
        connect(&[
            "10.0.0.5:44818",
            "10.0.1.0/24:102",
            "plc7.plant.local:48898",
        ]),
        vec![
            ListenEntry::every_interface(2000).expect("a port"),
            "192.168.10.5:2222".parse().expect("a listen entry"),
        ],
    );
    assert_eq!(lists(&state), expected, "the settings hold both lists");
    let sent: Vec<ResourceCommand> = queued.try_iter().collect();
    assert!(
        matches!(
            sent.as_slice(),
            [ResourceCommand::UpdateSocketAllowList { allow, policies: None }] if *allow == expected
        ),
        "one command takes both lists to the scan: {sent:?}"
    );

    let config = handle_config_get(2, &state)
        .result
        .expect("config.get answers");
    assert_eq!(
        config["sockets.connect"],
        json!([
            "10.0.0.5:44818",
            "10.0.1.0/24:102",
            "plc7.plant.local:48898"
        ])
    );
    assert_eq!(config["sockets.listen"], json!([2000, "192.168.10.5:2222"]));
}

/// Catches a malformed value that is taken, and a refused request that leaves part of itself
/// applied: the whole request is refused, naming the key and the entry, and no list is stored
/// or sent (§3 item 5).
#[test]
fn a_malformed_value_refuses_the_whole_request() {
    let (state, queued) = state();
    for (params, error) in [
        (
            json!({"sockets.connect": ["10.0.1.5/24:102"]}),
            "invalid config value for 'sockets.connect': entry '10.0.1.5/24:102': write the \
             network with its first address, 10.0.1.0/24",
        ),
        // `sockets.connect` is staged before `sockets.listen` is refused.
        (
            json!({"sockets.connect": ["10.0.0.5:44818"], "sockets.listen": [2000, 70000]}),
            "invalid config value for 'sockets.listen': entry 70000: the port must be a number \
             from 1 to 65535",
        ),
        (
            json!({"sockets.connect": [502]}),
            "invalid config value for 'sockets.connect': entry 502: write it as <host>:<port>",
        ),
        (
            json!({"sockets.listen": [true]}),
            "invalid config value for 'sockets.listen': entry true: write a port as a number, or \
             a port on one interface as <IPv4 address>:<port>",
        ),
        (
            json!({"sockets.connect": "10.0.0.5:44818"}),
            "invalid config value for 'sockets.connect': expected array of strings",
        ),
        (
            json!({"sockets.listen": 2000}),
            "invalid config value for 'sockets.listen': expected array of ports and strings",
        ),
    ] {
        let response = set(&state, params.clone());
        assert!(!response.ok, "{params} is refused");
        assert_eq!(response.error.as_deref(), Some(error), "{params}");
        assert_eq!(
            lists(&state),
            SocketAllowList::default(),
            "{params} stores no list"
        );
    }
    let sent: Vec<ResourceCommand> = queued.try_iter().collect();
    assert!(sent.is_empty(), "a refused request sends nothing: {sent:?}");
}

/// Catches the lists and the scheduler policies of one request sent as two commands, of which a
/// full queue could take one and refuse the other (specification 11 §6.8.1).
#[test]
fn the_lists_travel_with_the_requests_policies_in_one_command() {
    let (state, queued) = state();
    let response = set(
        &state,
        json!({"sockets.listen": [2000], "fault.policy": "restart"}),
    );
    assert!(response.ok, "{:?}", response.error);
    let sent: Vec<ResourceCommand> = queued.try_iter().collect();
    assert!(
        matches!(
            sent.as_slice(),
            [ResourceCommand::UpdateSocketAllowList { allow, policies: Some(policies) }]
                if allow.listen() == [ListenEntry::every_interface(2000).expect("a port")]
                    && policies.fault_policy == crate::watchdog::FaultPolicy::Restart
        ),
        "one command takes the list and the policies: {sent:?}"
    );
}

/// Catches a list stored although the scan never receives it: a full queue refuses the request
/// as busy, and neither the settings nor the queue keep the list.
#[test]
fn a_full_queue_refuses_the_lists_and_keeps_neither() {
    let (state, queued) = state();
    for _ in 0..RESOURCE_COMMAND_CAPACITY {
        state
            .resource
            .send_command(ResourceCommand::Pause)
            .expect("the queue takes commands up to its bound");
    }
    let response = set(&state, json!({"sockets.connect": ["10.0.0.5:44818"]}));
    assert!(!response.ok, "a full queue refuses the request");
    assert_eq!(response.error_code.as_deref(), Some("resource_busy"));
    assert_eq!(lists(&state), SocketAllowList::default());
    let held: Vec<ResourceCommand> = queued.try_iter().collect();
    assert_eq!(held.len(), RESOURCE_COMMAND_CAPACITY);
    assert!(
        held.iter()
            .all(|command| matches!(command, ResourceCommand::Pause)),
        "the refused request queued nothing"
    );
}
