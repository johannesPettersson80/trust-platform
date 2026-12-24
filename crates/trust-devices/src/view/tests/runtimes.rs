//! A runtime's card and panel: the one word of its state, the buttons that apply in it, what is
//! wrong and what helps (specification 25 §5.1, §5.5, §5.12 and §6.1).

use std::path::PathBuf;

use serde_json::{json, Value};
use trust_runtime::config::fleet_manifest::{FleetStartFailure, PortClash, PortMove, SourcePlace};
use trust_runtime_client::{AuthFailure, TargetProbe, UnknownCertificate};

use super::fixtures::{
    action, answered, attached, computer_headed, configured_project, endpoint, gathered, host,
    keeps_control, managed, open_project, probed, project, report, request, runtime, runtime_named,
    status, unanswered, with_simulator, NOW_MS, PROJECT, SIMULATOR,
};
use crate::controller::Transition;
use crate::gather::{ManagedState, Reach};
use crate::request::{FailedStart, HostFacts, HostTransition, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::{
    Action, DevicesView, Emphasis, HostEffect, ManagedAction, Op, Pane, Problem, RunTarget,
    Runtime, SessionTarget, Tone, UiOp,
};

pub(super) const CELL: &str = "tcp://192.168.10.31:5680";
const PRESS: &str = "tcp://192.168.10.32:5680";

pub(super) fn view(targets: Vec<crate::gather::TargetReport>, host: HostFacts) -> DevicesView {
    project_view(
        &gathered(open_project(), targets),
        &request(host),
        None,
        NOW_MS,
    )
}

/// The view of the runtime `cell` at `CELL` on another computer, which answers `status` with
/// `status`.
pub(super) fn remote(status: Value, host: HostFacts) -> DevicesView {
    let mut cell = runtime("cell", "cell", "connected", Vec::new());
    cell["control_endpoint"] = json!(CELL);
    view(
        vec![answered(
            TargetOrigin::Configured,
            CELL,
            None,
            status,
            report("host:cell", "cell", &["192.168.10.31"], vec![cell]),
        )],
        host,
    )
}

pub(super) fn ids(actions: &[Action]) -> Vec<&str> {
    actions.iter().map(|action| action.id.as_str()).collect()
}

fn rust_action(action: &Action) -> Option<&str> {
    match &action.op {
        Op::Rust { action, .. } => Some(action),
        Op::Host { .. } | Op::Ui { .. } | Op::Search { .. } | Op::Followed { .. } => None,
    }
}

fn effect(action: &Action) -> Option<&HostEffect> {
    match &action.op {
        Op::Host { effect } => Some(effect),
        Op::Rust { .. } | Op::Ui { .. } | Op::Search { .. } | Op::Followed { .. } => None,
    }
}

/// The first primary action: the lifecycle action.
pub(super) fn lifecycle(runtime: &Runtime) -> &Action {
    &runtime.inspector.primary[0]
}

/// The word and tone of a runtime's state.
fn state(runtime: &Runtime) -> (&str, Tone) {
    (runtime.state.word.as_str(), runtime.state.tone)
}

/// What the panel says is wrong with `runtime`.
fn problem(runtime: &Runtime) -> &Problem {
    runtime
        .inspector
        .problem
        .as_ref()
        .unwrap_or_else(|| panic!("a problem of {}", runtime.name))
}

/// The view of a target at `CELL`, called `cell`, that a probe found to be `probe`.
fn found(probe: TargetProbe) -> DevicesView {
    view(
        vec![probed(TargetOrigin::Configured, CELL, Some("cell"), probe)],
        host(RunMode::Online, ""),
    )
}

/// Specification 25 §5.2 and §5.12: the Simulator says what it is for, starts and stops with one button,
/// whatever its state, and its Live Values say what to do first. Catches a Simulator that nobody
/// understands, one that offers Start while it runs, and a filled Stop.
#[test]
fn the_simulator_starts_and_stops() {
    let simulating = || host(RunMode::Simulate, "");
    let stopped = view(Vec::new(), simulating());
    let simulator = runtime_named(&stopped, "Simulator");
    assert_eq!(state(simulator), ("Stopped", Tone::Neutral));
    assert_eq!(
        simulator.inspector.about.as_deref(),
        Some(
            "For trying out your program on this computer. It needs no hardware, and ends when VS Code closes."
        )
    );
    let start = lifecycle(simulator);
    assert_eq!((start.label.as_str(), start.enabled), ("Start", true));
    assert_eq!(start.emphasis, Emphasis::Primary);
    assert_eq!(effect(start), Some(&HostEffect::StartSimulator));
    let values = action(&simulator.inspector.primary, "live_values");
    assert!(!values.enabled);
    assert_eq!(
        values.reason.as_deref(),
        Some("Start the Simulator to see its live values.")
    );
    assert!(
        !simulator.run_target,
        "with one runtime there is nothing to tell apart (specification 25 §5.7)"
    );

    let running = view(Vec::new(), with_simulator(simulating(), false));
    let runs = runtime_named(&running, "Simulator");
    assert_eq!(state(runs), ("Running", Tone::Ok));
    assert_eq!(runs.inspector.about, simulator.inspector.about);
    assert_eq!(runs.sub.as_deref(), Some("Try your program here"));
    let simulator = runs;
    let stop = lifecycle(simulator);
    assert_eq!((stop.label.as_str(), stop.enabled), ("Stop", true));
    assert_eq!(stop.emphasis, Emphasis::Secondary, "Stop is outlined");
    assert_eq!(effect(stop), Some(&HostEffect::StopSimulator));
    let restart = action(&simulator.inspector.secondary, "restart");
    assert_eq!(effect(restart), Some(&HostEffect::RestartSimulator));
    assert_eq!(
        restart.confirm.as_ref().map(|question| question.text.as_str()),
        Some(
            "Its program stops, and the saved project starts from the beginning. Every variable gets its \
             initial value."
        )
    );

    let starting = view(Vec::new(), with_simulator(simulating(), true));
    let simulator = runtime_named(&starting, "Simulator");
    assert_eq!(state(simulator), ("Starting", Tone::Neutral));
    let waiting = lifecycle(simulator);
    assert_eq!((waiting.label.as_str(), waiting.enabled), ("Start", false));
    assert!(waiting.reason.is_some(), "a disabled button says why");
}

/// Specification 25 §5.5: a start that waits for the compiler says so on the card, once and in words
/// that nobody has to look up. Catches a first start that reads `Starting` for a quarter of a minute,
/// and an installation in the background that shows on a runtime nobody starts.
#[test]
fn a_start_that_waits_for_the_compiler_says_so() {
    let preparing = |step: Option<Transition>| {
        let mut facts = host(RunMode::Simulate, "");
        facts.preparing_compiler = true;
        facts.transitions = step
            .map(|step| HostTransition {
                managed: None,
                step,
            })
            .into_iter()
            .collect();
        view(Vec::new(), facts)
    };
    for step in [Transition::Starting, Transition::Restarting] {
        let waiting = preparing(Some(step));
        let simulator = runtime_named(&waiting, "Simulator");
        assert_eq!(state(simulator), ("Preparing compiler", Tone::Neutral));
        assert_eq!(
            simulator.inspector.about.as_deref(),
            Some("This happens once for each version of truST. Then your program starts.")
        );
    }
    for (step, word) in [(Some(Transition::Stopping), "Stopping"), (None, "Stopped")] {
        let other = preparing(step);
        assert_eq!(runtime_named(&other, "Simulator").state.word, word);
    }
}

/// Specification 25 §5.12: a runtime that this computer manages starts and stops its process. A
/// lifecycle that nobody could read is never `Stopped`, and offers no Start that may start a second
/// process. Catches a managed runtime that must be connected first.
#[test]
fn a_managed_runtime_starts_and_stops_its_process() {
    let states = [
        ("cell1", ManagedState::Stopped),
        ("cell2", ManagedState::Running),
        ("cell3", ManagedState::Starting),
        ("cell4", ManagedState::Stopping),
        ("cell5", ManagedState::Unavailable),
    ];
    let view = view(
        states
            .iter()
            .map(|(name, state)| managed(name, "tcp://127.0.0.1:9902", *state, None))
            .collect(),
        host(RunMode::Simulate, ""),
    );
    for (name, word, label, enabled, operation) in [
        ("cell1", "Stopped", "Start", true, ManagedAction::Start),
        ("cell2", "Running", "Stop", true, ManagedAction::Stop),
        ("cell3", "Starting", "Start", false, ManagedAction::Start),
        ("cell4", "Stopping", "Stop", false, ManagedAction::Stop),
        ("cell5", "No answer", "Start", false, ManagedAction::Start),
    ] {
        let runtime = runtime_named(&view, name);
        assert_eq!(runtime.state.word, word, "{name}");
        let button = lifecycle(runtime);
        assert_eq!(
            (button.label.as_str(), button.enabled),
            (label, enabled),
            "{name}"
        );
        assert_eq!(
            effect(button),
            Some(&HostEffect::Managed {
                name: name.to_owned(),
                action: operation,
            }),
            "{name}"
        );
        assert_eq!(button.enabled, button.reason.is_none(), "{name}");
        let all = ids(&runtime.inspector.primary);
        assert!(!all.contains(&"connect"), "{name}: {all:?}");
        assert!(
            ids(&runtime.inspector.secondary).contains(&"logs"),
            "{name}: its log is on this computer"
        );
    }
}

/// Specification 25 §5.1 and §5.12: a managed runtime whose last start failed says why, and leads to
/// what helps: a free port in the place of one that another program holds, or the line of the first
/// error of its program. Catches `Stopped`, as if nobody had pressed Start, and a reason that only a
/// log has.
#[test]
fn a_managed_runtime_that_did_not_start_says_why_and_what_helps() {
    let clash = PortClash {
        control: Some(PortMove {
            taken: 9902,
            free: 9904,
        }),
        web: None,
    };
    let of = |state: ManagedState, ports, failure: Option<FleetStartFailure>| {
        let mut report = managed("cell", "tcp://127.0.0.1:9902", state, None);
        if let Reach::Managed(status) = &mut report.reach {
            status.ports = ports;
        }
        let mut facts = host(RunMode::Simulate, "");
        facts
            .failed_starts
            .extend(failure.map(|failure| FailedStart {
                project: PathBuf::from(PROJECT),
                managed: Some("cell".to_owned()),
                failure,
            }));
        view(vec![report], facts)
    };
    let shown = |view: &DevicesView| {
        let cell = runtime_named(view, "cell");
        let problem = cell.inspector.problem.clone().expect("why it does not run");
        let fixes: Vec<String> = problem.fix.iter().map(|fix| fix.label.clone()).collect();
        let next = cell.next.as_ref().map(|next| &next.label);
        assert_eq!(next, fixes.first(), "the card offers what helps first");
        (cell.state.word.clone(), problem.title, problem.text, fixes)
    };

    // Another runtime answers at its address: nobody has pressed Start yet.
    let view = of(ManagedState::Unavailable, Some(clash), None);
    let (word, title, _, fixes) = shown(&view);
    assert_eq!(
        (word.as_str(), title.as_str()),
        ("Port in use", "Port 9902 is in use")
    );
    assert_eq!(fixes, ["Use a free port", "Start"]);

    let failure = FleetStartFailure::ports(clash);
    let view = of(ManagedState::Stopped, None, Some(failure));
    let (word, title, _, fixes) = shown(&view);
    assert_eq!(
        (word.as_str(), title.as_str()),
        ("Did not start", "Port 9902 is in use")
    );
    assert_eq!(fixes, ["Use a free port", "Start"]);

    let failure = FleetStartFailure {
        place: Some(SourcePlace {
            file: "src/main.st".to_owned(),
            line: 12,
        }),
        ..FleetStartFailure::because("undefined variable 'Cuont'")
    };
    let view = of(ManagedState::Stopped, None, Some(failure));
    let (_, title, text, fixes) = shown(&view);
    assert_eq!(title, "Your program has an error");
    assert_eq!(
        text.as_deref(),
        Some("main.st, line 12: undefined variable 'Cuont'")
    );
    assert_eq!(fixes, ["Open file", "Start"]);

    let failure = FleetStartFailure::because("invalid config: Speed is no variable");
    let view = of(ManagedState::Stopped, None, Some(failure));
    let (_, title, text, fixes) = shown(&view);
    assert_eq!(title, "It did not start");
    assert_eq!(
        text.as_deref(),
        Some("invalid config: Speed is no variable")
    );
    assert_eq!(fixes, ["Start", "Show log"]);
}

/// Specification 25 §5.12: the Simulator says the same of a failed start as a runtime does. Catches
/// `Compile failed — 1 error`, which leaves the user to find the line, and a card that says `Stopped`
/// as if nobody had pressed Start.
#[test]
fn a_simulator_whose_program_has_an_error_leads_to_it() {
    let mut facts = host(RunMode::Simulate, "");
    facts.failed_starts.push(FailedStart {
        project: PathBuf::from(PROJECT),
        managed: None,
        failure: FleetStartFailure {
            place: Some(SourcePlace {
                file: "src/main.st".to_owned(),
                line: 15,
            }),
            ..FleetStartFailure::because("undefined identifier 'Cuont'")
        },
    });
    let view = view(Vec::new(), facts);
    let simulator = runtime_named(&view, "Simulator");
    assert_eq!(state(simulator).0, "Did not start");
    let problem = problem(simulator);
    assert_eq!(problem.title, "Your program has an error");
    assert_eq!(
        problem.text.as_deref(),
        Some("main.st, line 15: undefined identifier 'Cuont'")
    );
    let [show, start] = problem.fix.as_slice() else {
        panic!("two ways on: {:?}", problem.fix);
    };
    assert_eq!(
        effect(show),
        Some(&HostEffect::OpenDocument {
            // Windows joins with a backslash.
            path: PathBuf::from(PROJECT)
                .join("src/main.st")
                .display()
                .to_string(),
            line: Some(15),
        })
    );
    assert_eq!(effect(start), Some(&HostEffect::StartSimulator));
}

/// Specification 25 §5.1: the window has one Simulator, and its workspace may hold several projects.
/// Catches a Simulator that says `Running` on the canvas of a project whose program it does not run.
#[test]
fn a_simulator_that_runs_another_project_says_so() {
    let of = |program: &str| {
        let mut facts = with_simulator(host(RunMode::Simulate, ""), false);
        if let Some(simulator) = &mut facts.simulator {
            simulator.program = Some(PathBuf::from(program));
        }
        view(Vec::new(), facts)
    };
    let own = of(&format!("{PROJECT}/src/config.st"));
    assert_eq!(state(runtime_named(&own, "Simulator")).0, "Running");

    let other = of("/home/u/other/src/config.st");
    let simulator = runtime_named(&other, "Simulator");
    assert_eq!(state(simulator).0, "Stopped");
    assert_eq!(
        simulator.inspector.about.as_deref(),
        Some("It runs another project now. Start runs this one instead.")
    );
    let start = lifecycle(simulator);
    assert_eq!(effect(start), Some(&HostEffect::RestartSimulator));
    assert_eq!(
        start
            .confirm
            .as_ref()
            .map(|question| question.text.as_str()),
        Some("Start this project on the Simulator? The other project that it runs now stops."),
        "it ends a program that the user may need"
    );
}

/// Specification 25 §5.12 and specification 10 (RETAIN). Catches a question that promises kept values for a
/// runtime that saves none.
#[test]
fn a_restart_says_what_becomes_of_the_values() {
    for (retains, promise) in [
        (true, "RETAIN variables keep their values"),
        (
            false,
            "RETAIN variables too, because this runtime does not save them",
        ),
    ] {
        let mut report = managed(
            "cell",
            "tcp://127.0.0.1:9902",
            ManagedState::Running,
            Some((
                status("running", "admin"),
                report(
                    "host:pi",
                    "pi",
                    &["127.0.0.1"],
                    vec![runtime("cell", "cell", "connected", Vec::new())],
                ),
            )),
        );
        if let Reach::Managed(status) = &mut report.reach {
            status.retains = retains;
        }
        let view = view(vec![report], host(RunMode::Online, ""));
        let cell = runtime_named(&view, "cell");
        let restart = action(&cell.inspector.secondary, "restart");
        let question = &restart.confirm.as_ref().expect("a question").text;
        assert!(question.contains(promise), "{question}");
    }
}

/// Specification 25 §5.12: a runtime that answers shows the one of Start and Stop that applies, then
/// Live Values, the transfer of the program and Debug; Connect is a smaller button, as nothing of
/// these needs it first. Catches a Connect in front of everything, and a program that can be
/// started or stopped only after it.
#[test]
fn a_runtime_that_answers_is_used_without_connecting_first() {
    for (answer, word, tone, first) in [
        ("running", "Running", Tone::Ok, "program_stop"),
        ("stopped", "Stopped", Tone::Neutral, "program_start"),
    ] {
        let view = remote(status(answer, "admin"), host(RunMode::Online, ""));
        let cell = runtime_named(&view, "cell");
        assert_eq!((cell.state.word.as_str(), cell.state.tone), (word, tone));
        assert_eq!(
            ids(&cell.inspector.primary),
            [first, "live_values", "transfer", "debug"],
            "{answer}"
        );
        assert_eq!(cell.inspector.problem, None, "{answer}");
        let connect = action(&cell.inspector.secondary, "connect");
        assert_eq!(connect.emphasis, Emphasis::Secondary);
        assert_eq!(
            effect(connect),
            Some(&HostEffect::Connect {
                endpoint: CELL.to_owned(),
                label: "cell".to_owned(),
            })
        );
        // The bar's own controls act on the run target, so they name it with its address.
        let target = RunTarget {
            id: CELL.to_owned(),
            endpoint: Some(CELL.to_owned()),
            label: "cell".to_owned(),
        };
        let transfer = if answer == "running" {
            "onlineChange"
        } else {
            "download"
        };
        for (id, control) in [("transfer", transfer), ("debug", "debug")] {
            assert_eq!(
                effect(action(&cell.inspector.primary, id)),
                Some(&HostEffect::Control {
                    target: target.clone(),
                    control: control.to_owned(),
                }),
                "{answer} {id}"
            );
        }
    }
    // Live Values connects by itself, and does not once VS Code is connected.
    let live_values = |host: HostFacts| {
        let view = remote(status("running", "admin"), host);
        let runtime = runtime_named(&view, "cell");
        effect(action(&runtime.inspector.primary, "live_values")).cloned()
    };
    assert_eq!(
        live_values(host(RunMode::Online, "")),
        Some(HostEffect::OpenLiveValues {
            connect: Some(SessionTarget {
                endpoint: CELL.to_owned(),
                label: "cell".to_owned(),
            })
        })
    );
    assert_eq!(
        live_values(attached(host(RunMode::Online, ""), CELL)),
        Some(HostEffect::OpenLiveValues { connect: None })
    );
}

/// Specification 25 §5.12: while VS Code is connected to a runtime, Disconnect takes Connect's place
/// and ends only that session. Catches a Disconnect that stops the program.
#[test]
fn a_connected_runtime_can_be_disconnected() {
    let view = remote(
        status("running", "admin"),
        attached(host(RunMode::Online, ""), CELL),
    );
    let secondary = &runtime_named(&view, "cell").inspector.secondary;
    assert!(!ids(secondary).contains(&"connect"));
    assert_eq!(
        effect(action(secondary, "disconnect")),
        Some(&HostEffect::Disconnect {
            endpoint: CELL.to_owned()
        })
    );
}

/// Specification 25 §5.5: a runtime's state is its own program's, and a device in trouble shows as a
/// problem of the runtime beside it. The line controller runs while its Modbus drive does not
/// answer: it reads `Running` and keeps its Stop, and its panel names the drive and opens it.
/// Catches a runtime that reads `Error` for a cable that is unplugged, and that then loses its Stop.
#[test]
fn a_broken_device_never_hides_that_the_program_runs() {
    let mut drive = endpoint("cell", "modbus_tcp", "Conveyor drive", "error");
    drive["detail"] = json!("Driver faulted: no answer from 192.168.10.61:502");
    let mut cell = runtime("cell", "cell", "error", vec![drive]);
    cell["control_endpoint"] = json!(CELL);
    let view = view(
        vec![answered(
            TargetOrigin::Configured,
            CELL,
            None,
            status("running", "admin"),
            report("host:cell", "cell", &["192.168.10.31"], vec![cell]),
        )],
        host(RunMode::Online, ""),
    );
    let cell = runtime_named(&view, "cell");
    assert_eq!(state(cell), ("Running", Tone::Ok));
    assert_eq!(lifecycle(cell).id, "program_stop");
    let trouble = problem(cell);
    assert_eq!(
        (trouble.title.as_str(), trouble.tone),
        ("Conveyor drive needs attention", Tone::Error)
    );
    assert_eq!(trouble.text.as_deref(), Some("The device does not answer"));
    assert_eq!(
        trouble.fix[0].op,
        Op::Ui {
            ui: UiOp::Focus {
                item: cell.connections[0].id.clone()
            }
        },
        "its button shows the device"
    );
    assert_eq!(view.summary.running, 1);
}

/// Specification 25 §5.12: a runtime that nothing reaches says so, says what to check and offers the
/// one thing that helps. Catches a dead end: a state without a reason, or a greyed button as the
/// only choice.
#[test]
fn a_runtime_that_does_not_answer_says_what_to_check() {
    let gone = found(TargetProbe::Unreachable);
    let cell = runtime_named(&gone, "cell");
    assert_eq!(state(cell), ("Not reachable", Tone::Warning));
    let trouble = problem(cell);
    assert_eq!(trouble.title, "Nothing answers at 192.168.10.31:5680");
    assert_eq!(
        trouble.text.as_deref(),
        Some(
            "Check that it is switched on, that its network cable or Wi-Fi works, and that the \
             address is right. It is asked again by itself."
        )
    );
    let retry = action(&trouble.fix, "try_again");
    assert!(retry.enabled);
    assert_eq!(retry.op, Op::Ui { ui: UiOp::Refresh });
    assert!(
        cell.inspector.primary.is_empty(),
        "what helps stands beside the reason, once: {:?}",
        ids(&cell.inspector.primary)
    );
    let computer = computer_headed(&gone, "Computer 192.168.10.31");
    assert_eq!(
        (
            computer.reachability.word.as_str(),
            computer.reachability.tone
        ),
        ("Not reachable", Tone::Warning)
    );
}

/// Specification 25 §5.12: a runtime that asks for its token says where the token is and asks for it.
/// Catches `authentication failed` without a way on, and a wrong token that reads as a missing one.
#[test]
fn a_runtime_that_asks_for_its_token_offers_to_enter_it() {
    for (failure, title) in [
        (
            AuthFailure::Missing,
            "This runtime asks for its access token",
        ),
        (
            AuthFailure::Rejected,
            "The saved access token does not fit this runtime",
        ),
    ] {
        let view = found(TargetProbe::AuthFailed(failure));
        let cell = runtime_named(&view, "cell");
        assert_eq!(state(cell), ("Login required", Tone::Warning));
        let trouble = problem(cell);
        assert_eq!(trouble.title, title);
        assert!(
            trouble
                .text
                .as_deref()
                .is_some_and(|text| text.contains("auth_token") && text.contains("runtime.toml")),
            "it says where the token is: {:?}",
            trouble.text
        );
        let enter = &trouble.fix[0];
        assert_eq!(
            (enter.label.as_str(), enter.emphasis),
            ("Enter token", Emphasis::Primary)
        );
        assert_eq!(
            effect(enter),
            Some(&HostEffect::PromptToken {
                endpoint: CELL.to_owned()
            })
        );
    }
}

/// Specification 25 §5.12: a runtime that nobody has given an address asks for the address; one with
/// an address that nobody has asked yet offers Add. Catches a greyed Add.
#[test]
fn a_runtime_that_was_never_asked_offers_the_next_step() {
    let view = cell_naming_press(status("running", "admin"), "connected");
    let press = runtime_named(&view, "press");
    let add = lifecycle(press);
    assert_eq!((add.id.as_str(), add.enabled), ("add", true));
    assert_eq!(add.emphasis, Emphasis::Primary);

    let mut topology = report(
        "host:cell",
        "cell",
        &["192.168.10.31"],
        vec![runtime("cell", "cell", "connected", Vec::new())],
    );
    topology["hosts"]
        .as_array_mut()
        .expect("hosts")
        .push(json!({
            "host_id": "host:discovery:seen", "hostname": "seen", "arch": "", "os": "",
            "ips": ["192.168.10.31"], "containers": [], "source": "discovery",
            "runtimes": [{
                "runtime_id": "runtime:seen", "name": "seen", "mode": "unknown", "cycle_ms": 0,
                "health": "unknown", "detail": "Seen by discovery.", "endpoints": [],
                "source": "discovery",
            }],
        }));
    let view = super::runtimes::view(
        vec![answered(
            TargetOrigin::Configured,
            CELL,
            None,
            status("running", "admin"),
            topology,
        )],
        host(RunMode::Simulate, ""),
    );
    let seen = runtime_named(&view, "seen");
    assert_eq!(seen.state.word, "Not connected");
    let address = lifecycle(seen);
    assert_eq!(
        (address.label.as_str(), address.enabled),
        ("Enter address", true)
    );
    assert_eq!(
        address.op,
        Op::Rust {
            action: "form.open".to_owned(),
            payload: json!({
                "setup": "runtime", "computer": "192.168.10.31", "prefill": { "label": "seen" },
            }),
        }
    );
}

/// Specification 25 §5.12: the card itself offers the one step that comes next. Catches a card without
/// a way on, one that repeats Debug, and a step that would hide what must be read first: the
/// certificate to compare, or what stopped the program.
#[test]
fn the_card_offers_the_step_that_comes_next() {
    let next = |view: &DevicesView, name: &str| {
        runtime_named(view, name)
            .next
            .as_ref()
            .map(|next| next.label.clone())
    };
    let simulating = || host(RunMode::Simulate, "");
    assert_eq!(
        next(&view(Vec::new(), simulating()), "Simulator").as_deref(),
        Some("Start")
    );
    // While it starts, the button that was pressed stays, and cannot be pressed again (§5.5).
    for (starting, step) in [(true, ("Start", false)), (false, ("Stop", true))] {
        let started = view(Vec::new(), with_simulator(simulating(), starting));
        let shown = runtime_named(&started, "Simulator").next.as_ref();
        let shown = shown.map(|next| (next.label.as_str(), next.enabled));
        assert_eq!(shown, Some(step), "starting: {starting}");
    }
    let online = || host(RunMode::Online, "");
    for (state, step) in [
        ("running", Some("Stop")),
        ("stopped", Some("Start")),
        ("faulted", Some("Restart")),
    ] {
        let view = remote(keeps_control(status(state, "admin")), online());
        assert_eq!(next(&view, "cell").as_deref(), step, "{state}");
    }
    // Nothing here could start this one again: its button is grey and says why, and no `Stop` stands in for it.
    let ended = remote(status("faulted", "admin"), online());
    let shown = runtime_named(&ended, "cell").next.as_ref();
    let shown = shown.expect("the button of `Fault`");
    assert_eq!((shown.label.as_str(), shown.enabled), ("Restart", false));
    assert!(shown.reason.is_some(), "a grey button says why");
    let certificate = UnknownCertificate::new(&"ab".repeat(32), false).expect("a sum");
    for (probe, step) in [
        (
            TargetProbe::AuthFailed(AuthFailure::Missing),
            Some("Enter token"),
        ),
        (TargetProbe::UnknownCertificate(certificate), None),
        (TargetProbe::Unreachable, None),
    ] {
        let view = found(probe.clone());
        assert_eq!(next(&view, "cell").as_deref(), step, "{probe:?}");
    }
    let named = cell_naming_press(status("running", "admin"), "connected");
    assert_eq!(next(&named, "press").as_deref(), Some("Add"));
}

/// Specification 25 §5.12 and specification 11, "Identify": Identify is offered for a runtime that
/// answered. It needs the Operator role, so that a Viewer connection sees it disabled with the
/// reason. Catches an Identify enabled below its role, and one for a runtime that cannot be asked.
#[test]
fn identify_needs_an_answer_and_the_operator_role() {
    let operator = remote(status("running", "operator"), host(RunMode::Online, ""));
    let cell = runtime_named(&operator, "cell");
    let identify = action(&cell.inspector.secondary, "identify");
    assert!(identify.enabled);
    assert_eq!(rust_action(identify), Some("runtime.identify"));
    let Op::Rust { payload, .. } = &identify.op else {
        panic!("Identify is a Rust action: {:?}", identify.op);
    };
    assert_eq!(
        payload,
        &json!({ "runtime": cell.id.as_str() }),
        "the payload names the runtime and shows no address"
    );

    let viewer = remote(status("running", "viewer"), host(RunMode::Online, ""));
    let identify = action(
        &runtime_named(&viewer, "cell").inspector.secondary,
        "identify",
    );
    assert!(!identify.enabled);
    assert_eq!(
        identify.reason.as_deref(),
        Some("Identify needs the Operator role; this connection has the Viewer role.")
    );

    let gone = found(TargetProbe::Unreachable);
    assert!(!ids(&runtime_named(&gone, "cell").inspector.secondary).contains(&"identify"));
}

/// Specification 25 §5.12: a runtime that the user added can be removed again, after a question;
/// nothing else can be. Catches a Remove of the project's own runtime.
#[test]
fn only_a_runtime_that_was_added_can_be_removed() {
    let mut facts = host(RunMode::Online, "");
    facts.settings.additional_endpoints = vec![CELL.to_owned()];
    let added = view(
        vec![probed(
            TargetOrigin::Configured,
            CELL,
            Some("cell"),
            TargetProbe::Unreachable,
        )],
        facts,
    );
    let remove = action(&runtime_named(&added, "cell").inspector.secondary, "remove");
    assert_eq!(rust_action(remove), Some("runtime.remove"));
    assert_eq!(remove.emphasis, Emphasis::Danger);
    assert!(remove.confirm.is_some(), "it asks first");
    for runtime in added
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
    {
        assert_eq!(
            ids(&runtime.inspector.secondary).contains(&"remove"),
            runtime.name == "cell",
            "{}",
            runtime.name
        );
    }
}

/// Specification 25 §5.11: the right-click menu has what the panel's buttons have, after Add.
/// Catches a menu that knows less than the panel, or a dead entry.
#[test]
fn the_context_menu_has_the_buttons_of_the_panel() {
    let view = remote(status("running", "admin"), host(RunMode::Online, ""));
    let cell = runtime_named(&view, "cell");
    assert_eq!(
        ids(&cell.context_menu),
        [
            "add",
            "program_stop",
            "live_values",
            "transfer",
            "debug",
            "set_run_target"
        ]
    );
    assert_eq!(
        cell.context_menu[0].op,
        Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Add {
                    runtime: Some(cell.id.clone()),
                },
            },
        },
        "it opens + Add for the runtime, without choosing a protocol"
    );
}

