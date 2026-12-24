//! `Use port …` (specification 25 §5.1): a managed runtime whose port another program holds.

use std::net::TcpListener;
use std::time::Instant;

use serde_json::json;

use super::config::{named, request, seen_in, topology_of};
use crate::actions::act;
use crate::targets::TargetOrigin;
use crate::test_project::{fleet_toml, managed_runtime, TempFolder};
use crate::topology::ManagedState;
use crate::view::tests::fixtures as fx;
use crate::view::types::{HostEffect, ManagedAction, SettingTarget};

/// Specification 25 §5.8: a server that is added starts with the next port when another runtime of the same
/// computer listens at its usual one. Catches a second runtime whose mesh cannot start because the first one
/// has its port, a port that is moved because a runtime of another computer has it, and one that moves for a
/// server of another port.
#[test]
fn a_new_server_starts_with_a_port_that_no_other_runtime_here_has() {
    let with_a_mesh = |name: &str| {
        let mut topology = topology_of("host:dairy", name, name);
        topology["hosts"][0]["runtimes"][0]["endpoints"] = json!([{
            "id": format!("endpoint:{name}:mesh"), "kind": "service", "protocol": "mesh",
            "name": "truST mesh", "role": "peer", "health": "connected", "detail": "",
            "owned": true, "supports_test": false, "source": "self",
            "params": { "enabled": true, "listen": "0.0.0.0:5200" },
        }]);
        (fx::status("running", "admin"), topology)
    };
    let project = TempFolder::new("server-port");
    let here = "tcp://127.0.0.1:9911";
    let there = "tcp://192.168.10.20:9901";
    let (status, topology) = with_a_mesh("filling");
    let (mut panel, view) = seen_in(
        &project,
        None,
        vec![
            fx::answered(
                TargetOrigin::Configured,
                here,
                Some("filling"),
                status,
                topology,
            ),
            fx::managed(
                "capping",
                "tcp://127.0.0.1:9912",
                ManagedState::Stopped,
                None,
            ),
            fx::answered(
                TargetOrigin::Configured,
                there,
                Some("press"),
                fx::status("running", "admin"),
                topology_of("host:press", "press", "press"),
            ),
        ],
    );
    let session = panel.session("dc-test", Instant::now());
    let mut listens = |runtime: &str, protocol: &str| {
        let runtime = named(&view, runtime).id.clone();
        let payload = json!({ "protocol": protocol, "runtime": runtime.as_str() });
        let form = act(session, request("form.open", payload))
            .form
            .expect("the form");
        let mut fields = form.sections.into_iter().flat_map(|section| section.fields);
        fields
            .find(|field| field.id == "listen")
            .map(|field| field.value)
    };
    assert_eq!(listens("capping", "mesh"), Some(json!("0.0.0.0:5201")));
    assert_eq!(listens("capping", "opcua"), Some(json!("0.0.0.0:4840")));
    assert_eq!(listens("press", "mesh"), Some(json!("0.0.0.0:5200")));
}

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
