//! The computers that the user put on the canvas (specification 25 §5.2).

use serde_json::{json, Value};
use trust_runtime::search::project_choices::Computer;
use trust_runtime_client::TargetProbe;

use super::fixtures::{answered, unanswered};
use crate::topology::{self, HostOrigin, RuntimeReport, Topology, TopologyInputs};

fn kept(address: &str, name: &str, runtimes: &[&str]) -> Computer {
    Computer {
        name: name.to_owned(),
        runtimes: runtimes
            .iter()
            .map(|&endpoint| endpoint.to_owned())
            .collect(),
        ..Computer::at(address).expect("an address")
    }
}

/// What the runtime `name` at `endpoint` answers on the computer `hostname` with `ips`.
fn answers(endpoint: &str, name: &str, hostname: &str, ips: &[&str]) -> RuntimeReport {
    let report: Value = json!({
        "schema_version": 3, "links": [], "shared": [], "external": [],
        "hosts": [{
            "host_id": format!("host:{}", ips.join("+")), "hostname": hostname, "arch": "aarch64",
            "os": "linux", "ips": ips, "containers": [],
            "runtimes": [{
                "runtime_id": format!("{name}@{hostname}"), "name": name, "control_endpoint": endpoint,
                "mode": "online", "cycle_ms": 10, "health": "connected", "detail": "", "endpoints": [],
            }],
        }],
    });
    answered(endpoint, report)
}

fn silent(endpoint: &str, name: &str) -> RuntimeReport {
    unanswered(endpoint, name, TargetProbe::Unreachable)
}

fn merged(peers: Vec<RuntimeReport>, computers: Vec<Computer>) -> Topology {
    topology::merge(&TopologyInputs {
        peers,
        computers,
        ..TopologyInputs::default()
    })
}

/// The hosts but this computer, each with the address that the user gave it and its runtimes.
fn others(topology: &Topology) -> Vec<(Option<&str>, Vec<&str>)> {
    topology
        .hosts
        .iter()
        .filter(|host| host.origin != HostOrigin::ThisComputer)
        .map(|host| {
            (
                host.kept.as_ref().map(|kept| kept.address.as_str()),
                host.all_runtimes()
                    .map(|runtime| runtime.name.as_str())
                    .collect(),
            )
        })
        .collect()
}

/// A computer without a runtime stands on the canvas, and nothing says that it answers. Catches a
/// computer that shows only once a runtime runs there, and an invented contact.
#[test]
fn a_computer_without_a_runtime_is_shown() {
    let plant = merged(Vec::new(), vec![kept("192.168.1.30", "Filling line", &[])]);
    assert_eq!(others(&plant), [(Some("192.168.1.30"), vec![])]);
    let host = plant.hosts.last().expect("the computer");
    assert_eq!(host.origin, HostOrigin::Kept);
    assert_eq!((host.last_seen_ms, host.ips.len()), (None, 0));
}

/// A runtime that answers on a computer of the canvas is drawn there, whatever its report calls the
/// machine: by the address that it is reached at, by one that it reports, or by its host name.
/// Catches the same machine drawn twice.
#[test]
fn a_computer_becomes_one_with_the_machine_that_answers() {
    let endpoint = "tls://192.168.1.30:9901";
    let machine = || {
        answers(
            endpoint,
            "Filling",
            "raspberrypi",
            &["10.8.0.2", "192.168.1.30"],
        )
    };
    for address in ["192.168.1.30", "10.8.0.2:2222", "raspberrypi.local"] {
        let plant = merged(vec![machine()], vec![kept(address, "", &[])]);
        assert_eq!(
            others(&plant),
            [(Some(address), vec!["Filling"])],
            "{address}"
        );
        let host = plant.hosts.last().expect("the computer");
        assert_eq!(host.origin, HostOrigin::Reported, "its own facts stay");
        assert_eq!(host.hostname, "raspberrypi");
    }
    let plant = merged(vec![machine()], vec![kept("192.168.1.3", "", &[])]);
    assert_eq!(
        others(&plant),
        [(None, vec!["Filling"]), (Some("192.168.1.3"), vec![])],
        "another machine"
    );
}