/// The inspector names the update a runtime and this tool need when their truST versions differ
/// (specification 25 §5.12, specification 34 TARGET-05; the tests' tool is truST 0.24.75): a
/// runtime at 0.24.70 is to be updated to 0.24.75, a runtime at 0.25.0 asks for this computer's
/// truST to be updated, both in the warning tone, and a runtime at 0.24.75 needs nothing. Catches
/// an update named the wrong way, which would offer an older truST to a newer runtime, and an
/// update for a runtime of the same release.
#[test]
fn the_inspector_names_the_update_a_different_version_needs() {
    for (version, expected) in [
        ("0.24.70", Some("Update this runtime to truST 0.24.75")),
        ("0.25.0", Some("Update truST on this computer to 0.25.0")),
        ("0.24.75", None),
    ] {
        let mut answer = status("running", "admin");
        answer["version"] = json!(version);
        let view = remote(answer, host(RunMode::Online, ""));
        let cell = runtime_named(&view, "cell");
        let tile = cell
            .inspector
            .tiles
            .iter()
            .find(|tile| tile.label == "truST version")
            .expect("the tile of the version");
        assert_eq!(tile.value, version);
        assert_eq!(
            (tile.note.as_deref(), tile.tone),
            expected.map_or((Some("Up to date"), Some(Tone::Ok)), |update| (
                Some(update),
                Some(Tone::Warning)
            )),
            "{version}"
        );
    }
}

