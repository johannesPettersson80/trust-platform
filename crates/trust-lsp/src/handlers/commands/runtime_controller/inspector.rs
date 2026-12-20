//! The active runtime inspector hands the action it displayed back to the controller
//! session. All control requests still pass through the sidebar's ordinary send path.
use serde_json::{json, Value};

use super::{decode, enabled_control, non_blank, observe, texts, ActArgs, Owner, ServerState};

/// Bind both stages to the inspector's selection and the connection that drew its actions.
/// Checking the endpoint alone would accept a different controller at the same address.
fn checked_action(state: &ServerState, argument: Value) -> Result<ActArgs, String> {
    let selected = argument["selectionId"].as_str().ok_or(texts::CHANGED)?;
    if selected.is_empty()
        || selected.trim() != selected
        || argument["currentSelectionId"].as_str() != Some(selected)
    {
        return Err(texts::CHANGED.to_owned());
    }
    let endpoint = non_blank(argument["nodeEndpoint"].as_str()).ok_or(texts::CHANGED)?;
    let args: ActArgs = decode(argument)?;
    let connection = state.controller.connection.read();
    let Some(connection) = connection.as_ref() else {
        return Err(texts::CHANGED.to_owned());
    };
    if args.target.owner != "session"
        || non_blank(args.target.endpoint.as_deref()).as_deref() != Some(endpoint.as_str())
        || connection.endpoint != endpoint
        || args.expected["connectionId"].as_u64() != Some(connection.id)
        || !matches!(
            args.control.as_str(),
            "start" | "resume" | "stop" | "debug" | "endDebug" | "liveValues"
        )
    {
        return Err(texts::CHANGED.to_owned());
    }
    Ok(args)
}

/// Recheck the selected controller before asking for confirmation or opening a local view.
/// The extension supplies its own target and expected state, never the webview's.
pub(in crate::handlers::commands) fn prepare(
    state: &ServerState,
    argument: Value,
) -> Result<Value, String> {
    let args = checked_action(state, argument)?;
    let observed = observe(state, &args.target)?;
    if observed.owner != Owner::Session || !observed.connected {
        return Err(texts::CHANGED.to_owned());
    }
    if args.control == "liveValues" {
        // Live Values belongs to the connection the bar was drawn from, not a later Connect to
        // the same runtime id.
        let current = observed.expected();
        if current["runtimeId"] != args.expected["runtimeId"]
            || current["connectionId"] != args.expected["connectionId"]
        {
            return Err(texts::CHANGED.to_owned());
        }
        return Ok(json!({"ok":true,"control":{"id":"liveValues"}}));
    }
    let control = enabled_control(&args.target, &observed, &args.control, &args.expected)?;
    Ok(json!({ "ok": true, "control": control }))
}