/// Two machines can have one host name, as every Raspberry Pi leaves the box as `raspberrypi`.
/// Catches a runtime drawn on the wrong one of them.
#[test]
fn a_name_that_two_machines_have_names_neither() {
    let plant = merged(
        vec![
            answers("tls://10.0.0.1:9901", "a", "raspberrypi", &["10.0.0.1"]),
            answers("tls://10.0.0.2:9901", "b", "raspberrypi", &["10.0.0.2"]),
        ],
        vec![kept("raspberrypi", "", &[]), kept("10.0.0.2", "", &[])],
    );
    let of = |address: &str| {
        let hosts = others(&plant);
        let own = hosts.iter().find(|(kept, _)| *kept == Some(address));
        own.map(|(_, runtimes)| runtimes.len())
    };
    assert_eq!(of("raspberrypi"), Some(0), "{:?}", others(&plant));
}

/// A computer whose runtimes do not all answer stays one computer. Catches a machine that falls
/// apart into a frame for each address as soon as one of its runtimes is switched off.
#[test]
fn a_computer_keeps_its_silent_runtimes() {
    let plant = merged(
        vec![
            silent("tls://192.168.1.30:9902", "Capping"),
            answers(
                "tls://192.168.1.30:9901",
                "Filling",
                "line",
                &["192.168.1.30"],
            ),
        ],
        vec![kept("192.168.1.30", "", &[])],
    );
    let hosts = others(&plant);
    let mut names = hosts[0].1.clone();
    names.sort_unstable();
    assert_eq!((hosts.len(), names), (1, vec!["Capping", "Filling"]));

    let plant = merged(
        vec![
            silent("tls://192.168.1.30:9901", "Filling"),
            silent("tls://192.168.1.30:9902", "Capping"),
        ],
        vec![kept("192.168.1.30", "", &[])],
    );
    assert_eq!(
        others(&plant),
        [(Some("192.168.1.30"), vec!["Filling", "Capping"])],
        "none of them answers"
    );
}

/// A runtime behind a forwarded port has an address of this computer, so the user's own word says
/// where it runs. Catches a runtime of the builder that is drawn on the desk.
#[test]
fn a_runtime_behind_a_forwarded_port_is_on_the_computer_that_the_user_named() {
    let endpoint = "tls://127.0.0.1:19901";
    let builder = || vec![kept("builder.example", "Builder", &[endpoint])];
    let plant = merged(vec![silent(endpoint, "Mixer")], builder());
    assert_eq!(others(&plant), [(Some("builder.example"), vec!["Mixer"])]);
    let answering = answers(endpoint, "Mixer", "hetzner-7", &["10.9.0.7"]);
    let plant = merged(vec![answering], builder());
    assert_eq!(others(&plant), [(Some("builder.example"), vec!["Mixer"])]);
}

/// A local socket is on this computer, whether or not its runtime answers; a port of this computer can
/// be forwarded from another one. Catches a computer named by a socket's path, and a claim about
/// where a forwarded port leads.
#[test]
fn a_silent_runtime_at_a_local_socket_is_on_this_computer() {
    let plant = merged(
        vec![
            silent("unix:///tmp/trust-line1.sock", ""),
            silent("tcp://127.0.0.1:19901", ""),
        ],
        Vec::new(),
    );
    let runtimes = |origin: HostOrigin| -> Vec<(&str, Vec<&str>)> {
        let hosts = plant.hosts.iter().filter(|host| host.origin == origin);
        hosts
            .map(|host| {
                let endpoints = host.all_runtimes();
                (
                    host.hostname.as_str(),
                    endpoints
                        .filter_map(|runtime| runtime.control_endpoint.as_deref())
                        .collect(),
                )
            })
            .collect()
    };
    assert_eq!(
        runtimes(HostOrigin::ThisComputer),
        [("This computer", vec!["unix:///tmp/trust-line1.sock"])]
    );
    assert_eq!(
        runtimes(HostOrigin::Unanswered),
        [("127.0.0.1:19901", vec!["tcp://127.0.0.1:19901"])]
    );
}