/// The view of `cell` at `CELL`, which answers `status` with `answer` and whose `fleet.topology`
/// also names the runtime `press` at `PRESS` with `health`, which nothing asks.
fn cell_naming_press(answer: Value, health: &str) -> DevicesView {
    let mut cell = runtime("cell", "cell", "connected", Vec::new());
    cell["control_endpoint"] = json!(CELL);
    let mut press = runtime("press", "press", health, Vec::new());
    press["control_endpoint"] = json!(PRESS);
    view(
        vec![answered(
            TargetOrigin::Configured,
            CELL,
            None,
            answer,
            report("host:cell", "cell", &["192.168.10.31"], vec![cell, press]),
        )],
        host(RunMode::Online, ""),
    )
}

/// Specification 25 §5.5: a runtime runs only when its `status` says so. `press` is named only by
/// `cell`'s `fleet.topology`, and nothing asked it: whatever health that report gives it, it reads
/// `Not connected`, in the neutral tone, and the summary counts only `cell`. Catches a card worded by the health, which shows a PLC that nobody asked as a green
/// `Running`.
#[test]
fn a_runtime_that_nobody_asked_is_never_running_or_stopped() {
    for health in ["connected", "configured_policy", "error", "pending"] {
        let view = cell_naming_press(status("running", "admin"), health);
        let press = runtime_named(&view, "press");
        assert_eq!(state(press), ("Not connected", Tone::Neutral), "{health}");
        assert!(!press.state.live, "{health}");
        assert_eq!(view.summary.running, 1, "{health}");
    }
}

