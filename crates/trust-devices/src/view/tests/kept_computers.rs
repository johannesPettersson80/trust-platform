//! The computers that the user put on the canvas, and what can be added to them (specification 25 §5.2).

use serde_json::{json, Value};
use trust_runtime::search::project_choices::Computer as KeptComputer;

use super::fixtures::{
    answered, computer_headed, gathered, host, open_project, report, request, runtime,
    runtime_named, status, unanswered, NOW_MS,
};
use super::peers::pairs;
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::{HostFacts, Installation, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project;
use crate::view::types::{Action, DevicesView, Emphasis, Op, Pane, Tone, UiOp};

const FILLING: &str = "tls://192.168.1.30:9901";

fn kept(address: &str, name: &str) -> KeptComputer {
    KeptComputer {
        name: name.to_owned(),
        ..KeptComputer::at(address).expect("an address")
    }
}

fn view_of(
    computers: Vec<KeptComputer>,
    targets: Vec<TargetReport>,
    host: HostFacts,
) -> DevicesView {
    let project_inputs = ProjectInputs {
        computers: Ok(computers),
        ..open_project()
    };
    project(
        &gathered(project_inputs, targets),
        &request(host),
        Some("host:desk"),
        NOW_MS,
    )
}

fn plain() -> HostFacts {
    host(RunMode::Simulate, "")
}

/// The runtime of the filling line, which answers.
fn filling() -> TargetReport {
    answered(
        TargetOrigin::Configured,
        FILLING,
        None,
        status("running", "admin"),
        report(
            "host:pi",
            "raspberrypi",
            &["172.17.0.1", "192.168.1.30"],
            vec![runtime("rt", "Filling", "connected", Vec::new())],
        ),
    )
}

fn with_added(mut host: HostFacts, endpoint: &str) -> HostFacts {
    host.settings.additional_endpoints = vec![endpoint.to_owned()];
    host
}

fn labels(actions: &[Action]) -> Vec<&str> {
    actions.iter().map(|action| action.label.as_str()).collect()
}

fn payload(action: &Action) -> (&str, &Value) {
    match &action.op {
        Op::Rust { action, payload } => (action, payload),
        other => panic!("not Rust's: {other:?}"),
    }
}

/// Specification 25 §5.2: a computer goes on the canvas before anything runs there, under the name
/// that the user gave it, with one step to a runtime, which looks what is there. Catches a computer that
/// claims to be reachable although nobody asked it, one that leaves the user without a next step, and the
/// question whether truST runs there already, which truST answers itself.
#[test]
fn a_new_computer_says_what_it_needs() {
    let view = view_of(
        vec![
            kept("192.168.1.30", "Filling line"),
            kept("builder.example:2222", ""),
        ],
        Vec::new(),
        plain(),
    );
    let line = computer_headed(&view, "Filling line");
    assert_eq!(
        (
            line.reachability.word.as_str(),
            line.reachability.tone,
            line.reachability.live
        ),
        ("No runtime yet", Tone::Neutral, false)
    );
    let vacancy = line.vacancy.as_ref().expect("a free place in its frame");
    assert_eq!(
        (vacancy.state.word.as_str(), vacancy.text.as_deref()),
        ("No runtime yet", Some("Add one to run a program here."))
    );
    assert_eq!(vacancy.next, None, "the button is in the head of the frame");
    let next = &line.add;
    assert_eq!(
        (next.label.as_str(), next.enabled, next.emphasis),
        ("Add runtime", true, Emphasis::Primary)
    );
    let (action, asked) = payload(next);
    assert_eq!(action, "runtime.add");
    assert_eq!(
        (&asked["endpoint"], &asked["computer"]),
        (&json!("192.168.1.30"), &json!("192.168.1.30"))
    );
    assert_eq!(labels(&line.inspector.primary), ["Add runtime"]);
    assert_eq!(
        labels(&line.inspector.secondary)[..2],
        ["Settings", "Remove from the canvas"],
        "what the user added, the user can change and remove"
    );
    assert_eq!(
        line.inspector.secondary[1].confirm, None,
        "Undo brings it back"
    );
    assert!(line
        .inspector
        .about
        .as_deref()
        .unwrap_or_default()
        .contains("truST installs itself there"));

    // Without a name it is called by its address, and the port of its SSH server is no part of that.
    let builder = computer_headed(&view, "Computer builder.example");
    assert_eq!(
        builder.inspector.sections[0].rows[0].value,
        "builder.example:2222"
    );
    assert!(
        view.networks.is_empty(),
        "one computer alone needs no area around it"
    );
}

/// Specification 25 §5.12: the panel of a computer names what runs on it. Catches a list of counts that
/// the canvas shows anyway, and one that says the state of the computer twice.
#[test]
fn a_computer_names_its_runtimes_and_their_states() {
    let computers = vec![kept("192.168.1.30", "Line PC")];
    let view = view_of(computers, vec![filling()], with_added(plain(), FILLING));
    let line = computer_headed(&view, "Line PC");
    let [runtimes, facts] = line.inspector.sections.as_slice() else {
        panic!("{:?}", line.inspector.sections);
    };
    assert_eq!(runtimes.heading.as_deref(), Some("Runtimes"));
    assert_eq!(pairs(runtimes), [("Filling", "Running")]);
    let labels: Vec<&str> = facts.rows.iter().map(|row| row.label.as_str()).collect();
    for said_elsewhere in ["State", "Runtimes", "Connections"] {
        assert!(!labels.contains(&said_elsewhere), "{labels:?}");
    }
}

/// The computer stays the same item when its first runtime answers, so its panel stays open. Catches
/// a panel that closes at the moment for which the user waited.
#[test]
fn a_computer_stays_itself_when_its_runtime_answers() {
    let computers = || vec![kept("192.168.1.30", "Filling line")];
    let before = view_of(computers(), Vec::new(), plain());
    let host = with_added(plain(), FILLING);
    let silent = unanswered(TargetOrigin::Configured, FILLING);
    let lost = view_of(computers(), vec![silent], host.clone());
    let after = view_of(computers(), vec![filling()], host);
    let id = |view: &DevicesView| computer_headed(view, "Filling line").id.clone();
    assert_eq!((id(&before), id(&lost)), (id(&after), id(&after)));

    let line = computer_headed(&after, "Filling line");
    assert_eq!(line.reachability.word, "Reachable");
    assert_eq!(line.runtimes[0].name, "Filling");
    assert_eq!(line.inspector.about, None);
    assert_eq!(line.vacancy, None, "it has its runtime");
    assert_eq!(
        labels(&line.inspector.primary),
        ["Add runtime"],
        "one more runtime fits there"
    );
    let remove = &line.inspector.secondary[1];
    assert_eq!(remove.label, "Remove from the canvas");
    assert_eq!(payload(remove).1["endpoints"], json!([FILLING]));
    assert_eq!(
        remove.confirm.as_ref().map(|confirm| confirm.text.as_str()),
        Some(
            "Take Filling line and its runtime off the canvas? Nothing changes on the computer \
             itself."
        )
    );
    // Nobody claims more than is known: nothing has answered, and nothing has refused.
    let lost = computer_headed(&lost, "Filling line");
    assert_eq!(lost.reachability.word, "No answer");
    assert_eq!(lost.runtimes[0].state.word, "No answer");
}

/// Specification 25 §5.2: a computer that shows only because of its runtime gets one more runtime in the
/// same way, at the address that the user reaches it at. Catches an installation that would sign in at
/// an address of a network inside the other computer.
#[test]
fn a_computer_that_nobody_kept_gets_one_more_runtime_too() {
    let view = view_of(Vec::new(), vec![filling()], with_added(plain(), FILLING));
    let computer = view
        .computers
        .iter()
        .find(|computer| {
            computer
                .runtimes
                .iter()
                .any(|runtime| runtime.name == "Filling")
        })
        .expect("the computer of the filling line");
    assert_eq!(
        payload(&computer.inspector.primary[0]).1["computer"],
        "192.168.1.30"
    );
    assert_eq!(
        labels(&computer.inspector.secondary)[0],
        "Remove from the canvas"
    );
}

/// Specification 25 §5.2: every runtime has one button that opens the devices for that runtime. Catches one
/// that is there only in a mode of its own, and one that adds to another runtime.
#[test]
fn every_runtime_has_a_plus_for_its_devices() {
    let view = view_of(
        vec![kept("192.168.1.30", "")],
        vec![filling()],
        with_added(plain(), FILLING),
    );
    let here = computer_headed(&view, "This computer");
    assert!(!labels(&here.inspector.secondary).contains(&"Remove"));

    let filling = runtime_named(&view, "Filling");
    assert_eq!(
        (filling.slot.word.as_str(), filling.slot.label.as_str()),
        ("Add device", "Add a device to the runtime Filling")
    );
    assert_eq!(
        filling.slot.actions[0].op,
        Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Add {
                    runtime: Some(filling.id.clone())
                }
            }
        }
    );
    let simulator = runtime_named(&view, "Simulator");
    assert_eq!(simulator.slot.label, "Add a device to the Simulator");
}

