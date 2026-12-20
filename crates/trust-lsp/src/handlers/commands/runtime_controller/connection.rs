//! Staging and accepting a controller Connect (specification 25 §§5.1 and 6.1).
//!
//! `controllerConnect` authenticates without changing the active connection and returns
//! `{ ok: true, outcome: "authenticated", attemptId }`, or the existing failed outcome. The single
//! authenticated candidate keeps its origin, selection, project flag, previous connection
//! generation and credential only in Rust. `controllerAccept` promotes it once when the
//! selection and connection generation still match, returning the prior success shape plus the
//! settings and selection effects that the originating surface asks for.

use serde::Deserialize;
use serde_json::{json, Value};
use trust_devices::texts::controller as texts;

use super::super::run_targets::connect::{
    authenticate, debug_disabled, debug_notice, ConnectArgs, Network,
};
use super::super::run_targets::{decode, is_project_runtime, non_blank};
use crate::state::controller::{Attempt, Connection, Origin, PreviousSession};
use crate::state::ServerState;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectRequest {
    #[serde(flatten)]
    args: ConnectArgs,
    selection_id: String,
    origin: Origin,
    #[serde(default)]
    previous_target: Option<PreviousTarget>,
    #[serde(default)]
    sessions: Sessions,
}

#[derive(Deserialize)]
struct PreviousTarget {
    owner: String,
    endpoint: Option<String>,
}

/// The controller lifecycle's handles, independent of which editor or debugger has focus.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Sessions {
    simulator_session_id: Option<String>,
    attachments: std::collections::BTreeMap<String, String>,
}

