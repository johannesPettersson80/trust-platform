//! The computers that the user put on the canvas, and the free places where something can be added
//! (specification 25 §5.2).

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
use crate::view::types::{Action, Computer, DevicesView, Op, Pane, Slot, Tone, UiOp};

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

fn slot(computer: &Computer) -> &Slot {
    computer.slot.as_ref().expect("a free place")
}

fn payload(action: &Action) -> (&str, &Value) {
    match &action.op {
        Op::Rust { action, payload } => (action, payload),
        other => panic!("not Rust's: {other:?}"),
    }
}

/// Specification 25 §5.2: a computer goes on the canvas before anything runs there, under the name
/// that the user gave it, with the two ways to get a runtime. Catches a computer that claims to be
/// reachable although nobody asked it, and one that leaves the user without a next step.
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
    assert_eq!(slot(line).label, "Add a runtime on Filling line");
    let both = ["Install truST", "It runs truST already"];
    assert_eq!(labels(&slot(line).actions), both);
    assert_eq!(labels(&line.inspector.primary), both);
    assert_eq!(
        payload(&slot(line).actions[0]),
        (
            "form.open",
            &json!({ "setup": "install", "computer": "192.168.1.30" })
        )
    );
    assert_eq!(
        payload(&slot(line).actions[1]),
        (
            "form.open",
            &json!({ "setup": "connect", "computer": "192.168.1.30" })
        )
    );
    assert_eq!(
        labels(&line.inspector.secondary)[..2],
        ["Edit", "Remove"],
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
        .contains("Install truST"));

    // Without a name it is called by its address, and the port of its SSH server is no part of that.
    let builder = computer_headed(&view, "Computer builder.example");
    assert_eq!(
        builder.inspector.sections[0].rows[0].value,
        "builder.example:2222"
    );
    // The computers of one network stand in one frame, with or without a runtime.
    assert_eq!(view.networks.len(), 1);
    assert_eq!(view.networks[0].label, "Network · 192.168.1.0/24");
    assert_eq!(view.networks[0].computers, std::slice::from_ref(&line.id));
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
    assert_eq!(labels(&line.inspector.primary), Vec::<&str>::new());
    assert_eq!(
        labels(&slot(line).actions).len(),
        2,
        "one more runtime fits there"
    );
    let remove = &line.inspector.secondary[1];
    assert_eq!(remove.label, "Remove");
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

/// Specification 25 §5.2: a computer that shows only because of its runtime has the same place,
/// which names the address that the user reaches it at. Catches an installation that would sign in at
/// an address of a network inside the other computer.
#[test]
fn a_computer_that_nobody_kept_has_a_place_too() {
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
        payload(&slot(computer).actions[0]).1["computer"],
        "192.168.1.30"
    );
    assert_eq!(labels(&computer.inspector.secondary)[0], "Remove");
}

/// This computer's place creates a runtime here and nothing else; the place under a runtime's
/// devices opens the devices for that runtime; the place after the last computer offers computers,
/// chips and runtimes that exist, but not one more on this computer. Catches a plus whose menu offers
/// what does not go there.
#[test]
fn every_place_offers_only_what_goes_there() {
    let view = view_of(
        vec![kept("192.168.1.30", "")],
        vec![filling()],
        with_added(plain(), FILLING),
    );
    let here = computer_headed(&view, "This computer");
    assert_eq!(slot(here).label, "Add a runtime on this computer");
    assert_eq!(labels(&slot(here).actions), ["Runtime on this computer"]);
    assert_eq!(
        payload(&slot(here).actions[0]),
        ("form.open", &json!({ "setup": "local" }))
    );
    assert!(!labels(&here.inspector.secondary).contains(&"Remove"));

    let filling = runtime_named(&view, "Filling");
    assert_eq!(filling.slot.label, "Connect a device to Filling");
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
    assert_eq!(simulator.slot.label, "Connect a device to the Simulator");

    let after = labels(&view.toolbar.slot.actions);
    assert_eq!(after.first(), Some(&"Raspberry Pi or Linux computer"));
    assert!(after.contains(&"ESP32-C6") && after.contains(&"Runtime you already have"));
    assert!(!after.contains(&"Runtime on this computer"));
    let edit = &view.toolbar.edit;
    assert_eq!((edit.edit.as_str(), edit.done.as_str()), ("Edit", "Done"));
}

/// While truST is installed on a computer its card says so with the step, and offers nothing that
/// would start a second installation; a failure stands there with its reason until the next try.
/// Catches a minute of silence after a click, and a reason that only flashed by.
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
    assert_eq!(line.slot, None);
    assert_eq!(line.inspector.primary.len(), 0);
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
    assert_eq!(
        labels(&line.inspector.primary)[0],
        "Install truST",
        "try again"
    );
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