/// Specification 25 §5.12: while truST is installed on a computer its frame says so with the step, and starts
/// no second installation; a failure stands there with its reason until the next try. Catches a minute of
/// silence after a click, and a reason that only flashed by.
#[test]
fn an_installation_shows_on_its_computer() {
    let installing = |step: &str, failure: Option<&str>| HostFacts {
        installs: vec![Installation {
            computer: "192.168.1.30".to_owned(),
            chip: None,
            step: step.to_owned(),
            failure: failure.map(str::to_owned),
        }],
        ..plain()
    };
    let computers = || {
        vec![
            kept("192.168.1.30", "Filling line"),
            kept("192.168.1.31", "Capping"),
        ]
    };
    let view = view_of(
        computers(),
        Vec::new(),
        installing("Sending the package", None),
    );
    let line = computer_headed(&view, "Filling line");
    assert_eq!(
        (line.reachability.word.as_str(), line.reachability.live),
        ("Installing truST", true)
    );
    assert_eq!(line.inspector.about.as_deref(), Some("Sending the package"));
    let vacancy = line.vacancy.as_ref().expect("the place of the new runtime");
    assert_eq!(
        (vacancy.state.word.as_str(), vacancy.text.as_deref()),
        ("Installing truST", Some("Sending the package"))
    );
    assert!(vacancy.state.live && vacancy.next.is_none());
    assert_eq!(
        (line.add.enabled, line.add.reason.as_deref()),
        (
            false,
            Some("truST is being installed here. Wait until that is done.")
        )
    );
    let other = computer_headed(&view, "Capping");
    assert_eq!(other.reachability.word, "No runtime yet");

    let why = "The user pi may not use sudo on 192.168.1.30.";
    let view = view_of(computers(), Vec::new(), installing("", Some(why)));
    let line = computer_headed(&view, "Filling line");
    assert_eq!(
        (line.reachability.word.as_str(), line.reachability.tone),
        ("Not installed", Tone::Error)
    );
    let problem = line.inspector.problem.as_ref().expect("the reason");
    assert_eq!(
        (problem.title.as_str(), problem.text.as_deref()),
        ("truST was not installed", Some(why))
    );
    let vacancy = line.vacancy.as_ref().expect("the place of the new runtime");
    assert_eq!(
        (vacancy.state.word.as_str(), vacancy.text.as_deref()),
        ("Not installed", Some(why))
    );
    let again = vacancy.next.as_ref().expect("the step that helps");
    assert_eq!(again.label, "Try again");
    assert_eq!(
        labels(&problem.fix),
        ["Try again", "Close"],
        "the computer stays when the message goes"
    );
    assert!(line.add.enabled && line.add.emphasis == Emphasis::Secondary);
    let [group] = &view.issues.groups[..] else {
        panic!("one item has a problem: {:?}", view.issues.groups);
    };
    let issue = &group.issues[0];
    assert_eq!(
        (group.item.as_ref(), group.item_name.as_str()),
        (Some(&line.id), "Filling line")
    );
    assert_eq!(
        (issue.text.as_str(), issue.detail.as_deref()),
        ("truST was not installed", Some(why))
    );
    assert_eq!(issue.recovery.as_ref(), Some(again));
    assert_eq!(view.summary.problems.word, "1 fault");

    // Trying again changes nothing on a Mac: its user installs truST on it.
    let mac = "This is a Mac, and truST can install itself from here only on Linux. Install truST on that \
               computer itself and start your runtime there. Then add it here by its address.";
    let view = view_of(computers(), Vec::new(), installing("", Some(mac)));
    let line = computer_headed(&view, "Filling line");
    let problem = line.inspector.problem.as_ref().expect("the reason");
    assert_eq!(labels(&problem.fix), ["Open the guide", "Close"]);
    let vacancy = line.vacancy.as_ref().expect("the place of the new runtime");
    assert_eq!(vacancy.next.as_ref(), problem.fix.first());
}

/// Specification 25 §5.2: a list of computers with a mistake hides nothing else. Catches an empty
/// canvas, and one that silently leaves the user's computers out.
#[test]
fn a_list_that_cannot_be_read_is_said() {
    let project_inputs = ProjectInputs {
        computers: Err("devices.toml: expected a table".to_owned()),
        ..open_project()
    };
    let view = project(
        &gathered(project_inputs, Vec::new()),
        &request(plain()),
        None,
        NOW_MS,
    );
    let said: Vec<&str> = view
        .issues
        .groups
        .iter()
        .flat_map(|group| &group.issues)
        .map(|issue| issue.text.as_str())
        .collect();
    assert!(
        said.contains(
            &"The computers of this project could not be read: devices.toml: expected a table"
        ),
        "{said:?}"
    );
    runtime_named(&view, "Simulator");
}
