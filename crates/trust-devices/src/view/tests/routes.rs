//! How this computer reaches the others (specification 25 §5.2): the line, its two words and its
//! look, for every way in which a runtime can answer or stay silent.

use trust_runtime::search::project_choices::Computer as KeptComputer;
use trust_runtime_client::{AuthFailure, TargetProbe, UnknownCertificate};

use super::fixtures::{
    answered, computer_headed, gathered, host, open_project, probed, report, request, runtime,
    status, NOW_MS,
};
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::{HostFacts, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project;
use crate::view::types::{Route, Tone};

const FILLING: &str = "tls://192.168.1.30:9901";
const CAPPING: &str = "tls://192.168.1.30:9902";
const CHIP: &str = "serial:///dev/ttyACM0";

/// The line to the computer `heading`, among the `computers` that the user put on the canvas and
/// what the `targets` answered.
fn route_to(
    heading: &str,
    computers: &[(&str, &str, &[&str])],
    targets: Vec<TargetReport>,
    connected: Option<&str>,
) -> Option<Route> {
    let kept = |&(address, name, runtimes): &(&str, &str, &[&str])| KeptComputer {
        name: name.to_owned(),
        runtimes: runtimes
            .iter()
            .map(|&endpoint| endpoint.to_owned())
            .collect(),
        ..KeptComputer::at(address).expect("an address")
    };
    let inputs = ProjectInputs {
        computers: Ok(computers.iter().map(kept).collect()),
        ..open_project()
    };
    let facts = HostFacts {
        connected: connected.map(str::to_owned),
        ..host(RunMode::Simulate, "")
    };
    let view = project(
        &gathered(inputs, targets),
        &request(facts),
        Some("host:desk"),
        NOW_MS,
    );
    computer_headed(&view, heading).route.clone()
}

fn answers(endpoint: &str, name: &str) -> TargetReport {
    let topology = report(
        "host:line",
        "line",
        &["192.168.1.30"],
        vec![runtime(name, name, "connected", Vec::new())],
    );
    let running = status("running", "admin");
    answered(TargetOrigin::Configured, endpoint, None, running, topology)
}

fn silent(endpoint: &str, probe: TargetProbe) -> TargetReport {
    probed(TargetOrigin::Configured, endpoint, None, probe)
}

/// The line's label and word, whether it is solid, moving and encrypted, and its tone.
fn told(route: Option<Route>) -> (String, String, bool, bool, bool, Tone) {
    let Route { label, word, wire } = route.expect("a line");
    (label, word, wire.proven, wire.live, wire.secure, wire.tone)
}

fn line(
    label: &str,
    word: &str,
    [proven, live, secure]: [bool; 3],
    tone: Tone,
) -> (String, String, bool, bool, bool, Tone) {
    (
        label.to_owned(),
        word.to_owned(),
        proven,
        live,
        secure,
        tone,
    )
}

const PLACE: &[(&str, &str, &[&str])] = &[("192.168.1.30", "Line", &[])];

/// Specification 25 §5.2: "Reachable" is what an answer proves; "Connected" needs the session that the
/// editor holds. Catches a line that claims a session nobody opened, and one that stays "Reachable"
/// while the user is connected.
#[test]
fn an_answer_proves_reachable_and_a_session_connected() {
    let to_line = |connected| route_to("Line", PLACE, vec![answers(FILLING, "Filling")], connected);
    let reachable = line("TLS", "Reachable", [true, false, true], Tone::Ok);
    assert_eq!(told(to_line(None)), reachable);
    assert_eq!(told(to_line(Some("tls://10.0.0.1:9901"))), reachable);
    assert_eq!(
        told(to_line(Some(FILLING))),
        line("TLS", "Connected", [true, true, true], Tone::Ok)
    );
}

/// An address that the user typed proves no connection. Catches a line to a computer that nobody
/// asked, and one from this computer to itself.
#[test]
fn a_computer_that_nobody_asked_has_no_line() {
    assert_eq!(route_to("Line", PLACE, Vec::new(), None), None);
    assert_eq!(route_to("This computer", PLACE, Vec::new(), None), None);
}

/// A line that fails looks different and says why, in the same word as the computer. Catches a refused
/// token that reads as a dead network.
#[test]
fn a_line_that_fails_says_why() {
    let to_line = |probe| route_to("Line", PLACE, vec![silent(FILLING, probe)], None);
    let failed = |word| line("TLS", word, [false, false, true], Tone::Warning);
    assert_eq!(
        told(to_line(TargetProbe::Unreachable)),
        failed("Not reachable")
    );
    assert_eq!(
        told(to_line(TargetProbe::AuthFailed(AuthFailure::Missing))),
        failed("Login required")
    );
    let unknown = UnknownCertificate::new(&"07".repeat(32), false).expect("a certificate's sum");
    assert_eq!(
        told(to_line(TargetProbe::UnknownCertificate(unknown))),
        failed("Not trusted yet")
    );
}

/// Several runtimes share one line, which says how many of them answer. Catches a line that is all
/// well or all lost because of one of them.
#[test]
fn a_line_to_several_runtimes_counts_them() {
    let targets = vec![
        answers(FILLING, "Filling"),
        silent(CAPPING, TargetProbe::Unreachable),
    ];
    assert_eq!(
        told(route_to("Line", PLACE, targets, None)),
        line("TLS", "1 of 2 answer", [false, false, true], Tone::Warning)
    );
}

/// The line names what was used: a chip's own USB port, or a port of this computer that leads
/// elsewhere. Catches a network where there is a cable, and a runtime of another computer that reads
/// as one of this computer.
#[test]
fn a_line_names_what_carries_it() {
    let forwarded = "tls://127.0.0.1:19901";
    let builder: &[(&str, &str, &[&str])] = &[("builder.example", "Builder", &[forwarded])];
    let to_builder = route_to(
        "Builder",
        builder,
        vec![silent(forwarded, TargetProbe::Unreachable)],
        None,
    );
    assert_eq!(told(to_builder).0, "TLS, forwarded port");

    let chip: &[(&str, &str, &[&str])] = &[("chip.example", "Chip", &[CHIP])];
    let to_chip = route_to(
        "Chip",
        chip,
        vec![silent(CHIP, TargetProbe::Unreachable)],
        None,
    );
    assert_eq!(
        told(to_chip),
        line(
            "USB serial",
            "Not reachable",
            [false, false, false],
            Tone::Warning
        )
    );
}
