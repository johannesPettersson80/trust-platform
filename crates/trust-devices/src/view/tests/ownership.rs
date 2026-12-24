//! Which runtimes have the open project (specification 25 §5.6, "Which runtimes have the open project"),
//! seen on their cards: the devices of the project's files, and the folder that a change goes into (§5.9).

use std::path::PathBuf;

use serde_json::{json, Value};
use trust_runtime::search::project_choices::{device_checksum, Elsewhere};
use trust_runtime_client::{AuthFailure, ControlError, TargetProbe};

use super::fixtures::{
    answered, configured_project, endpoint, gathered, host, keeps_control, probed, project, report,
    request, runtime, runtime_named, status, unanswered, with_simulator, CONFIGURED_CONTROL,
    NOW_MS, PROJECT, SIMULATOR,
};
use super::runtimes::CELL;
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::{HostFacts, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::DevicesView;

/// The program that Packing got from here.
const OURS: &str = "2a6cc7a8b38746a8bd74934d5d2fd81c970684684d5ba7a6048129874059bbc2";
/// A program that somebody else installed.
const THEIRS: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// What the project remembers of Packing: it got the program `OURS`, whose resource is `resource`.
fn got(resource: &str) -> Elsewhere {
    Elsewhere {
        address: CELL.to_owned(),
        resource: resource.to_owned(),
        program: OURS.to_owned(),
        devices: Vec::new(),
    }
}

/// The open project, whose files hold the resource `resource` with the Modbus device `Conveyor`, and which
/// is for the runtimes `known`.
fn line(resource: &str, known: Vec<Elsewhere>) -> ProjectInputs {
    let mut files = configured_project();
    let own = &mut files["hosts"][0]["runtimes"][0];
    own["runtime_id"] = json!(resource);
    own["name"] = json!(resource);
    let [connection, device, line] = conveyor(resource, "configured_policy");
    own["endpoints"] = json!([connection]);
    files["external"] = json!([device]);
    files["links"] = json!([line]);
    ProjectInputs {
        runtimes: known,
        ..project(files)
    }
}

/// The Modbus device `Conveyor` of the runtime `resource`: its connection, the device and the line between
/// them, as a report has them (specification 11 §6.12). Each names the runtime.
fn conveyor(resource: &str, health: &str) -> [Value; 3] {
    const ADDRESS: &str = "127.0.0.1:1502";
    let mut connection = endpoint(resource, "modbus_tcp", "Conveyor", health);
    connection["address"] = json!(ADDRESS);
    let device = json!({
        "id": format!("external:modbus:{ADDRESS}"), "kind": "device", "direction": "outbound",
        "name": format!("Modbus TCP {ADDRESS}"), "via_protocol": ["modbus_tcp"], "source": "config",
    });
    let line = json!({
        "id": format!("link:modbus_tcp:client:endpoint-{resource}-modbus_tcp:external"),
        "from": connection["id"], "to": device["id"], "protocol": "modbus_tcp", "role": "client",
        "direction": "outbound", "same_host": false, "status": health, "secure": false,
    });
    [connection, device, line]
}

/// The picture that the runtime on the computer `packing-line` gives of itself while it calls its resource
/// `resource`. One that has the program of this project reports its device itself.
fn picture(resource: &str, has_ours: bool) -> Value {
    let mut own = runtime(resource, resource, "connected", Vec::new());
    own["control_endpoint"] = json!(CELL);
    let mut devices = json!([]);
    let mut lines = json!([]);
    if has_ours {
        let [connection, device, line] = conveyor(resource, "connected");
        own["endpoints"] = json!([connection]);
        devices = json!([device]);
        lines = json!([line]);
    }
    let mut picture = report(
        "host:packing-line",
        "packing-line",
        &["192.168.10.31"],
        vec![own],
    );
    picture["external"] = devices;
    picture["links"] = lines;
    picture
}

/// Packing, of truST `version`, in `state` with the resource `resource`. `installed` is what `program.active`
/// says of a stopped one, which has the devices of its program too.
fn packing(
    origin: TargetOrigin,
    version: &str,
    state: &str,
    resource: &str,
    installed: Option<Value>,
) -> TargetReport {
    let mut answer = keeps_control(status(state, "admin"));
    answer["resource"] = json!(resource);
    answer["version"] = json!(version);
    let has_ours = match &installed {
        Some(active) => active["program_sha256"] == OURS,
        None => resource != "Press",
    };
    let picture = picture(resource, has_ours);
    let mut packing = answered(origin, CELL, Some("Packing"), answer, picture);
    packing.live.program = installed.map(|active| Ok(json!({ "active": active })));
    packing
}

fn installed(program: &str) -> Value {
    json!({ "sequence": 3, "program_sha256": program })
}

fn view_of(project: ProjectInputs, targets: Vec<TargetReport>, host: HostFacts) -> DevicesView {
    project_view(&gathered(project, targets), &request(host), None, NOW_MS)
}

/// The devices of the runtime `name`, and whether its settings are in the open project.
fn shown(view: &DevicesView, name: &str) -> (Vec<String>, bool) {
    let runtime = runtime_named(view, name);
    let devices: Vec<String> = runtime
        .connections
        .iter()
        .map(|device| device.name.clone())
        .collect();
    // Its own devices stand under it, and one that another runtime of its computer uses too stands under both.
    let used = view.shared.iter().filter(|shared| {
        let mut wires = shared.wires.iter();
        wires.any(|wire| wire.runtime == runtime.id)
    });
    let branches = runtime
        .branches
        .iter()
        .chain(used.map(|shared| &shared.branch));
    let cards = branches.flat_map(|branch| &branch.cards);
    let drawn: Vec<&str> = cards.map(|card| card.name.as_str()).collect();
    assert_eq!(drawn, devices, "each device is one card, with its own name");
    let here = runtime.folder.as_deref() == Some(PathBuf::from(PROJECT).as_path());
    assert_eq!(runtime.folder.is_some(), here, "no other project is open");
    (devices, here)
}

/// Every row says what the runtime Packing answers, and whether it has the open project then. A runtime with
/// it shows the device of the project's files, and a new device goes into them; one without it shows nothing
/// of them. Wrong behaviour caught: the real case of 24 December 2026, where a runtime got the project with
/// `Download` and `+ Add device` said that its project is not on this computer, before its start as after
/// it; its device twice, from the runtime and from the files, while the runtime does not go by the name of the
/// project's resource; a program of somebody else that gets the devices of this project; and a project that
/// loses its runtimes when its resource gets another name.
#[test]
fn a_runtime_that_got_its_program_from_here_has_the_project() {
    let added = TargetOrigin::Configured;
    let mut without_a_picture = packing(added, "0.49.0", "running", "Main", None);
    without_a_picture.live.topology = Some(Err(ControlError::Refused {
        error: "unsupported request".to_owned(),
        code: None,
        result: None,
    }));
    let silent = |resource: &str| {
        let mut packing = probed(added, CELL, Some("Packing"), TargetProbe::Unreachable);
        packing.live.topology = Some(Ok(picture(resource, resource != "Press")));
        packing
    };
    let mut never_answered = unanswered(added, CELL);
    never_answered.target.label = Some("Packing".to_owned());
    let running =
        |version: &str, resource: &str| packing(added, version, "running", resource, None);
    let stopped = |resource: &str, program: Option<Value>| {
        packing(added, "0.49.0", "stopped", resource, program)
    };
    for (case, packing, has_it) in [
        ("its program runs", running("0.49.0", "Main"), true),
        (
            "downloaded, not started",
            stopped("Packing", Some(installed(OURS))),
            true,
        ),
        (
            "without a program again",
            stopped("Packing", Some(Value::Null)),
            true,
        ),
        ("no answer yet", never_answered, true),
        ("silent since", silent("Main"), true),
        ("a chip, which gives no picture", without_a_picture, true),
        (
            "an older truST keeps its name",
            running("0.48.0", "Packing"),
            true,
        ),
        ("another program runs", running("0.49.0", "Press"), false),
        (
            "another program waits",
            stopped("Press", Some(installed(THEIRS))),
            false,
        ),
        ("silent with another program", silent("Press"), false),
    ] {
        let project = line("Main", vec![got("Main")]);
        let view = view_of(project, vec![packing], host(RunMode::Simulate, ""));
        let devices = has_it.then(|| "Conveyor".to_owned());
        let expected = (devices.into_iter().collect(), has_it);
        assert_eq!(shown(&view, "Packing"), expected, "{case}");
    }

    // The project's resource has another name since that download.
    let renamed = line("Line", vec![got("Main")]);
    let view = view_of(
        renamed,
        vec![running("0.49.0", "Main")],
        host(RunMode::Simulate, ""),
    );
    assert_eq!(shown(&view, "Packing"), (vec!["Conveyor".to_owned()], true));
}

/// A runtime that the project never met: the same resource name proves nothing, as most projects keep the one
/// that they were made with. One without a program can only get its first from here, so a device can be added
/// to it; it shows nothing of the project before that. Wrong behaviour caught: the devices of a project on
/// every new runtime, and a new runtime that refuses a device.
#[test]
fn a_runtime_that_the_project_never_met_shows_nothing_of_it() {
    let added = TargetOrigin::Configured;
    let view = |packing: TargetReport| {
        let project = line("Main", Vec::new());
        view_of(project, vec![packing], host(RunMode::Simulate, ""))
    };
    let mut another = packing(added, "0.49.0", "running", "Main", None);
    another.live.topology = Some(Ok(picture("Main", false)));
    assert_eq!(shown(&view(another), "Packing"), (Vec::new(), false));
    let new = view(packing(
        added,
        "0.49.0",
        "stopped",
        "Packing",
        Some(Value::Null),
    ));
    assert_eq!(shown(&new, "Packing"), (Vec::new(), true));
}

/// The run target Packing, which goes by the name of its installation, and the Simulator beside it. Both run
/// the project, and nothing else does. Wrong behaviour caught: a stopped twin of the project beside its run
/// target, a device that stands at Packing only after it was added at the Simulator, and the refusal at the
/// run target of 24 December 2026.
#[test]
fn the_run_target_and_the_simulator_both_have_the_project() {
    let mut resource = runtime("RESOURCE", "RESOURCE", "simulate", Vec::new());
    resource["control_endpoint"] = json!(SIMULATOR);
    let simulator = answered(
        TargetOrigin::Simulator,
        SIMULATOR,
        None,
        status("running", "admin"),
        report("host:line-pc", "line-pc", &["127.0.0.1"], vec![resource]),
    );
    let target = packing(TargetOrigin::Project, "0.48.0", "running", "Packing", None);
    let view = view_of(
        line("Main", vec![got("Main")]),
        vec![target, simulator],
        with_simulator(host(RunMode::Online, CELL), false),
    );
    let names: Vec<&str> = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .map(|runtime| runtime.name.as_str())
        .collect();
    assert_eq!(names, ["Simulator", "Packing"]);
    for name in names {
        assert_eq!(
            shown(&view, name),
            (vec!["Conveyor".to_owned()], true),
            "{name}"
        );
    }
}

/// The project's own runtime, which somebody started in a terminal before its resource got another name.
/// Wrong behaviour caught: a runtime of this very folder that refuses a device.
#[test]
fn the_projects_own_runtime_has_it_under_any_name() {
    let own = answered(
        TargetOrigin::Own,
        CONFIGURED_CONTROL,
        None,
        status("running", "admin"),
        report(
            "host:line-pc",
            "line-pc",
            &["127.0.0.1"],
            vec![runtime("Main", "Main", "connected", Vec::new())],
        ),
    );
    let view = view_of(
        line("Line", Vec::new()),
        vec![own],
        host(RunMode::Simulate, ""),
    );
    assert_eq!(shown(&view, "Main"), (vec!["Conveyor".to_owned()], true));
}

/// Specification 25 §5.9. The project has a web page; each row is a runtime that got its program. Wrong behaviour
/// caught, all of 24 December 2026: `Web and HMI` on the card of a chip, which has no web pages; and `Not active
/// yet` for ever at a computer whose own file has them off, because no `Download` turns them on.
#[test]
fn a_server_that_no_download_brings_is_not_on_the_card() {
    let web = |health: &str| {
        let mut web = endpoint("Line", "web", "Web and HMI", health);
        web["role"] = json!("server");
        web
    };
    let card = |change: &dyn Fn(&mut TargetReport)| {
        let came_along = device_checksum("modbus_tcp", false, None);
        let known = Elsewhere {
            devices: vec![came_along],
            ..got("Line")
        };
        let mut project = line("Line", vec![known]);
        let of_the_project = connections_of(&mut project);
        of_the_project.push(web("configured_policy"));
        let mut target = packing(TargetOrigin::Configured, "0.49.0", "running", "Line", None);
        change(&mut target);
        let view = view_of(project, vec![target], host(RunMode::Simulate, ""));
        let runtime = runtime_named(&view, "Packing");
        let page = (runtime.connections.iter())
            .find(|connection| connection.protocol == "web")
            .expect("the panel lists it");
        let words = |button: &crate::view::types::Action| button.label.clone();
        (
            runtime.services.len(),
            page.state.word.clone(),
            page.inspector.about.clone().unwrap_or_default(),
            page.inspector
                .primary
                .first()
                .map(words)
                .unwrap_or_default(),
            (view.issues.groups.iter())
                .flat_map(|group| &group.issues)
                .map(|issue| issue.text.clone())
                .collect::<Vec<_>>(),
        )
    };
    let its_own = |target: &mut TargetReport, list: &str, health: &str| {
        let Some(Ok(picture)) = &mut target.live.topology else {
            panic!("its picture");
        };
        let own = &mut picture["hosts"][0]["runtimes"][0];
        let mut known = own[list].as_array().cloned().unwrap_or_default();
        known.push(web(health));
        own[list] = Value::Array(known);
    };

    let none: Vec<String> = Vec::new();
    let (on_card, word, about, _, issues) = card(&|_| {});
    assert_eq!(
        (on_card, word.as_str(), issues),
        (0, "Off", none.clone()),
        "a computer that has it off"
    );
    assert_eq!(
        about,
        "This belongs to the computer of the runtime Packing, so a download does not bring it. Change it there \
         too, in its file runtime.toml."
    );
    let (on_card, word, about, next, issues) = card(&|chip| {
        *chip = on_a_chip(TargetOrigin::Configured, "running");
    });
    assert_eq!(
        (on_card, word.as_str(), issues),
        (0, "Off", none.clone()),
        "a chip"
    );
    assert_eq!(
        (about.as_str(), next.as_str()),
        (
            "The truST on a chip has no web pages. Choose a runtime on a computer.",
            "Add runtime"
        )
    );
    let (on_card, word, ..) = card(&|target| its_own(target, "endpoints", "connected"));
    assert_eq!(
        (on_card, word.as_str()),
        (1, "On"),
        "a computer that has it"
    );
    let (on_card, word, ..) = card(&|target| its_own(target, "saved", "configured_policy"));
    assert_eq!(
        (on_card, word.as_str()),
        (1, "Not active yet"),
        "one whose file got it since"
    );
}

/// The connections in the files of `project`.
fn connections_of(project: &mut ProjectInputs) -> &mut Vec<Value> {
    let files = project.topology.as_mut();
    let files = files.and_then(|files| files.as_mut().ok());
    let own = &mut files.expect("the project's files")["hosts"][0]["runtimes"][0];
    own["endpoints"].as_array_mut().expect("its connections")
}

/// Packing as an ESP32-C6, in `state` with the program from here, or `empty`. A chip gives no picture of
/// itself.
fn on_a_chip(origin: TargetOrigin, state: &str) -> TargetReport {
    let (state, program) = match state {
        "empty" => ("stopped", Some(Value::Null)),
        "stopped" => (state, Some(installed(OURS))),
        _ => (state, None),
    };
    let mut chip = packing(origin, "0.49.0", state, "Line", program);
    let crate::gather::Reach::Probe(TargetProbe::Reachable(status)) = &mut chip.reach else {
        panic!("it answers");
    };
    status["platform"] = json!("esp32c6");
    chip.live.topology = None;
    chip
}

/// The window beside a runtime of `origin`, which is the run target or not.
fn window(origin: TargetOrigin) -> HostFacts {
    if origin == TargetOrigin::Project {
        let mut window = host(RunMode::Online, CELL);
        window.run_target = Some(CELL.to_owned());
        window
    } else {
        host(RunMode::Simulate, "")
    }
}

/// The frames of `view`, each with its runtimes.
fn frames(view: &DevicesView) -> Vec<(&str, Vec<&str>)> {
    let frames = view.computers.iter().map(|computer| {
        let runtimes = computer.runtimes.iter();
        let names = runtimes.map(|runtime| runtime.name.as_str()).collect();
        (computer.heading.as_str(), names)
    });
    frames.collect()
}

/// A device by its protocol, whether it is turned off, and its settings.
type Device<'a> = (&'a str, bool, &'a Value);
/// The state of a chip, a device as the project's files have it now, the device that came with the last
/// `Download`, then what the canvas says: the word of its state, the sentence below that, and whether the device
/// waits for the next `Download`.
type AtAChip<'a> = (
    &'a str,
    Device<'a>,
    Option<Device<'a>>,
    &'a str,
    &'a str,
    bool,
);