/// Specification 25 §5.5: only the program state of a `status` answer proves what a runtime's
/// program does. `cell` answers `status` without a `state`: it reads `Unknown` and is not
/// counted as running. Catches an answer taken as proof that the program runs.
#[test]
fn a_status_answer_without_a_program_state_proves_nothing() {
    let mut answer = status("running", "admin");
    answer
        .as_object_mut()
        .expect("a status answer is an object")
        .remove("state");
    let view = remote(answer.clone(), host(RunMode::Online, ""));
    let cell = runtime_named(&view, "cell");
    assert_eq!(state(cell), ("Unknown", Tone::Neutral));
    assert_eq!(cell.next, None, "§5.5 gives `Unknown` no button");
    assert_eq!(view.summary.running, 0);

    // It is no other for a runtime of this computer, whose process runs.
    let endpoint = "tcp://127.0.0.1:9902";
    let mut line = runtime("line", "line", "connected", Vec::new());
    line["control_endpoint"] = json!(endpoint);
    let told = report("host:line-pc", "line-pc", &["127.0.0.1"], vec![line]);
    let own = managed(
        "line",
        endpoint,
        ManagedState::Running,
        Some((answer, told)),
    );
    let view = self::view(vec![own], host(RunMode::Simulate, ""));
    let line = runtime_named(&view, "line");
    assert_eq!(state(line), ("Unknown", Tone::Neutral));
    assert_eq!(line.next, None);
}