/// Recheck after preparation and any confirmation without reading the controller again: the
/// original selection must still be current, and the controller connection must still be the one
/// the action was prepared for at the same endpoint.
pub(in crate::handlers::commands) fn accept(
    state: &ServerState,
    argument: Value,
) -> Result<Value, String> {
    checked_action(state, argument)?;
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::commands::run_targets::fake_runtime::FakeRuntime;
    use crate::handlers::commands::runtime_controller::{answer, connect, disconnect};

    #[test]
    fn debug_notice_follows_the_current_connection() {
        // Specification 25 §5.1. Both entry points show the capability notice while connected;
        // Disconnect clears it, and a runtime with debugging enabled has no notice.
        let state = ServerState::new();
        let runtime = FakeRuntime::start(|request| {
            let result = if request["type"] == "status" {
                json!({
                    "runtime_id": "line-1",
                    "state": "running",
                    "program_control": "keeps_control",
                    "access": {"role": "admin"},
                    "debug_enabled": false
                })
            } else {
                json!({"active": {"sequence": 0, "program_sha256": "a".repeat(64)}})
            };
            Some(json!({"id": request["id"], "ok": true, "result": result}).to_string())
        });
        let arg = json!({"endpoint": runtime.endpoint, "owner": "session", "name": "Line"});
        connect(&state, arg.clone()).expect("Connect");
        let shown = answer(&state, arg.clone()).expect("bar");
        assert_eq!(shown["notice"]["kind"], "debug_disabled");
        assert_eq!(shown["notice"]["endpoint"], runtime.endpoint.as_str());
        disconnect(&state, &json!({"endpoint": runtime.endpoint}));
        let disconnected = answer(&state, arg).expect("bar after Disconnect");
        assert!(disconnected.get("notice").is_none());

        let enabled = FakeRuntime::start(|request| {
            let result = if request["type"] == "status" {
                json!({
                    "runtime_id": "line-2",
                    "state": "running",
                    "program_control": "keeps_control",
                    "access": {"role": "admin"},
                    "debug_enabled": true
                })
            } else {
                json!({"active": {"sequence": 0, "program_sha256": "a".repeat(64)}})
            };
            Some(json!({"id": request["id"], "ok": true, "result": result}).to_string())
        });
        let enabled_arg = json!({"endpoint": enabled.endpoint, "owner": "session", "name": "Line"});
        connect(&state, enabled_arg.clone()).expect("Connect");
        let shown = answer(&state, enabled_arg).expect("bar");
        assert!(shown.get("notice").is_none());
    }

    #[test]
    fn only_a_matching_project_can_supply_the_controller_credential() {
        // Specification 25 §5.1. A graph reconnect to the project can use its credential.
        // Another endpoint must receive only its own credential.
        let runtime =
            FakeRuntime::start(|request| {
                Some(json!({
            "id": request["id"], "ok":true, "result":{"runtime_id":"cpu","state":"running"}
        }).to_string())
            });
        let state = ServerState::new();
        for (project, expected) in [
            (runtime.endpoint.as_str(), "project"),
            ("tcp://127.0.0.1:99", "other"),
        ] {
            let reply = connect(
                &state,
                json!({
                    "endpoint":runtime.endpoint, "authToken":"other",
                    "projectEndpoint":project,"projectAuthToken":"project"
                }),
            )
            .expect("Connect");
            assert_eq!(reply["outcome"], "connected");
            assert_eq!(runtime.requests().last().expect("status")["auth"], expected);
            assert!(reply.get("authToken").is_none());
        }
    }

    #[test]
    fn inspector_cannot_redirect_a_stop_or_bypass_confirmation() {
        // Specification 25 §§5.1 and 6.1. A selected controller, a different node, and
        // a forged control must never become interchangeable. Preparation sends no action.
        let state = ServerState::new();
        let runtime = inspector_runtime();
        let mut arg = inspector_args(&runtime, &state);
        arg["nodeEndpoint"] = json!("tcp://127.0.0.1:99");
        assert_eq!(prepare(&state, arg.clone()).unwrap_err(), texts::CHANGED);
        arg["nodeEndpoint"] = json!(runtime.endpoint);
        let prepared = prepare(&state, arg.clone()).expect("same node");
        assert_eq!(prepared["control"]["id"], "stop");
        assert!(prepared["control"]["confirm"]
            .as_str()
            .is_some_and(|s| s.contains("Line")));
        arg["control"] = json!("coldRestart");
        assert_eq!(prepare(&state, arg.clone()).unwrap_err(), texts::CHANGED);
        arg["control"] = json!("liveValues");
        arg["expected"]["runtimeId"] = json!("replacement");
        assert_eq!(prepare(&state, arg).unwrap_err(), texts::CHANGED);
        assert!(runtime
            .requests()
            .iter()
            .all(|r| matches!(r["type"].as_str(), Some("status" | "program.active"))));
    }

    fn inspector_runtime() -> FakeRuntime {
        FakeRuntime::start(|request| {
            let result = if request["type"] == "status" {
                json!({
                    "runtime_id": "line-1",
                    "state": "running",
                    "program_control": "keeps_control",
                    "access": {"role": "admin"},
                    "debug_enabled": true,
                    "debug_hold": null,
                    "fault": null,
                    "simulation_enabled": false
                })
            } else {
                json!({"active": {"sequence": 0, "program_sha256": "a".repeat(64)}})
            };
            Some(json!({"id": request["id"], "ok": true, "result": result}).to_string())
        })
    }

    fn inspector_args(runtime: &FakeRuntime, state: &ServerState) -> Value {
        let mut args = json!({"endpoint": runtime.endpoint, "owner": "session", "name": "Line"});
        connect(state, args.clone()).expect("Connect");
        let shown = answer(state, args.clone()).expect("bar");
        args["expected"] = shown["expected"].clone();
        args["control"] = json!("stop");
        args["nodeEndpoint"] = json!(runtime.endpoint);
        args["selectionId"] = json!("controller-a");
        args["currentSelectionId"] = json!("controller-a");
        args
    }

    #[test]
    fn inspector_rejects_stale_selection() {
        // Specification 25 §6.1. A different selection can name the very same endpoint.
        let state = ServerState::new();
        let runtime = inspector_runtime();
        let valid = inspector_args(&runtime, &state);
        let before = runtime.requests().len();
        for (original, current) in [
            (Some(json!("controller-a")), Some(json!("controller-b"))),
            (None, Some(json!("controller-a"))),
            (Some(json!("controller-a")), None),
            (Some(json!(" ")), Some(json!(" "))),
            (Some(json!(7)), Some(json!(7))),
            (Some(json!(" controller-a ")), Some(json!(" controller-a "))),
            (Some(json!("controller-a")), Some(json!(false))),
        ] {
            let mut args = valid.clone();
            for (field, value) in [("selectionId", original), ("currentSelectionId", current)] {
                if let Some(value) = value {
                    args[field] = value;
                } else {
                    args.as_object_mut().expect("object").remove(field);
                }
            }
            assert_eq!(prepare(&state, args.clone()).unwrap_err(), texts::CHANGED);
            assert_eq!(accept(&state, args).unwrap_err(), texts::CHANGED);
        }
        let offline = ServerState::new();
        assert_eq!(
            prepare(&offline, valid.clone()).unwrap_err(),
            texts::CHANGED
        );
        assert_eq!(accept(&offline, valid).unwrap_err(), texts::CHANGED);
        assert_eq!(
            runtime.requests().len(),
            before,
            "invalid selections must not reach the controller"
        );
    }

    #[test]
    fn inspector_rechecks_selection_after_confirmation() {
        // A switch during a modal confirmation invalidates the prepared Stop. Acceptance
        // checks the selection and connection locally and sends no controller requests.
        let state = ServerState::new();
        let runtime = inspector_runtime();
        let valid = inspector_args(&runtime, &state);
        let prepared = prepare(&state, valid.clone()).expect("prepared Stop");
        assert!(prepared["control"]["confirm"].is_string());
        let before = runtime.requests().len();
        assert_eq!(accept(&state, valid.clone()).unwrap(), json!({"ok": true}));
        for (field, changed) in [
            ("currentSelectionId", "controller-b"),
            ("nodeEndpoint", "tcp://127.0.0.1:99"),
        ] {
            let mut moved = valid.clone();
            moved[field] = json!(changed);
            assert_eq!(accept(&state, moved).unwrap_err(), texts::CHANGED);
        }
        assert_eq!(runtime.requests().len(), before);
        disconnect(&state, &json!({}));
        connect(&state, json!({"endpoint":runtime.endpoint})).expect("reconnect");
        let after = runtime.requests().len();
        assert_eq!(accept(&state, valid).unwrap_err(), texts::CHANGED);
        assert_eq!(runtime.requests().len(), after);
        assert!(runtime
            .requests()
            .iter()
            .all(|r| matches!(r["type"].as_str(), Some("status" | "program.active"))));
    }
}
