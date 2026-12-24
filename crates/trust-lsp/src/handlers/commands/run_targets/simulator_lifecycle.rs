//! Simulator session ownership and Start/Stop (specification 25 §§5.1, 5.10 and 6.1).
//! The editor forwards events in order, carrying the state between calls. A launch id
//! identifies a Start before VS Code gives it a session id. No operation here waits
//! for the editor, a runtime, a toolchain install or another event.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::connect::{classify, failure_json, SIMULATOR_STOPPED};
use super::decode;

/// How long a Simulator that has answered is still watched. One that ends sooner did not start.
const WATCH_MS: u64 = 2_500;

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct State {
    #[serde(skip_serializing_if = "Option::is_none")]
    launch_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    simulator_session_id: Option<String>,
    starting: bool,
    /// The launch has answered, and its watch has not ended yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    watched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stopping: Vec<String>,
    /// Live attachments in start order, so ending the newest reveals the previous one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attached_sessions: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    state: State,
    event: Event,
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Event {
    Begin {
        launch_id: String,
    },
    Ready {
        launch_id: String,
    },
    Started {
        session_id: String,
        #[serde(default)]
        request: String,
        endpoint: Option<String>,
        launch_id: Option<String>,
        #[serde(default)]
        existing: bool,
    },
    Ended {
        session_id: String,
    },
    Observe {
        launch_id: String,
        command: Option<String>,
        failure: Option<Value>,
        #[serde(default)]
        timed_out: bool,
        #[serde(default)]
        installing: bool,
    },
    Io {
        launch_id: String,
        failure: Option<Value>,
    },
    Stable {
        launch_id: String,
    },
    Failed {
        launch_id: String,
        failure: Value,
    },
    Stop {
        session_id: String,
        simulator: bool,
        present: bool,
    },
    Stopped {
        session_id: String,
        present: bool,
        failure: Option<Value>,
    },
    SetFailure {
        failure: Value,
    },
    ClearFailure,
}

pub(super) fn answer(argument: Value) -> Result<Value, String> {
    let Args { mut state, event } = decode(argument)?;
    let mut reply = state.apply(event);
    reply["ok"] = json!(true);
    reply["state"] = json!(state);
    // Derive the lookup from the ordered sessions. The editor never chooses by focus
    // and the projection returned by a previous call is not a source of authority.
    let mut attachments = json!({});
    for (endpoint, session) in &state.attached_sessions {
        attachments[endpoint] = json!(session);
    }
    reply["state"]["attachments"] = attachments;
    Ok(reply)
}

impl State {
    fn apply(&mut self, event: Event) -> Value {
        use Event::*;
        match event {
            Begin { launch_id } => {
                if launch_id.trim().is_empty() || self.simulator_session_id.is_some() {
                    return stale("The Simulator session changed during Start.");
                }
                self.launch_id = Some(launch_id);
                self.starting = true;
                self.failure = None;
            }
            Started {
                session_id,
                request,
                endpoint,
                launch_id,
                existing,
            } => {
                if request == "attach"
                    && !session_id.trim().is_empty()
                    && let Some(endpoint) = super::non_blank(endpoint.as_deref())
                    && !self
                        .attached_sessions
                        .iter()
                        .any(|(_, id)| id == &session_id)
                {
                    self.attached_sessions.push((endpoint, session_id));
                    return json!({"operation":"none"});
                }
                // A manual launch has no marker. An extension reload may restore one
                // already running. A late marked launch cannot claim an empty slot.
                if request == "launch"
                    && !session_id.trim().is_empty()
                    && self.simulator_session_id.is_none()
                    && (self.launch_id.is_none() && (existing || launch_id.is_none())
                        || self.starting && self.launch_id == launch_id)
                {
                    self.simulator_session_id = Some(session_id);
                    self.starting = false;
                    self.failure = None;
                }
            }
            Ended { session_id } => {
                self.attached_sessions.retain(|(_, id)| id != &session_id);
                self.stopping.retain(|id| id != &session_id);
                if self.simulator_session_id.as_ref() == Some(&session_id) {
                    self.simulator_session_id = None;
                    if self.watched {
                        return self.ended_during_start();
                    }
                }
            }
            Stop {
                session_id,
                simulator,
                present,
            } => return self.stop(session_id, simulator, present),
            Stopped {
                session_id,
                present,
                failure,
            } => {
                self.stopping.retain(|id| id != &session_id);
                // The termination event, even after a rejected Stop, is the acknowledgement.
                if !present {
                    if self.simulator_session_id.as_ref() == Some(&session_id) {
                        self.simulator_session_id = None;
                    }
                    return success("Runtime stopped.");
                }
                return failure.map_or_else(
                    || stale("Runtime did not stop. Check the Structured Text debug session."),
                    failed,
                );
            }
            SetFailure { failure } => self.failure = Some(failure),
            ClearFailure => self.failure = None,
            Ready { ref launch_id }
            | Observe { ref launch_id, .. }
            | Io { ref launch_id, .. }
            | Stable { ref launch_id }
            | Failed { ref launch_id, .. }
                if self.launch_id.as_ref() != Some(launch_id) =>
            {
                return stale("The Simulator session changed during Start.");
            }
            Ready { .. } => return json!({"operation":"launch"}),
            Observe {
                command,
                failure,
                timed_out,
                installing,
                ..
            } => {
                if let Some(id) = &self.simulator_session_id {
                    return json!({"operation":"readIo","sessionId":id});
                }
                if !self.starting {
                    return self.ended_during_start();
                }
                if let Some(failure) = failure {
                    return self.fail(failure);
                }
                if command.as_deref() == Some("failed") {
                    return self.fail(classify(
                        "VS Code did not start the Simulator's debug session.",
                    ));
                }
                if timed_out && !installing {
                    return self.fail(classify("The Simulator did not start in time."));
                }
                return json!({"operation":"wait"});
            }
            Io { failure, .. } => {
                if self.simulator_session_id.is_none() {
                    return self.ended_during_start();
                }
                if let Some(failure) = failure {
                    return self.fail(failure);
                }
                // Its program runs. Nobody waits for the watch that follows.
                self.failure = None;
                self.watched = true;
                let mut running = success("Simulator running.");
                running["watchMs"] = json!(WATCH_MS);
                return running;
            }
            Stable { .. } => {
                self.launch_id = None;
                self.watched = false;
            }
            Failed { failure, .. } => return self.fail(failure),
        }
        json!({"operation":"none"})
    }

    fn stop(&mut self, id: String, simulator: bool, present: bool) -> Value {
        let owns = self.simulator_session_id.as_ref() == Some(&id);
        if simulator && (id.trim().is_empty() || !owns && self.simulator_session_id.is_some()) {
            return stale("The Simulator session changed. Check the target.");
        }
        if simulator && !owns {
            return success("Runtime stopped.");
        }
        if id.trim().is_empty() || !present {
            return stale("The debug session changed. Check the target.");
        }
        if self.stopping.contains(&id) {
            return stale(trust_devices::texts::controller::RUNTIME_BUSY);
        }
        if owns {
            // Invalidate even a pending I/O reply before VS Code starts stopping. The user ends it, so its end is
            // no failure.
            self.launch_id = None;
            self.watched = false;
        }
        self.stopping.push(id.clone());
        json!({"operation":"stop","sessionId":id})
    }

    fn ended_during_start(&mut self) -> Value {
        self.fail(failure_json("failed_spawn", SIMULATOR_STOPPED, None, None))
    }

    fn fail(&mut self, failure: Value) -> Value {
        self.launch_id = None;
        self.starting = false;
        self.watched = false;
        self.failure = Some(failure.clone());
        failed(failure)
    }
}

fn success(message: &str) -> Value {
    json!({"operation":"done","result":{"ok":true,"message":message}})
}

fn failed(failure: Value) -> Value {
    json!({"operation":"done","result":{"ok":false,"failure":failure}})
}

fn stale(message: &str) -> Value {
    failed(failure_json("stale_runtime", message, None, None))
}

#[cfg(test)]
mod tests;
