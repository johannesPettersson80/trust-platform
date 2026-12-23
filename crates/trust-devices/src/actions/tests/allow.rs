//! `Allow it` (specification 25 §5.12; specification 49 §3): the project keeps the address, and the
//! program that waits for it gets it at once.

use std::time::Instant;

use serde_json::json;

use super::config::{
    configured_topology, named, project_target, request, script, seen_in, topology_of, RUNTIME,
    TOKEN,
};
use crate::actions::act;
use crate::fake_runtime::{FakeRuntime, Reply};
use crate::request::Token;
use crate::test_project::{runtime_toml, TempFolder};

const PRESS: &str = "192.0.2.20:102";

fn allow(runtime: &str, address: &str) -> crate::request::ActRequest {
    request(
        "runtime.allow",
        json!({ "runtime": runtime, "pane": "inspector:press", "list": "connect", "address": address }),
    )
}

/// Catches an address that is only allowed after a restart although the program could have it now,
/// one that is gone after the restart because no file holds it, and a list of the running program
/// that loses what somebody else allowed there.
#[test]
fn the_project_keeps_the_address_and_the_program_gets_it_at_once() {
    let project = TempFolder::new("allow-now");
    let endpoint = "unix:///tmp/trust-runtime-line.sock";
    project.write("runtime.toml", &runtime_toml("line", endpoint, None));
    let runtime = FakeRuntime::start(
        script(topology_of("host:line-pc", "line", "line"))
            .answer(
                "config.get",
                Reply::Result(
                    json!({ "sockets.connect": ["10.0.0.5:4001"], "sockets.listen": [] }),
                ),
            )
            .answer(
                "config.set",
                Reply::Result(json!({ "updated": ["sockets.connect"] })),
            ),
    );
    let (mut panel, view) = seen_in(
        &project,
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let mut request = allow(named(&view, "line").id.as_str(), PRESS);
    request
        .host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));

    let reply = act(panel.session("dc-test", Instant::now()), request);

    let notice = reply.notice.expect("a notice");
    assert!(reply.ok, "{notice:?}");
    assert_eq!(notice.text, "Allowed.");
    assert_eq!(
        notice.detail.as_deref(),
        Some("The runtime line connects by itself with its next try.")
    );
    assert!(notice.actions.iter().any(|action| action.id == "undo"));
    let kept = std::fs::read_to_string(project.join("runtime.toml")).expect("runtime.toml");
    assert!(kept.contains(PRESS), "{kept}");
    let sent = runtime
        .requests()
        .into_iter()
        .find(|request| request["type"] == "config.set")
        .expect("the running program was told");
    assert_eq!(
        sent["params"],
        json!({ "sockets.connect": ["10.0.0.5:4001", PRESS] })
    );
}

/// Catches a mistyped address that is written into the project, and one that is reported as allowed
/// although nothing was saved.
#[test]
fn a_mistyped_address_changes_nothing() {
    let project = TempFolder::new("allow-mistyped");
    let text = runtime_toml("line", "unix:///tmp/trust-runtime-line.sock", None);
    project.write("runtime.toml", &text);
    let (mut panel, _) = seen_in(&project, Some(configured_topology(false)), Vec::new());

    let reply = act(
        panel.session("dc-test", Instant::now()),
        allow(RUNTIME, "192.0.2.256:102"),
    );

    let notice = reply.notice.expect("a notice");
    assert!(!reply.ok);
    assert!(notice.text.starts_with("192.0.2.256:102: "), "{notice:?}");
    let kept = std::fs::read_to_string(project.join("runtime.toml")).expect("runtime.toml");
    assert_eq!(kept, text);
}
