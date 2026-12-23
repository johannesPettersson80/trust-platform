//! The VS Code events that can overlap a Start or Stop (specification 25 §§5.1, 5.10, 6.1).

use serde_json::{json, Value};

fn step(state: &mut Value, event: Value) -> Value {
    let mut reply = super::answer(json!({
        "action": "simulatorLifecycle", "state": state, "event": event
    }))
    .expect("an accepted event");
    assert_eq!(reply["ok"], true);
    *state = reply["state"].take();
    reply
}

fn start(state: &mut Value, id: &str) {
    step(state, json!({"kind":"begin","launchId":id}));
    assert_eq!(state["starting"], true);
    assert_eq!(
        step(state, json!({"kind":"ready","launchId":id}))["operation"],
        "launch"
    );
}

fn launch(state: &mut Value, id: &str, marker: Option<&str>) {
    step(
        state,
        json!({"kind":"started","sessionId":id,"request":"launch","launchId":marker}),
    );
}

fn stop(state: &mut Value, id: &str, simulator: bool, present: bool) -> Value {
    step(
        state,
        json!({"kind":"stop","sessionId":id,"simulator":simulator,"present":present}),
    )
}

#[test]
fn only_the_matching_launch_can_take_ownership() {
    // An attach, a manual start, or a late session from the first Start cannot take the second.
    let mut state = json!({});
    start(&mut state, "first");
    start(&mut state, "second");
    launch(&mut state, "old", Some("first"));
    launch(&mut state, "manual", None);
    step(
        &mut state,
        json!({"kind":"started","request":"attach","sessionId":"remote","launchId":"second"}),
    );
    assert!(state["simulatorSessionId"].is_null());
    assert_eq!(state["launchId"], "second");
    launch(&mut state, "owned", Some("second"));
    launch(&mut state, "other", Some("second"));
    step(&mut state, json!({"kind":"ended","sessionId":"remote"}));
    assert_eq!(state["simulatorSessionId"], "owned");
    assert_eq!(state["starting"], false);
    let read = step(&mut state, json!({"kind":"observe","launchId":"second"}));
    assert_eq!(read["operation"], "readIo");
    assert_eq!(read["sessionId"], "owned");
    let running = step(&mut state, json!({"kind":"io","launchId":"second"}));
    assert_eq!(running["operation"], "done");
    assert_eq!(
        running["result"],
        json!({"ok":true,"message":"Simulator running."})
    );
}

/// A Simulator that has answered: its Start is done, and its watch goes on.
fn answered(state: &mut Value, launch_id: &str, session: &str) -> Value {
    start(state, launch_id);
    launch(state, session, Some(launch_id));
    step(state, json!({"kind":"io","launchId":launch_id}))
}

/// Specification 25 §5.10: a Start is done with the first answer, and a Simulator whose session ends
/// within 2.5 s of it did not start. Catches a Start that keeps the user waiting for the watch, one
/// that ends in the watch and is told as a stop, and one that fails after the watch.
#[test]
fn a_simulator_runs_from_its_first_answer_on_and_is_watched() {
    let mut state = json!({});
    let running = answered(&mut state, "a", "first");
    assert_eq!(running["result"]["ok"], true);
    assert_eq!(running["watchMs"], 2_500);
    let gone = step(&mut state, json!({"kind":"ended","sessionId":"first"}));
    let failure = json!({
        "kind":"failed_spawn","message":"Simulator stopped during startup. Check the runtime port or target settings."
    });
    assert_eq!(gone["result"], json!({"ok":false,"failure":failure}));
    assert_eq!(state["failure"], failure);
    // The end of the watch comes too late to change anything.
    step(&mut state, json!({"kind":"stable","launchId":"a"}));
    assert_eq!(state["failure"], failure);

    answered(&mut state, "b", "second");
    assert!(state["failure"].is_null(), "the next Start begins anew");
    assert_eq!(
        step(&mut state, json!({"kind":"stable","launchId":"b"}))["operation"],
        "none"
    );
    step(&mut state, json!({"kind":"ended","sessionId":"second"}));
    assert!(state["failure"].is_null(), "it ran, and then it ended");
}

/// Specification 25 §5.10: a Simulator that the user stops during its watch has not failed, and the
/// watch of a Start says nothing about the next one.
#[test]
fn a_stop_during_the_watch_is_no_failure() {
    let mut state = json!({});
    answered(&mut state, "a", "first");
    assert_eq!(stop(&mut state, "first", true, true)["operation"], "stop");
    step(&mut state, json!({"kind":"ended","sessionId":"first"}));
    assert!(state["failure"].is_null());

    answered(&mut state, "b", "second");
    step(&mut state, json!({"kind":"stable","launchId":"a"}));
    step(&mut state, json!({"kind":"ended","sessionId":"second"}));
    assert_eq!(
        state["failure"]["kind"], "failed_spawn",
        "b is still watched"
    );
}

#[test]
fn stopping_during_start_discards_late_replies_and_protects_the_replacement() {
    // Neither a late failure, a second click nor a late acknowledgement may affect a new launch.
    let mut state = json!({});
    start(&mut state, "first");
    launch(&mut state, "a", Some("first"));
    let request = stop(&mut state, "a", true, true);
    assert_eq!(request["operation"], "stop");
    assert_eq!(request["sessionId"], "a");
    assert_eq!(stop(&mut state, "a", true, true)["operation"], "done");
    step(&mut state, json!({"kind":"ended","sessionId":"a"}));
    assert_eq!(stop(&mut state, "a", true, false)["result"]["ok"], true);
    launch(&mut state, "b", None);
    for kind in ["ready", "observe", "io", "stable", "failed"] {
        let late = step(
            &mut state,
            json!({"kind":kind,"launchId":"first","failure":{"kind":"no_session"}}),
        );
        assert_eq!(late["result"]["failure"]["kind"], "stale_runtime");
        assert!(state["failure"].is_null());
    }
    let stopped = step(
        &mut state,
        json!({"kind":"stopped","sessionId":"a","present":false,"failure":{"kind":"cancelled"}}),
    );
    assert_eq!(stopped["result"]["ok"], true);
    assert_eq!(stop(&mut state, "a", true, false)["result"]["ok"], false);
    assert_eq!(state["simulatorSessionId"], "b");
}

