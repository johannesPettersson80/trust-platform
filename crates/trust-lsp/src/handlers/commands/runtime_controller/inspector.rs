//! The active runtime inspector hands the action it displayed back to the controller
//! session. All control requests still pass through the sidebar's ordinary send path.
use super::{decode, enabled_control, non_blank, observe, texts, ActArgs, Owner, ServerState};
use serde_json::{json, Value};

/// Recheck the selected controller before asking for confirmation or opening a local view.
/// The extension supplies its own target and expected state, never the webview's.
pub(in crate::handlers::commands) fn prepare(
    state: &ServerState,
    argument: Value,
) -> Result<Value, String> {
    let endpoint = non_blank(argument["nodeEndpoint"].as_str()).ok_or(texts::CHANGED)?;
    let args: ActArgs = decode(argument)?;
    if args.target.owner != "session"
        || non_blank(args.target.endpoint.as_deref()).as_deref() != Some(endpoint.as_str())
        || !matches!(
            args.control.as_str(),
            "start" | "resume" | "stop" | "debug" | "endDebug" | "liveValues"
        )
    {
        return Err(texts::CHANGED.to_owned());
    }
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
        let runtime = FakeRuntime::start(|request| {
            let result = if request["type"] == "status" {
                json!({"runtime_id":"line-1","state":"running","program_control":"keeps_control",
                       "access":{"role":"admin"},"debug_enabled":true})
            } else {
                json!({"active":{"sequence":0,"program_sha256":"a".repeat(64)}})
            };
            Some(json!({"id":request["id"],"ok":true,"result":result}).to_string())
        });
        let state = ServerState::new();
        let mut arg = json!({"endpoint":runtime.endpoint, "owner":"session","name":"Line"});
        connect(&state, arg.clone()).expect("Connect");
        let shown = answer(&state, arg.clone()).expect("bar");
        arg["expected"] = shown["expected"].clone();
        arg["control"] = json!("stop");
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
}
