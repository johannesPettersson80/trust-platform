//! What carries the control connection to another computer (specification 25 §5.2), as the panel of
//! the computer says it.

use trust_runtime::search::project_choices::Computer as KeptComputer;
use trust_runtime_client::TargetProbe;

use super::fixtures::{
    answered, computer_headed, gathered, host, open_project, probed, report, request, runtime,
    status, NOW_MS,
};
use super::peers::value;
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::project;

const FILLING: &str = "tls://192.168.1.30:9901";

/// The row `Connection` in the panel of the computer `heading`, among the `computers` that the user
/// put on the canvas and what the `targets` answered.
fn carried_to(
    heading: &str,
    computers: &[(&str, &str, &[&str])],
    targets: Vec<TargetReport>,
) -> Option<String> {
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
    let view = project(
        &gathered(inputs, targets),
        &request(host(RunMode::Simulate, "")),
        Some("host:desk"),
        NOW_MS,
    );
    let panel = &computer_headed(&view, heading).inspector;
    value(&panel.sections, "Connection").map(str::to_owned)
}

fn silent(endpoint: &str) -> TargetReport {
    let origin = TargetOrigin::Configured;
    probed(origin, endpoint, None, TargetProbe::Unreachable)
}

/// The user sees whether anybody on the way can read along. Catches a plain connection that reads as an
/// encrypted one, and a row that is there only while the runtime answers.
#[test]
fn a_computer_says_whether_the_way_to_it_is_encrypted() {
    let line: &[(&str, &str, &[&str])] = &[("192.168.1.30", "Line", &[])];
    let topology = report(
        "host:line",
        "line",
        &["192.168.1.30"],
        vec![runtime("filling", "Filling", "connected", Vec::new())],
    );
    let running = status("running", "admin");
    let answers = answered(TargetOrigin::Configured, FILLING, None, running, topology);
    let carried = |target| carried_to("Line", line, vec![target]);
    assert_eq!(carried(answers).as_deref(), Some("Encrypted"));
    assert_eq!(carried(silent(FILLING)).as_deref(), Some("Encrypted"));
    assert_eq!(
        carried(silent("tcp://192.168.1.30:9901")).as_deref(),
        Some("Not encrypted")
    );
}

/// An address that the user typed proves no connection. Catches a row for a computer that nobody
/// asked, and one from this computer to itself.
#[test]
fn a_computer_that_nobody_asked_has_no_connection() {
    let line: &[(&str, &str, &[&str])] = &[("192.168.1.30", "Line", &[])];
    assert_eq!(carried_to("Line", line, Vec::new()), None);
    assert_eq!(carried_to("This computer", line, Vec::new()), None);
}

/// The panel names what is used: a chip's own USB port, or a port of this computer that leads
/// elsewhere. Catches a network where there is a cable, and a runtime of another computer that reads
/// as one of this computer.
#[test]
fn a_computer_names_what_carries_the_connection() {
    let forwarded = "tls://127.0.0.1:19901";
    let builder: &[(&str, &str, &[&str])] = &[("builder.example", "Builder", &[forwarded])];
    assert_eq!(
        carried_to("Builder", builder, vec![silent(forwarded)]).as_deref(),
        Some("Encrypted, over a forwarded port")
    );
    let port = "serial:///dev/ttyACM0";
    let chip: &[(&str, &str, &[&str])] = &[("chip.example", "Chip", &[port])];
    assert_eq!(
        carried_to("Chip", chip, vec![silent(port)]).as_deref(),
        Some("USB cable")
    );
}