/// What the canvas shows of the device in `row`, at the chip Packing, which is the run target or not.
fn stands_at_its_chip(row: AtAChip<'_>, origin: TargetOrigin) {
    const NOT_YET: &str = "The runtime Packing gets a saved change with the next download.";
    let (state, (protocol, is_off, settings), before, word, about, waits) = row;
    let case = format!("{protocol} at a {state} chip, {origin:?}, {before:?}");
    let before =
        before.map(|(protocol, off, settings)| device_checksum(protocol, off, Some(settings)));
    let known = Elsewhere {
        devices: before.into_iter().collect(),
        ..got("Line")
    };
    let mut project = line("Line", vec![known]);
    let health = if is_off {
        "disabled"
    } else {
        "configured_policy"
    };
    let mut device = endpoint("Line", protocol, "Conveyor", health);
    device["params"] = settings.clone();
    *connections_of(&mut project) = vec![device];

    let view = view_of(project, vec![on_a_chip(origin, state)], window(origin));

    assert_eq!(
        frames(&view),
        [
            ("This computer", vec!["Simulator"]),
            ("ESP32-C6 192.168.10.31", vec!["Packing"])
        ],
        "{case}"
    );
    let packing = runtime_named(&view, "Packing");
    let [device] = packing.connections.as_slice() else {
        panic!("{case}: {:?}", packing.connections);
    };
    let panel = &device.inspector;
    assert_eq!(device.state.word, word, "{case}");
    assert_eq!(panel.about.as_deref().unwrap_or_default(), about, "{case}");
    let problem = panel.problem.as_ref();
    let problem = problem.map(|problem| (problem.title.as_str(), problem.text.as_deref()));
    let expected = waits.then_some(("Saved, not in use yet", Some(NOT_YET)));
    assert_eq!(problem, expected, "{case}");
    assert!(packing.folder.is_some(), "{case}: it can get a device");
    if origin == TargetOrigin::Project {
        let simulator = runtime_named(&view, "Simulator");
        assert!(simulator.connections.is_empty(), "{case}: they are there");
    }
}