/// Specification 25 §5.1 and §5.6: the project's run target that does not answer keeps its place and the
/// devices of the project, says why it cannot be used, and the Simulator stands beside it, so that there is
/// always a way back. Catches a run target that disappears, one that reads `Stopped`, and a project that can
/// run nowhere once its PLC is off.
#[test]
fn a_run_target_that_does_not_answer_stays_with_the_simulator_beside_it() {
    for (target, word) in [
        (
            probed(TargetOrigin::Project, CELL, None, TargetProbe::Unreachable),
            "Not reachable",
        ),
        (
            probed(
                TargetOrigin::Project,
                CELL,
                None,
                TargetProbe::AuthFailed(AuthFailure::Rejected),
            ),
            "Login required",
        ),
        (unanswered(TargetOrigin::Project, CELL), "No answer"),
    ] {
        let view = project_view(
            &gathered(project(configured_project()), vec![target]),
            &request(host(RunMode::Online, CELL)),
            None,
            NOW_MS,
        );
        let target = runtime_named(&view, "Runtime");
        assert_eq!(target.state.word, word);
        assert_eq!(target.connections.len(), 1, "{word}: its device stays");
        let simulator = runtime_named(&view, "Simulator");
        assert_eq!(simulator.state.word, "Stopped", "{word}");
        assert!(
            ids(&simulator.inspector.secondary).contains(&"set_run_target"),
            "{word}: the way back to the simulator"
        );
    }
}

