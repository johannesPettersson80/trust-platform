//! `Use port …` (specification 25 §5.1): a managed runtime whose port another program holds.

use std::net::TcpListener;
use std::time::Instant;

use serde_json::json;

use super::config::{named, request, seen_in};
use crate::actions::act;
use crate::test_project::{fleet_toml, managed_runtime, TempFolder};
use crate::topology::ManagedState;
use crate::view::tests::fixtures as fx;
use crate::view::types::{HostEffect, ManagedAction, SettingTarget};

/// Catches a fix that changes one of the two files, so that the runtime and the fleet commands look
/// at different ports, one that leaves the run target at the other program's port, and one after
/// which the user has to press Start.
#[test]
fn a_free_port_is_written_and_the_runtime_starts_with_it() {
    let other = TcpListener::bind("127.0.0.1:0").expect("another program");
    let taken = other.local_addr().expect("its address").port();
    let endpoint = format!("tcp://127.0.0.1:{taken}");
    let project = TempFolder::new("use-port");
    let web = 10_050;
    project.write("fleet.toml", &fleet_toml(&[("cell", &endpoint, web)]));
    managed_runtime(&project.path, "cell", &endpoint);
    let (mut panel, view) = seen_in(
        &project,
        None,
        vec![fx::managed("cell", &endpoint, ManagedState::Stopped, None)],
    );
    let runtime = named(&view, "cell").id.clone();
    let mut press = request(
        "runtime.use_free_ports",
        json!({ "runtime": runtime.as_str(), "name": "cell", "pane": "inspector:cell" }),
    );
    press.host.settings.control_endpoint.clone_from(&endpoint);

    let reply = act(panel.session("dc-test", Instant::now()), press);

    let notice = reply.notice.expect("a notice");
    assert!(reply.ok, "{notice:?}");
    let read = |name: &str| std::fs::read_to_string(project.join(name)).expect("the file");
    let [HostEffect::WriteSetting { key, value, target }, HostEffect::Managed { name, action }] =
        reply.effects.as_slice()
    else {
        panic!(
            "the run target follows, then the start: {:?}",
            reply.effects
        );
    };
    assert_eq!(
        (key.as_str(), *target),
        ("trust.runtime.controlEndpoint", SettingTarget::Workspace)
    );
    assert_eq!((name.as_str(), *action), ("cell", ManagedAction::Start));
    let moved = value.as_str().expect("the new endpoint");
    assert_ne!(moved, endpoint);
    for file in ["fleet.toml", "cell/runtime.toml"] {
        assert!(read(file).contains(moved), "{file}: {}", read(file));
        assert!(!read(file).contains(&endpoint), "{file}: {}", read(file));
    }
    let port = moved.rsplit(':').next().expect("its port");
    assert_eq!(
        notice.text,
        format!("The runtime cell uses port {port} now.")
    );
}