/// Specification 25 §5.6: a chip does not say which devices it runs with, so the canvas goes by those that came
/// with its last `Download`. Each row is a chip in a state, a device as the project's files have it now, and the
/// device that came along. Wrong behaviour caught, all of 24 December 2026: every device of a chip that reads
/// `Not active yet`, with `Saved, not in use yet`, for ever after its `Download`; a device that was added, changed
/// or turned off since and reads as if the chip ran with it so; a PLC that a chip can never reach and that waits
/// for the next `Download`; the devices of a chip that has lost its program, or of a stopped one that has not got
/// them yet, which say that a start brings them; a chip that stands on this computer as soon as it is the run
/// target; and (§5.5) the pins of a program that a debugger holds, which read `Off`, with `The runtime Packing is
/// stopped`, while their outputs keep their values.
#[test]
fn a_chip_has_the_devices_that_came_with_its_download() {
    const NO_PLC: &str =
        "The truST on a chip has no connection to a Siemens S7 PLC. Choose a runtime on a \
                          computer.";
    let conveyor = json!({ "address": "10.0.0.9:502" });
    let moved = json!({ "address": "10.0.0.8:502" });
    let pins = json!({ "pins": [18] });
    let modbus: Device<'_> = ("modbus_tcp", false, &conveyor);
    let off: Device<'_> = ("modbus_tcp", true, &conveyor);
    let gpio: Device<'_> = ("gpio", false, &pins);
    let rows: [AtAChip<'_>; 16] = [
        (
            "running",
            modbus,
            Some(modbus),
            "In use",
            "The runtime Packing runs with it, and does not say whether it answers.",
            false,
        ),
        (
            "paused",
            modbus,
            Some(modbus),
            "In use",
            "The runtime Packing runs with it, and does not say whether it answers.",
            false,
        ),
        ("paused", gpio, Some(gpio), "On", "", false),
        ("paused", modbus, None, "Not active yet", "", true),
        (
            "faulted",
            gpio,
            Some(gpio),
            "Off",
            "The runtime Packing is stopped. Its inputs and outputs work while it runs.",
            false,
        ),
        (
            "stopped",
            modbus,
            Some(modbus),
            "Not connected",
            "The runtime Packing is stopped. It connects when the runtime starts.",
            false,
        ),
        ("running", gpio, Some(gpio), "On", "", false),
        (
            "stopped",
            gpio,
            Some(gpio),
            "Off",
            "The runtime Packing is stopped. Its inputs and outputs work while it runs.",
            false,
        ),
        ("running", modbus, None, "Not active yet", "", true),
        ("stopped", modbus, None, "Not connected", "", true),
        ("empty", modbus, Some(modbus), "Not connected", "", true),
        ("empty", gpio, Some(gpio), "Off", "", true),
        (
            "running",
            ("modbus_tcp", false, &moved),
            Some(modbus),
            "Not active yet",
            "",
            true,
        ),
        (
            "running",
            off,
            Some(modbus),
            "Turned off",
            "It stays in the project and is not used.",
            true,
        ),
        (
            "running",
            off,
            Some(off),
            "Turned off",
            "It stays in the project and is not used.",
            false,
        ),
        (
            "running",
            ("s7", false, &conveyor),
            None,
            "Not connected",
            NO_PLC,
            false,
        ),
    ];
    for row in rows {
        for origin in [TargetOrigin::Configured, TargetOrigin::Project] {
            stands_at_its_chip(row, origin);
        }
    }
}