/// Specification 25 §5.12: what a runtime tells about itself in tiles: its cycle and how long it
/// runs. A connection that may do everything is not worth a word. Catches a panel that hides them
/// among settings.
#[test]
fn a_running_runtime_shows_its_cycle_and_how_long_it_runs() {
    let view = remote(status("running", "admin"), host(RunMode::Online, ""));
    let cell = runtime_named(&view, "cell");
    let tiles: Vec<(&str, &str, Option<&str>)> = cell
        .inspector
        .tiles
        .iter()
        .map(|tile| {
            (
                tile.label.as_str(),
                tile.value.as_str(),
                tile.note.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        tiles,
        [
            ("Cycle", "4.2 ms", Some("Longest 4.9 ms")),
            // 22,440 s are 6 h 14 min.
            ("Up for", "6 h 14 min", Some("No faults")),
        ]
    );
}

/// Specification 25 §5.12: how long a program is up stands with its faults. A runtime counts none before the
/// first cycle. Catches `No faults` beside the state `Fault`, of a program whose start failed.
#[test]
fn a_program_that_stands_in_fault_has_one() {
    let said = |state: &str, faults: u64| {
        let mut answer = keeps_control(status(state, "admin"));
        answer["metrics"]["faults"] = json!(faults);
        let view = remote(answer, host(RunMode::Online, ""));
        let tiles = &runtime_named(&view, "cell").inspector.tiles;
        let up_for = tiles.iter().find(|tile| tile.label == "Up for").unwrap();
        up_for.note.clone().unwrap()
    };
    assert_eq!(said("faulted", 0), "1 fault");
    assert_eq!(said("faulted", 3), "3 faults");
    assert_eq!(said("running", 0), "No faults");
    assert_eq!(said("running", 1), "1 fault");
}

/// A runtime that keeps its control connection answers while its program is stopped. Catches a stopped
/// program with a cycle of 0 ms that has been up for hours: that is the time of the runtime's process.
#[test]
fn a_stopped_program_has_no_cycle_and_no_time() {
    let labels = |state: &str| -> Vec<String> {
        let mut answer = keeps_control(status(state, "admin"));
        answer["version"] = json!("0.47.1");
        let view = remote(answer, host(RunMode::Online, ""));
        let tiles = &runtime_named(&view, "cell").inspector.tiles;
        tiles.iter().map(|tile| tile.label.clone()).collect()
    };
    for state in ["running", "paused", "faulted"] {
        assert_eq!(
            labels(state),
            ["Cycle", "Up for", "truST version"],
            "{state}"
        );
    }
    for state in ["stopped", "ready", "boot"] {
        assert_eq!(labels(state), ["truST version"], "{state}");
    }
}

/// The simulator that answers under the project's resource name keeps the name `Simulator`, and its
/// Stop ends the debug session that runs it. Catches a second card for the same simulator.
#[test]
fn a_simulator_that_answers_is_one_card() {
    let mut simulator = runtime("RESOURCE", "RESOURCE", "simulate", Vec::new());
    simulator["control_endpoint"] = json!(SIMULATOR);
    let view = view(
        vec![answered(
            TargetOrigin::Simulator,
            SIMULATOR,
            None,
            keeps_control(status("running", "admin")),
            report("host:line-pc", "line-pc", &["127.0.0.1"], vec![simulator]),
        )],
        with_simulator(host(RunMode::Simulate, ""), false),
    );
    let names: Vec<&str> = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .map(|runtime| runtime.name.as_str())
        .collect();
    assert_eq!(names, ["Simulator"]);
    assert_eq!(
        effect(lifecycle(runtime_named(&view, "Simulator"))),
        Some(&HostEffect::StopSimulator)
    );
}
