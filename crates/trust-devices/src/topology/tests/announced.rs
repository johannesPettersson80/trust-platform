//! Specification 25 §5.6: the runtimes that a runtime of the canvas hears in its network. Every report
//! names them as computers of their own, whether the canvas has them or not.

use serde_json::{json, Value};
use trust_runtime_client::TargetProbe;

use super::fixtures::{answered, unanswered};
use crate::topology::{self, RuntimeOrigin, RuntimeReport, Topology, TopologyInputs};

const LINE: &str = "10.0.0.5";
const PACKING: &str = "tls://10.0.0.5:9901";
const WRAPPING: &str = "tls://10.0.0.5:9902";

/// What the runtime `name` of the computer [`LINE`] answers, which has its web pages at the port `web`
/// and hears `heard`: the ID, the name, the address and the web port of each.
fn report(name: &str, web: u16, heard: &[(&str, &str, &str, u16)]) -> Value {
    let mut hosts = vec![json!({
        "host_id": "host:line", "hostname": "line", "arch": "x86_64", "os": "linux", "ips": [LINE],
        "source": "self", "containers": [],
        "runtimes": [{
            "runtime_id": name, "name": name, "mode": "online", "cycle_ms": 10, "health": "connected",
            "detail": "", "endpoints": [], "source": "self", "web_listen": format!("0.0.0.0:{web}"),
        }],
    })];
    hosts.extend(heard.iter().map(|(id, name, ip, web)| {
        json!({
            "host_id": format!("host:discovery:{id}"), "hostname": name, "arch": "unknown",
            "os": "unknown", "ips": [ip], "source": "discovery", "containers": [],
            "runtimes": [{
                "runtime_id": format!("runtime:{}", name.to_lowercase()), "name": name,
                "mode": "unknown", "cycle_ms": 0, "health": "connected", "detail": "",
                "endpoints": [], "source": "discovery", "web_listen": format!("{ip}:{web}"),
            }],
        })
    }));
    json!({ "schema_version": 4, "hosts": hosts, "links": [], "shared": [], "external": [] })
}

fn canvas(peers: Vec<RuntimeReport>) -> Topology {
    topology::merge(&TopologyInputs {
        peers,
        ..TopologyInputs::default()
    })
}

/// Each computer that has the runtime `Packing` or another one of [`LINE`], with its runtimes.
fn runtimes(canvas: &Topology) -> Vec<(&str, Vec<&str>)> {
    let placed = |host: &'_ topology::Host| host.all_runtimes().any(|_| !host.ips.is_empty());
    let hosts = canvas.hosts.iter().filter(|host| placed(host));
    hosts
        .map(|host| {
            let names = host.all_runtimes().map(|runtime| runtime.name.as_str());
            (host.hostname.as_str(), names.collect())
        })
        .collect()
}

/// Two runtimes of one computer hear each other, a third one there that nobody has added, and one of
/// another computer. Catches the second card and the second computer that each of them got, and the
/// computer that the canvas showed although nobody had put it there.
#[test]
fn a_runtime_that_others_hear_stands_once_and_only_on_a_computer_of_the_canvas() {
    let labels = ("id-l", "Labels", LINE, 8082);
    let press = ("id-p", "Press", "10.0.0.9", 8080);
    let canvas = canvas(vec![
        answered(
            PACKING,
            report(
                "Packing",
                8080,
                &[("id-w", "Wrapping", LINE, 8081), labels, press],
            ),
        ),
        answered(
            WRAPPING,
            report(
                "Wrapping",
                8081,
                &[press, ("id-a", "Packing", LINE, 8080), labels],
            ),
        ),
    ]);
    assert_eq!(
        runtimes(&canvas),
        [("line", vec!["Packing", "Wrapping", "Labels"])]
    );
    let origins: Vec<_> = canvas.runtimes().map(|runtime| runtime.origin).collect();
    assert_eq!(
        origins.last(),
        Some(&RuntimeOrigin::Discovered),
        "nobody has asked it"
    );
}

/// While a runtime does not answer, as during its restart, its neighbours still hear what it announced
/// before, under the name that it had then. Its web pages' port tells it. Catches a second card that
/// comes and goes with every restart.
#[test]
fn a_runtime_that_does_not_answer_now_is_not_drawn_again_as_one_that_is_heard() {
    let silent = RuntimeReport {
        topology: Some(Ok(report("MainRes", 8081, &[]))),
        ..unanswered(WRAPPING, "Boiler 2", TargetProbe::Unreachable)
    };
    let hears = report("Packing", 8080, &[("id-w", "Wrapping", LINE, 8081)]);
    let canvas = canvas(vec![answered(PACKING, hears), silent]);
    assert_eq!(runtimes(&canvas), [("line", vec!["Packing", "MainRes"])]);
}

/// Two runtimes of one computer that run the same project announce the same name. Catches the second one
/// taken for the first, which hides a runtime that nobody has added.
#[test]
fn two_runtimes_of_one_name_on_one_computer_are_told_apart_by_their_web_ports() {
    let second = ("id-2", "MainRes", LINE, 8082);
    let canvas = canvas(vec![
        answered(
            PACKING,
            report("Packing", 8080, &[("id-1", "MainRes", LINE, 8081), second]),
        ),
        answered(WRAPPING, report("MainRes", 8081, &[second])),
    ]);
    assert_eq!(
        runtimes(&canvas),
        [("line", vec!["Packing", "MainRes", "MainRes"])]
    );
}