/// Specification 25 §5.6: what a runtime reports of itself counts more than what the project remembers. Wrong
/// behaviour caught: a device that came with a `Download` and that somebody took away there since, which reads as
/// if the runtime had it.
#[test]
fn a_runtime_that_says_what_it_runs_with_is_believed() {
    let known = Elsewhere {
        devices: vec![device_checksum("modbus_tcp", false, None)],
        ..got("Line")
    };
    for (has_it, word) in [(true, "Connected"), (false, "Not active yet")] {
        let mut packing = packing(TargetOrigin::Configured, "0.49.0", "running", "Line", None);
        packing.live.topology = Some(Ok(picture("Line", has_it)));
        let project = line("Line", vec![known.clone()]);
        let view = view_of(project, vec![packing], host(RunMode::Simulate, ""));
        let devices = runtime_named(&view, "Packing").connections.iter();
        let words: Vec<&str> = devices.map(|device| device.state.word.as_str()).collect();
        assert_eq!(words, [word], "it reports the device: {has_it}");
    }
}

/// Wrong behaviour caught: a second device with the same settings that reads `In use` before it came along.
#[test]
fn one_checksum_stands_for_one_device() {
    let mut project = line(
        "Line",
        vec![Elsewhere {
            devices: vec![device_checksum("modbus_tcp", false, None)],
            ..got("Line")
        }],
    );
    let connections = connections_of(&mut project);
    let mut second = connections[0].clone();
    second["id"] = json!("endpoint:Line:modbus_tcp:1");
    connections.push(second);
    let chip = on_a_chip(TargetOrigin::Configured, "running");
    let view = view_of(project, vec![chip], host(RunMode::Simulate, ""));
    let devices = runtime_named(&view, "Packing").connections.iter();
    let words: Vec<&str> = devices.map(|device| device.state.word.as_str()).collect();
    assert_eq!(words, ["In use", "Not active yet"]);
}