#[test]
fn target_switch_and_failed_stop_never_end_the_focused_simulator_instead() {
    // A switch ends only the given live attachment. A missing id is never a wildcard.
    let mut state = json!({});
    launch(&mut state, "local", None);
    assert_eq!(stop(&mut state, "", true, true)["result"]["ok"], false);
    assert_eq!(
        stop(&mut state, "gone", false, false)["result"]["ok"],
        false
    );
    assert_eq!(
        stop(&mut state, "attached", false, true)["sessionId"],
        "attached"
    );
    let refused = step(
        &mut state,
        json!({"kind":"stopped","sessionId":"attached","present":true}),
    );
    assert_eq!(refused["result"]["failure"]["kind"], "stale_runtime");
    assert_eq!(state["simulatorSessionId"], "local");
    assert_eq!(
        stop(&mut state, "attached", false, true)["operation"],
        "stop"
    );
}

#[test]
fn the_first_toolchain_install_does_not_count_as_a_launch_timeout() {
    // Only the wait after installation times out. A declined launch is a different error.
    let mut state = json!({});
    start(&mut state, "a");
    let waiting = step(
        &mut state,
        json!({"kind":"observe","launchId":"a","timedOut":true,"installing":true}),
    );
    assert_eq!(waiting["operation"], "wait");
    let late = step(
        &mut state,
        json!({"kind":"observe","launchId":"a","timedOut":true}),
    );
    assert_eq!(
        late["result"]["failure"]["message"],
        "The Simulator did not start in time."
    );
    launch(&mut state, "late", Some("a"));
    assert!(state["simulatorSessionId"].is_null());
    start(&mut state, "b");
    let refused = step(
        &mut state,
        json!({"kind":"observe","launchId":"b","command":"failed"}),
    );
    assert_eq!(
        refused["result"]["failure"]["message"],
        "VS Code did not start the Simulator's debug session."
    );
}

#[test]
fn losing_a_session_during_start_differs_from_a_transient_io_failure() {
    // A vanished session must not report Running. A failed I/O read must not take away Stop.
    let mut state = json!({});
    start(&mut state, "a");
    launch(&mut state, "first", Some("a"));
    step(&mut state, json!({"kind":"ended","sessionId":"first"}));
    launch(&mut state, "late", Some("a"));
    assert!(
        state["simulatorSessionId"].is_null(),
        "a late event cannot revive the lost launch"
    );
    let lost = step(&mut state, json!({"kind":"io","launchId":"a"}));
    assert_eq!(
        lost["result"]["failure"],
        json!({
            "kind":"failed_spawn","message":"Simulator stopped during startup. Check the runtime port or target settings."
        })
    );
    start(&mut state, "b");
    assert!(state["failure"].is_null());
    launch(&mut state, "second", Some("b"));
    let failure = json!({"kind":"connection_lost","message":"No I/O reply."});
    let reply = step(
        &mut state,
        json!({"kind":"io","launchId":"b","failure":failure}),
    );
    assert_eq!(reply["result"]["failure"], failure);
    assert_eq!(state["failure"], failure);
    assert_eq!(
        stop(&mut state, "second", true, true)["sessionId"],
        "second"
    );
}

#[test]
fn running_values_follow_the_attachment_of_each_endpoint_independently_of_focus() {
    // Specification 14 §7.1.3. Neither another endpoint nor a launch at the same endpoint
    // can displace an attachment. Only its own termination ends it.
    let mut state = json!({});
    let attach = |state: &mut Value, id: &str, endpoint: &str| {
        step(
            state,
            json!({"kind":"started","request":"attach","sessionId":id,"endpoint":endpoint}),
        );
    };
    attach(&mut state, "a", " tcp://line-a:9010 ");
    attach(&mut state, "b", "tcp://line-b:9010");
    attach(&mut state, "blank", "  ");
    attach(&mut state, "", "tcp://line-a:9010");
    step(
        &mut state,
        json!({
            "kind":"started", "request":"launch", "sessionId":"local", "endpoint":"tcp://line-a:9010"
        }),
    );
    step(&mut state, json!({"kind":"ended","sessionId":"unrelated"}));
    assert_eq!(state["simulatorSessionId"], "local");
    assert_eq!(
        state["attachments"],
        json!({"tcp://line-a:9010":"a","tcp://line-b:9010":"b"})
    );
    attach(&mut state, "new", "tcp://line-a:9010");
    attach(&mut state, "a", "tcp://line-a:9010");
    assert_eq!(state["attachments"]["tcp://line-a:9010"], "new");
    step(&mut state, json!({"kind":"ended","sessionId":"new"}));
    assert_eq!(state["attachments"]["tcp://line-a:9010"], "a");
    attach(&mut state, "next", "tcp://line-a:9010");
    step(&mut state, json!({"kind":"ended","sessionId":"a"}));
    assert_eq!(state["attachments"]["tcp://line-a:9010"], "next");
    step(&mut state, json!({"kind":"ended","sessionId":"next"}));
    assert_eq!(state["attachments"], json!({"tcp://line-b:9010":"b"}));
    step(&mut state, json!({"kind":"ended","sessionId":"b"}));
    assert_eq!(state["attachments"], json!({}));
    assert_eq!(state["simulatorSessionId"], "local");
}