impl Sessions {
    fn at(&self, endpoint: Option<&str>) -> Option<String> {
        match endpoint {
            Some(endpoint) => non_blank(self.attachments.get(endpoint).map(String::as_str)),
            None => non_blank(self.simulator_session_id.as_deref()),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AcceptArgs {
    attempt_id: u64,
    selection_id: String,
    #[serde(default)]
    sessions: Sessions,
    ended: Option<bool>,
}

/// `controllerConnect`: authenticate and stage one candidate without changing the active
/// connection.
pub(in crate::handlers::commands) fn stage(
    state: &ServerState,
    argument: Value,
) -> Result<Value, String> {
    let ConnectRequest {
        mut args,
        selection_id,
        origin,
        previous_target,
        sessions,
    } = decode(argument)?;
    // The project's credential is valid only for its exact endpoint, even if several computers
    // give their programs the same name.
    let project = is_project_runtime(
        args.endpoint.as_deref().unwrap_or_default(),
        args.project_endpoint.as_deref().unwrap_or_default(),
    );
    if project {
        args.auth_token = args.project_auth_token.take().or(args.auth_token);
    }
    let (attempt_id, previous_id, previous_session) = {
        let _one = state.controller.command.try_lock().ok_or(texts::BUSY)?;
        let previous = state.controller.connection.read();
        let id = state.controller.next_id();
        *state.controller.candidate.lock() = (id, None);
        let previous_session = if origin == Origin::Inspector {
            let simulator = previous_target
                .as_ref()
                .map_or(selection_id == "simulator", |t| t.owner == "simulator");
            let from = if simulator {
                None
            } else {
                previous_target
                    .as_ref()
                    .and_then(|t| non_blank(t.endpoint.as_deref()))
                    .or_else(|| previous.as_ref().map(|c| c.endpoint.clone()))
                    .or_else(|| non_blank(Some(&selection_id)))
            };
            (simulator || (from.is_some() && from != non_blank(args.endpoint.as_deref()))).then(
                || PreviousSession {
                    id: sessions.at(from.as_deref()),
                    endpoint: from,
                    ending: false,
                },
            )
        } else {
            None
        };
        (id, previous.as_ref().map(|c| c.id), previous_session)
    };
    let (endpoint, status) = match authenticate(&args, &Network) {
        Ok(answered) => answered,
        Err(failed) => {
            let raw = failed["failure"].clone();
            let mut answer = super::in_the_bar(failed, args.target_label.as_deref());
            answer["canvasFailure"] = raw;
            return Ok(answer);
        }
    };
    let mut slot = state.controller.candidate.lock();
    if slot.0 != attempt_id {
        return Err(texts::CHANGED.to_owned());
    }
    slot.1 = Some(Attempt {
        selection_id,
        origin,
        project,
        previous_id,
        previous_session,
        label: args.target_label,
        connection: Connection {
            id: attempt_id,
            endpoint,
            runtime_id: non_blank(status["runtime_id"].as_str()).unwrap_or_default(),
            auth_token: non_blank(args.auth_token.as_deref()),
            debug_disabled: debug_disabled(&status),
            pending: None,
        },
    });
    Ok(json!({ "ok": true, "outcome": "authenticated", "attemptId": attempt_id }))
}

/// `controllerAccept`: promote the one matching candidate if the selection and connection
/// generation are unchanged.
pub(in crate::handlers::commands) fn accept(
    state: &ServerState,
    argument: Value,
) -> Result<Value, String> {
    let args: AcceptArgs = decode(argument)?;
    let _one = state.controller.command.try_lock().ok_or(texts::BUSY)?;
    let mut active = state.controller.connection.write();
    let mut slot = state.controller.candidate.lock();
    if slot.0 != args.attempt_id {
        return Err(texts::CHANGED.to_owned());
    }
    let mut candidate = slot.1.take().ok_or(texts::CHANGED)?;
    if candidate.selection_id != args.selection_id
        || active.as_ref().map(|c| c.id) != candidate.previous_id
    {
        return Err(texts::CHANGED.to_owned());
    }
    if let Some(previous) = &mut candidate.previous_session {
        let current = args.sessions.at(previous.endpoint.as_deref());
        if previous.ending {
            if args.ended != Some(true) || current.is_some() {
                return Err(texts::CHANGED.to_owned());
            }
        } else if let Some(session_id) = current {
            if previous.id.as_ref() != Some(&session_id) || args.ended.is_some() {
                return Err(texts::CHANGED.to_owned());
            }
            previous.ending = true;
            slot.1 = Some(candidate);
            return Ok(json!({"ok":true, "outcome":"endSession", "sessionId":session_id}));
        }
    }
    let endpoint = candidate.connection.endpoint.as_str();
    let mut reply = json!({
        "ok": true, "outcome": "connected",
        "expected": { "connectionId": candidate.connection.id }
    });
    if candidate.project {
        reply["projectRuntime"] = json!(true);
    }
    if matches!(candidate.origin, Origin::Inspector | Origin::Online) {
        reply["settingsEndpoint"] = json!(if candidate.project { "" } else { endpoint });
    }
    if candidate.origin == Origin::Inspector {
        reply["selectEndpoint"] = json!(endpoint);
    }
    if candidate.connection.debug_disabled {
        reply["notice"] = debug_notice(endpoint, candidate.label.as_deref());
    }
    *active = Some(candidate.connection);
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};
    use trust_devices::texts::controller as texts;

    use super::{accept, stage};
    use crate::handlers::commands::run_targets::fake_runtime::FakeRuntime;
    use crate::handlers::commands::runtime_controller::disconnect;
    use crate::state::ServerState;

    const SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn runtime(debug_enabled: bool) -> FakeRuntime {
        FakeRuntime::start(move |request| {
            let result = match request["type"].as_str().unwrap_or_default() {
                "status" => json!({
                    "state": "running",
                    "runtime_id": "runtime-1",
                    "access": { "role": "admin" },
                    "program_control": "keeps_control",
                    "debug_enabled": debug_enabled,
                    "debug_hold": null,
                    "fault": null,
                    "simulation_enabled": false,
                }),
                "program.active" => json!({
                    "active": { "sequence": 3, "program_sha256": SHA256 }
                }),
                _ => json!({}),
            };
            Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
        })
    }

    fn connect_args(endpoint: &str, selection_id: &str, origin: &str, project: bool) -> Value {
        let mut args = json!({
            "endpoint": endpoint,
            "selectionId": selection_id,
            "origin": origin,
            "targetLabel": "Line 3",
        });
        if project {
            args["projectEndpoint"] = json!(endpoint);
            args["projectAuthToken"] = json!("project-secret");
            args["authToken"] = json!("other-secret");
        }
        args
    }

    fn stage_attempt(state: &ServerState, args: Value) -> u64 {
        let reply = stage(state, args).expect("authenticated");
        assert_eq!(reply["ok"], true, "{reply}");
        assert_eq!(reply["outcome"], "authenticated", "{reply}");
        assert!(reply.get("authToken").is_none(), "{reply}");
        assert!(reply.get("projectRuntime").is_none(), "{reply}");
        reply["attemptId"].as_u64().expect("a numeric attempt id")
    }

    #[test]
    fn switching_ends_only_the_previous_targets_exact_session_before_acceptance() {
        // Specification 25 §§4.4 and 5.1. Authentication alone cannot publish the new target.
        // Another focused attachment and the new controller's own session must survive.
        for (owner, previous, session, sessions) in [
            (
                "simulator",
                "",
                "launch",
                json!({"simulatorSessionId":"launch","attachments":{"other":"focused"}}),
            ),
            (
                "session",
                "old",
                "attached",
                json!({"attachments":{"old":"attached","other":"focused"}}),
            ),
        ] {
            let state = ServerState::new();
            let line = runtime(true);
            let mut input = connect_args(&line.endpoint, "old", "inspector", false);
            input["previousTarget"] = json!({"owner":owner,"endpoint":previous});
            input["sessions"] = sessions.clone();
            let attempt = stage_attempt(&state, input.clone());
            let mut reply = json!({"attemptId":attempt,"selectionId":"old","sessions":sessions});
            let effect = accept(&state, reply.clone()).expect("end previous session");
            assert_eq!(
                effect,
                json!({"ok":true,"outcome":"endSession","sessionId":session})
            );
            assert!(state.controller.connection.read().is_none());
            reply["ended"] = json!(true);
            reply["sessions"] = json!({"attachments":{"other":"focused"}});
            let accepted = accept(&state, reply).expect("now connect");
            assert_eq!(accepted["selectEndpoint"], line.endpoint);
            assert_eq!(
                state
                    .controller
                    .connection
                    .read()
                    .as_ref()
                    .unwrap()
                    .endpoint,
                line.endpoint
            );

            // Connecting to this same controller keeps its attachment.
            input["previousTarget"] = json!({"owner":"session","endpoint":line.endpoint});
            input["sessions"] = json!({"attachments":{line.endpoint.clone():"same"}});
            let again = stage_attempt(&state, input.clone());
            let accepted = accept(
                &state,
                json!({"attemptId":again,"selectionId":"old","sessions":input["sessions"]}),
            )
            .unwrap();
            assert_eq!(accepted["outcome"], "connected");
        }
    }

    #[test]
    fn failed_or_replaced_session_cannot_publish_the_next_controller() {
        // A termination refusal, an unchanged live session, a replacement, and a switch
        // while Stop is in flight must all leave the previous engineering connection intact.
        for (ended, current, selection) in [
            (false, "attached", "old"),
            (true, "attached", "old"),
            (true, "replacement", "old"),
            (true, "", "changed"),
        ] {
            let state = ServerState::new();
            let active = runtime(true);
            let next = runtime(true);
            super::super::connect(&state, json!({"endpoint":active.endpoint})).unwrap();
            let mut input = connect_args(&next.endpoint, "old", "inspector", false);
            input["previousTarget"] = json!({"owner":"session","endpoint":active.endpoint});
            input["sessions"] = json!({"attachments":{active.endpoint.clone():"attached"}});
            let attempt = stage_attempt(&state, input.clone());
            let first = accept(
                &state,
                json!({"attemptId":attempt,"selectionId":"old","sessions":input["sessions"]}),
            )
            .unwrap();
            assert_eq!(first["sessionId"], "attached");
            let second = accept(
                &state,
                json!({"attemptId":attempt,"selectionId":selection,"ended":ended,
                "sessions":{"attachments":{active.endpoint.clone():current}}}),
            );
            assert!(second.is_err());
            assert_eq!(
                state
                    .controller
                    .connection
                    .read()
                    .as_ref()
                    .unwrap()
                    .endpoint,
                active.endpoint
            );
        }
    }

    #[test]
    fn stale_authentication_preserves_the_active_connection() {
        // Catches a delayed Connect that replaces the active connection after the window
        // selection moved away or the connection generation changed, even for the same
        // controller ID and endpoint.
        let state = ServerState::new();
        let line = runtime(true);
        let first = stage_attempt(
            &state,
            connect_args(&line.endpoint, "controller-a", "sidebar", false),
        );
        let accepted = accept(
            &state,
            json!({ "attemptId": first, "selectionId": "controller-a" }),
        )
        .expect("accepted");
        assert_eq!(accepted["outcome"], "connected", "{accepted}");
        let active_id = state
            .controller
            .connection
            .read()
            .as_ref()
            .expect("the active connection")
            .id;
        let bar = crate::handlers::commands::runtime_controller::answer(
            &state,
            json!({ "owner": "session", "name": "Line 3", "endpoint": line.endpoint }),
        )
        .expect("the bar");
        assert_eq!(bar["bar"]["state"], "Running", "{bar}");
        assert_eq!(bar["expected"]["connectionId"], json!(active_id));

        // A later attempt for the same controller ID cannot replace it once the selection moved.
        let stale = stage_attempt(
            &state,
            connect_args(&line.endpoint, "controller-a", "inspector", false),
        );
        assert_eq!(
            accept(
                &state,
                json!({ "attemptId": stale, "selectionId": "controller-b" }),
            )
            .unwrap_err(),
            texts::CHANGED
        );
        assert_eq!(
            accept(
                &state,
                json!({ "attemptId": stale, "selectionId": "controller-a" }),
            )
            .unwrap_err(),
            texts::CHANGED,
            "a stale attempt cannot be reused with the old selection"
        );
        let kept = state
            .controller
            .connection
            .read()
            .clone()
            .expect("the active connection");
        assert_eq!(kept.id, active_id, "the active connection is unchanged");
        assert_eq!(kept.endpoint, line.endpoint);

        // A connection generation change while authentication is staged also makes it stale.
        let stale = stage_attempt(
            &state,
            connect_args(&line.endpoint, "controller-a", "online", false),
        );
        disconnect(&state, &json!({}));
        assert_eq!(
            accept(
                &state,
                json!({ "attemptId": stale, "selectionId": "controller-a" }),
            )
            .unwrap_err(),
            texts::CHANGED
        );
        assert!(
            state.controller.connection.read().is_none(),
            "a stale authentication does not restore a connection after Disconnect"
        );
    }

    #[test]
    fn superseded_attempt_cannot_cancel_its_replacement() {
        // Catches an older attempt accepted after a newer one replaced it, and a reused attempt
        // number changing the connection accepted once, for the same controller ID.
        let state = ServerState::new();
        let line = runtime(true);
        let older = stage_attempt(
            &state,
            connect_args(&line.endpoint, "controller-a", "sidebar", false),
        );
        let newer = stage_attempt(
            &state,
            connect_args(&line.endpoint, "controller-a", "inspector", false),
        );
        assert_ne!(older, newer);
        assert_eq!(
            accept(
                &state,
                json!({ "attemptId": older, "selectionId": "controller-a" }),
            )
            .unwrap_err(),
            texts::CHANGED
        );
        assert!(
            state.controller.connection.read().is_none(),
            "the superseded attempt did not stage its connection"
        );
        let accepted = accept(
            &state,
            json!({ "attemptId": newer, "selectionId": "controller-a" }),
        )
        .expect("the replacement is accepted");
        assert_eq!(accepted["outcome"], "connected", "{accepted}");
        let active_id = state
            .controller
            .connection
            .read()
            .as_ref()
            .expect("the replacement connection")
            .id;
        assert_eq!(accepted["expected"]["connectionId"], json!(active_id));

        // The same attempt number cannot be accepted again, and an older one cannot cancel it.
        assert_eq!(
            accept(
                &state,
                json!({ "attemptId": newer, "selectionId": "controller-a" }),
            )
            .unwrap_err(),
            texts::CHANGED
        );
        let latest = stage_attempt(
            &state,
            connect_args(&line.endpoint, "controller-a", "online", false),
        );
        assert_eq!(
            accept(
                &state,
                json!({ "attemptId": older, "selectionId": "controller-a" }),
            )
            .unwrap_err(),
            texts::CHANGED
        );
        let kept = state
            .controller
            .connection
            .read()
            .clone()
            .expect("the replacement connection");
        assert_eq!(
            kept.id, active_id,
            "a stale attempt leaves the active connection alone"
        );
        let accepted = accept(
            &state,
            json!({ "attemptId": latest, "selectionId": "controller-a" }),
        )
        .expect("the latest replacement is accepted");
        assert_eq!(accepted["outcome"], "connected", "{accepted}");
        assert_ne!(
            accepted["expected"]["connectionId"],
            json!(active_id),
            "accepting a replacement creates a new connection generation"
        );
    }

    #[test]
    fn accepted_connection_returns_only_the_requested_effects() {
        // Catches sidebar settings or selection writes, missing inspector settings, project
        // endpoints stored instead of left empty, and any credential returned to the extension.
        let line = runtime(false);
        for (origin, project, settings, select) in [
            ("sidebar", false, None, None),
            ("sidebar", true, None, None),
            (
                "inspector",
                false,
                Some(line.endpoint.as_str()),
                Some(line.endpoint.as_str()),
            ),
            ("inspector", true, Some(""), Some(line.endpoint.as_str())),
            ("online", false, Some(line.endpoint.as_str()), None),
            ("online", true, Some(""), None),
        ] {
            let state = ServerState::new();
            let attempt = stage_attempt(
                &state,
                connect_args(&line.endpoint, "controller-a", origin, project),
            );
            let accepted = accept(
                &state,
                json!({ "attemptId": attempt, "selectionId": "controller-a" }),
            )
            .expect("accepted");
            assert_eq!(accepted["ok"], true, "{accepted}");
            assert_eq!(accepted["outcome"], "connected", "{accepted}");
            assert!(
                accepted["expected"]["connectionId"].as_u64().is_some(),
                "{accepted}"
            );
            assert!(accepted.get("authToken").is_none(), "{accepted}");
            let text = accepted.to_string();
            assert!(!text.contains("project-secret"), "{accepted}");
            assert!(!text.contains("other-secret"), "{accepted}");
            assert_eq!(
                accepted.get("settingsEndpoint").and_then(Value::as_str),
                settings,
                "origin={origin}, project={project}: {accepted}"
            );
            assert_eq!(
                accepted.get("selectEndpoint").and_then(Value::as_str),
                select,
                "origin={origin}, project={project}: {accepted}"
            );
            assert_eq!(
                accepted.get("projectRuntime").is_some(),
                project,
                "origin={origin}, project={project}: {accepted}"
            );
            assert_eq!(
                accepted["notice"]["kind"], "debug_disabled",
                "origin={origin}, project={project}: {accepted}"
            );
            let status_auth = line
                .requests()
                .iter()
                .rev()
                .find(|request| request["type"] == "status")
                .and_then(|request| request["auth"].as_str())
                .map(str::to_owned);
            assert_eq!(
                status_auth.as_deref(),
                if project {
                    Some("project-secret")
                } else {
                    None
                },
                "origin={origin}, project={project}"
            );
        }
    }
}