/// Specification 25 §5.6 and §5.12: the place of a runtime is its own computer, also when it is the run target and
/// never answered since VS Code started. `known` says whether the project remembers it. Wrong behaviour caught,
/// the question of 23 December 2026 how a runtime can be without its computer: a run target elsewhere that stands
/// on this computer until it answers, and a project whose devices are nowhere meanwhile.
#[test]
fn a_run_target_elsewhere_stands_on_its_own_computer_before_it_answers() {
    let origin = TargetOrigin::Project;
    let silent = |probe: Option<TargetProbe>| {
        let label = Some("Packing");
        probe.map_or_else(
            || {
                let mut late = unanswered(origin, CELL);
                late.target.label = label.map(str::to_owned);
                late
            },
            |probe| probed(origin, CELL, label, probe),
        )
    };
    for (probe, state) in [
        (Some(TargetProbe::Unreachable), "Not reachable"),
        (
            Some(TargetProbe::AuthFailed(AuthFailure::Missing)),
            "Login required",
        ),
        (None, "No answer"),
    ] {
        for known in [vec![got("Main")], Vec::new()] {
            let case = format!("{state}, {} known", known.len());
            let project = line("Main", known);
            let view = view_of(project, vec![silent(probe.clone())], window(origin));
            assert_eq!(
                frames(&view),
                [
                    ("This computer", vec!["Simulator"]),
                    ("Computer 192.168.10.31", vec!["Packing"])
                ],
                "{case}"
            );
            assert_eq!(runtime_named(&view, "Packing").state.word, state, "{case}");
            let its_own = (vec!["Conveyor".to_owned()], true);
            assert_eq!(shown(&view, "Packing"), its_own, "{case}");
            assert_eq!(shown(&view, "Simulator"), (Vec::new(), true), "{case}");
        }
    }
}

/// A chip that is the run target of a project which does not remember it, as after the project came from another
/// computer. Wrong behaviour caught: the devices of this project at a chip that names another program.
#[test]
fn an_unknown_run_target_has_the_project_while_it_names_no_other_program() {
    let origin = TargetOrigin::Project;
    for (resource, has_it) in [("Line", true), ("Press", false)] {
        let mut chip = on_a_chip(origin, "running");
        let crate::gather::Reach::Probe(TargetProbe::Reachable(status)) = &mut chip.reach else {
            panic!("it answers");
        };
        status["resource"] = json!(resource);
        let view = view_of(line("Line", Vec::new()), vec![chip], window(origin));
        let devices = has_it.then(|| "Conveyor".to_owned()).into_iter().collect();
        assert_eq!(shown(&view, "Packing"), (devices, has_it), "{resource}");
    }
}
