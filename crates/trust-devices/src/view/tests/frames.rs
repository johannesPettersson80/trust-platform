//! Every computer is a frame that holds its runtimes, and gets one more by the button in its head (specification
//! 25 §5.2, §5.11 and §5.12).

use serde_json::{json, Value};
use trust_runtime::search::project_choices::Computer as KeptComputer;

use super::fixtures::{
    answered, computer_headed, gathered, host, open_project, report, request, runtime,
    runtime_named, status, NOW_MS,
};
use super::peers::pairs;
use crate::found::{Around, ThisComputer};
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::{ChipInstall, HostFacts, Installation, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project_around;
use crate::view::types::{Computer, ComputerKind, DevicesView, Emphasis, Op};

/// A runtime called `name` that answers at `endpoint`, on a computer that reports `facts` of itself.
fn on(endpoint: &str, name: &str, facts: Value) -> TargetReport {
    let mut answers = status("running", "admin");
    if let Some(platform) = facts.get("platform") {
        answers["platform"] = platform.clone();
    }
    let ips: Vec<&str> = facts
        .get("ip")
        .and_then(Value::as_str)
        .into_iter()
        .collect();
    let mut told = report(
        &format!("host:{name}"),
        name,
        &ips,
        vec![runtime(name, name, "connected", Vec::new())],
    );
    let Value::Object(facts) = facts else {
        panic!("what the computer reports of itself: {facts}");
    };
    for (fact, value) in facts.into_iter().filter(|(fact, _)| fact != "ip") {
        told["hosts"][0][fact] = value;
    }
    answered(TargetOrigin::Configured, endpoint, None, answers, told)
}

/// The canvas with these runtimes and the computers that the user put on it, where nothing is known of this
/// computer itself.
fn canvas(
    targets: Vec<TargetReport>,
    computers: Vec<KeptComputer>,
    host: HostFacts,
) -> DevicesView {
    canvas_at(&Around::default(), targets, computers, host)
}

/// The same, with what the tools know of this computer.
fn canvas_at(
    around: &Around,
    targets: Vec<TargetReport>,
    computers: Vec<KeptComputer>,
    host: HostFacts,
) -> DevicesView {
    let inputs = ProjectInputs {
        computers: Ok(computers),
        ..open_project()
    };
    let endpoints = targets
        .iter()
        .map(|target| target.target.endpoint.clone())
        .collect();
    let mut asked = request(host);
    asked.host.settings.additional_endpoints = endpoints;
    project_around(
        &gathered(inputs, targets),
        &asked,
        Some("host:desk"),
        NOW_MS,
        around,
    )
}

/// This computer, a Raspberry Pi.
fn desk() -> Around {
    Around {
        this_computer: ThisComputer {
            os: "linux".to_owned(),
            arch: "aarch64".to_owned(),
            board: Some("Raspberry Pi 5 Model B Rev 1.1".to_owned()),
        },
        ..Around::default()
    }
}

/// The golden view of computers and chips as they can stand on the canvas (specification 25 §5.12): one that gets a
/// second runtime, one where truST could not be installed, one with a name of 50 characters, one that truST cannot
/// install itself on, one without a runtime, a chip that runs, and two chips on the USB cable.
pub(super) fn computers_in_every_state() -> DevicesView {
    let kept = |address: &str, name: &str| KeptComputer {
        name: name.to_owned(),
        ..KeptComputer::at(address).expect("an address")
    };
    let install = |computer: &str, step: &str, failure: Option<&str>| Installation {
        computer: computer.to_owned(),
        chip: None,
        step: step.to_owned(),
        failure: failure.map(str::to_owned),
    };
    let on_a_chip = |port: &str, name: &str, step: &str, failure: Option<&str>| Installation {
        chip: Some(ChipInstall {
            chip: "esp32c6".to_owned(),
            port: Some(port.to_owned()),
            name: Some(name.to_owned()),
            ..ChipInstall::default()
        }),
        ..install(name, step, failure)
    };
    let mut facts = plain();
    facts.installs = vec![
        install("192.168.1.30", "Copying truST to the computer…", None),
        install(
            "192.168.1.31",
            "",
            Some("The computer refuses this user name or password."),
        ),
        on_a_chip(
            "/dev/ttyACM0",
            "Conveyor 4",
            "Writing truST to the chip…",
            None,
        ),
        on_a_chip(
            "/dev/ttyACM1",
            "Conveyor 5",
            "",
            Some("The chip did not answer after the restart."),
        ),
    ];
    let targets = vec![
        on("tls://192.168.1.30:9901", "Filling", linux("192.168.1.30")),
        on("tls://192.168.1.33:9901", "Packing", linux("192.168.1.33")),
        on(
            "tls://192.168.1.34:9901",
            "Labelling",
            json!({ "ip": "192.168.1.34", "os": "windows" }),
        ),
        on(
            "tcp://192.168.1.50:9901",
            "Conveyor 1",
            json!({ "ip": "192.168.1.50", "platform": "esp32c6" }),
        ),
    ];
    let computers = vec![
        kept("192.168.1.30", "Filling line"),
        kept("192.168.1.31", "Capping"),
        kept(
            "192.168.1.33",
            "Cabinet 14 in the new packaging hall in Gothenburg",
        ),
        kept("192.168.1.34", "Label printer"),
        kept("192.168.1.35", "Palletiser"),
    ];
    canvas_at(&desk(), targets, computers, facts)
}

fn plain() -> HostFacts {
    host(RunMode::Simulate, "")
}

fn linux(ip: &str) -> Value {
    json!({ "ip": ip, "os": "linux", "board": "Raspberry Pi 5 Model B Rev 1.1" })
}

/// The computer that holds the runtime called `name`.
fn computer_of<'a>(view: &'a DevicesView, name: &str) -> &'a Computer {
    view.computers
        .iter()
        .find(|computer| computer.runtimes.iter().any(|runtime| runtime.name == name))
        .unwrap_or_else(|| panic!("a frame around {name}"))
}

fn payload(computer: &Computer) -> (&str, &Value) {
    match &computer.add.op {
        Op::Rust { action, payload } => (action, payload),
        other => panic!("not Rust's: {other:?}"),
    }
}

/// Owner, 23 December 2026: "Sometimes there is a host but no plus to add a runtime." What the button does
/// depends on the computer, as the table of §5.2 has it. Catches a computer without the button, one that does
/// nothing and does not say why, and one that signs in at a computer that truST cannot install itself on.
#[test]
fn every_computer_and_chip_has_add_runtime_and_says_when_it_cannot() {
    let view = canvas(
        vec![
            on("tls://192.168.1.30:9901", "Filling", linux("192.168.1.30")),
            on(
                "tls://192.168.1.40:9901",
                "Packing",
                json!({ "ip": "192.168.1.40", "os": "windows" }),
            ),
            on(
                "tcp://192.168.1.50:9901",
                "Conveyor",
                json!({ "ip": "192.168.1.50", "platform": "esp32c6" }),
            ),
        ],
        Vec::new(),
        plain(),
    );
    assert_eq!(view.computers.len(), 4, "this computer and three others");
    for computer in &view.computers {
        assert_eq!(
            (computer.add.id.as_str(), computer.add.label.as_str()),
            ("add_runtime", "Add runtime"),
            "{}",
            computer.heading
        );
        assert_eq!(
            computer.inspector.primary,
            std::slice::from_ref(&computer.add)
        );
    }

    let here = computer_headed(&view, "This computer");
    assert_eq!(
        payload(here),
        (
            "form.open",
            &json!({ "setup": "runtime", "prefill": { "where": "here" } })
        ),
        "it asks for a name, and knows the computer"
    );
    let (action, asked) = payload(computer_of(&view, "Filling"));
    assert_eq!(action, "runtime.add");
    assert_eq!(asked["computer"], "192.168.1.30", "truST signs in there");
    let (action, asked) = payload(computer_of(&view, "Packing"));
    assert_eq!(
        (action, &asked["system"]),
        ("runtime.add", &json!("windows")),
        "the answer says how truST gets there"
    );

    let chip = computer_of(&view, "Conveyor");
    assert_eq!(chip.kind, ComputerKind::Chip);
    assert_eq!(
        (chip.add.enabled, chip.add.reason.as_deref()),
        (
            false,
            Some(
                "A chip runs one runtime for now. Choose a computer for another one, or connect a \
                 second chip."
            )
        )
    );
    for name in ["Filling", "Packing", "Conveyor"] {
        assert!(
            view.computers
                .iter()
                .all(|computer| computer.vacancy.is_none()),
            "{name} stands in its frame, and no place is free"
        );
    }
}

/// Specification 25 §5.2: a computer behind a forwarded port has an address that only this computer knows. Catches
/// an installation that signs in on this computer itself.
#[test]
fn a_computer_that_nobody_knows_the_address_of_asks_for_it() {
    let mut far = on("tcp://127.0.0.1:19901", "Press", linux("127.0.0.1"));
    far.target.label = Some("Press".to_owned());
    let view = canvas(vec![far], Vec::new(), plain());
    let computer = computer_of(&view, "Press");
    assert!(!computer.here && computer.add.enabled);
    let (action, asked) = payload(computer);
    assert_eq!(action, "form.open");
    assert_eq!(asked["setup"], "runtime");
    assert_eq!(
        asked["prefill"],
        json!({ "where": "elsewhere" }),
        "only the address is missing"
    );
}

/// Specification 25 §5.12: under the name stand the address, the board in few words and the system, the last
/// first to go. Catches an address that is said twice, and a runtime that repeats it on its card.
#[test]
fn a_computer_says_where_it_is_and_what_it_is() {
    let endpoint = "tls://192.168.1.30:9901";
    let filling = || vec![on(endpoint, "Filling", linux("192.168.1.30"))];
    let named = KeptComputer {
        name: "Packaging cell".to_owned(),
        ..KeptComputer::at("192.168.1.30").expect("an address")
    };
    let view = canvas(filling(), vec![named], plain());
    let computer = computer_headed(&view, "Packaging cell");
    assert_eq!(
        computer.caption,
        ["192.168.1.30", "Raspberry Pi 5", "Linux"]
    );

    let view = canvas(filling(), Vec::new(), plain());
    let computer = computer_headed(&view, "Computer 192.168.1.30");
    assert_eq!(computer.caption, ["Raspberry Pi 5", "Linux"]);

    let card = serde_json::to_value(runtime_named(&view, "Filling")).expect("the card");
    assert_eq!(card.get("address"), None);
    assert_eq!(card.get("sub"), None, "the frame says where it runs");
    let runtime = runtime_named(&view, "Filling");
    let facts = runtime.inspector.sections.iter().flat_map(pairs);
    assert!(
        facts
            .clone()
            .any(|fact| fact == ("Address", "192.168.1.30:9901")),
        "its panel has the address with the port"
    );
    let row = view.list.rows.iter().find(|row| row.item == runtime.id);
    assert_eq!(
        row.expect("its row")
            .cells
            .get("address")
            .map(String::as_str),
        Some("192.168.1.30:9901"),
        "and so has the list"
    );
}

/// Specification 25 §5.12: a computer with a runtime gets one more beside it. Catches a running plant that reads
/// `Installing truST`, or `Not installed` after a wrong password for another runtime.
#[test]
fn an_installation_beside_a_running_runtime_leaves_its_card_alone() {
    let installing = |step: &str, failure: Option<&str>| HostFacts {
        installs: vec![Installation {
            computer: "192.168.1.30".to_owned(),
            chip: None,
            step: step.to_owned(),
            failure: failure.map(str::to_owned),
        }],
        ..plain()
    };
    let filling = || {
        vec![on(
            "tls://192.168.1.30:9901",
            "Filling",
            linux("192.168.1.30"),
        )]
    };

    let view = canvas(
        filling(),
        Vec::new(),
        installing("Starting the service", None),
    );
    let computer = computer_of(&view, "Filling");
    let vacancy = computer.vacancy.as_ref().expect("the place of the new one");
    assert_eq!(
        (vacancy.state.word.as_str(), vacancy.text.as_deref()),
        ("Installing truST", Some("Starting the service"))
    );
    assert!(!computer.add.enabled);
    let card = runtime_named(&view, "Filling");
    assert_eq!(
        (card.state.word.as_str(), card.state.live),
        ("Running", true)
    );
    assert_eq!(card.inspector.problem, None);

    let why = "The user pi may not use sudo on 192.168.1.30.";
    let view = canvas(filling(), Vec::new(), installing("", Some(why)));
    let computer = computer_of(&view, "Filling");
    let vacancy = computer.vacancy.as_ref().expect("the place of the new one");
    assert_eq!(
        (vacancy.state.word.as_str(), vacancy.text.as_deref()),
        ("Not installed", Some(why))
    );
    assert_eq!(
        vacancy.next.as_ref().map(|next| next.label.as_str()),
        Some("Try again")
    );
    assert!(computer.add.enabled && computer.add.emphasis == Emphasis::Secondary);
    let card = runtime_named(&view, "Filling");
    assert_eq!(card.state.word, "Running");
    assert_eq!(card.inspector.problem, None);
}

/// Specification 25 §5.12: a chip's panel has what the chip reports, and its runtime's panel leads to it. Catches
/// a time that stands twice in one panel, and a chip whose head opens nothing.
#[test]
fn a_chip_has_a_panel_of_its_own() {
    let facts = json!({ "ip": "192.168.1.50", "platform": "esp32c6", "uptime_s": 11_820 });
    let view = canvas(
        vec![on("tcp://192.168.1.50:9901", "Conveyor", facts)],
        Vec::new(),
        plain(),
    );
    let chip = computer_of(&view, "Conveyor");
    let card = runtime_named(&view, "Conveyor");
    let runs_on = card
        .inspector
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .find(|row| row.label == "Runs on")
        .expect("where it runs");
    assert_eq!(runs_on.link.as_ref(), Some(&chip.id));
    // Its frame and its panel call a chip without a name of its own by one name (§5.12).
    assert_eq!(runs_on.value, chip.heading);
    let rows: Vec<&str> = card
        .inspector
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .map(|row| row.label.as_str())
        .collect();
    for of_the_chip in ["Board", "System", "Load"] {
        assert!(!rows.contains(&of_the_chip), "{rows:?}");
    }
    assert!(
        chip.inspector
            .sections
            .iter()
            .flat_map(pairs)
            .any(|fact| fact.0 == "Board"),
        "{:?}",
        chip.inspector.sections
    );
}

/// Specification 25 §5.2: the canvas begins with this computer, and says what it is before anything runs on it.
/// Catches a first picture whose one frame says less than those of the computers far away.
#[test]
fn this_computer_says_what_it_is_before_anything_runs() {
    let far = on(
        "tls://192.168.1.44:9901",
        "Packing",
        json!({ "ip": "192.168.1.44" }),
    );
    let view = canvas_at(&desk(), vec![far], Vec::new(), plain());
    let here = computer_headed(&view, "This computer");
    assert_eq!(here.caption, ["Raspberry Pi 5", "Linux"]);
    let facts: Vec<(&str, &str)> = here.inspector.sections.iter().flat_map(pairs).collect();
    for fact in [
        ("Board", "Raspberry Pi 5 Model B Rev 1.1"),
        ("System", "Linux aarch64"),
    ] {
        assert!(facts.contains(&fact), "{facts:?}");
    }
    let other = computer_of(&view, "Packing");
    assert!(
        other.caption.iter().all(|part| !part.contains("Raspberry")),
        "another computer is not this one: {:?}",
        other.caption
    );
}

/// Specification 25 §5.2: a runtime that nobody added yet can get no device, and its button says so. Catches a device
/// for it that goes to the Simulator, because the window that adds one knows nothing of such a runtime.
#[test]
fn a_runtime_that_nobody_added_gets_no_device_yet() {
    let mut filling = on(
        "tcp://192.168.1.20:9901",
        "Filling",
        json!({ "ip": "192.168.1.20" }),
    );
    let Some(Ok(told)) = &mut filling.live.topology else {
        panic!("what the runtime reports");
    };
    told["hosts"].as_array_mut().expect("computers").push(json!({
        "host_id": "host:discovery:labels", "hostname": "Labels", "arch": "unknown", "os": "unknown",
        "ips": ["192.168.1.20"], "source": "discovery", "containers": [],
        "runtimes": [{
            "runtime_id": "runtime:labels", "name": "Labels", "mode": "unknown", "cycle_ms": 0,
            "health": "connected", "detail": "", "endpoints": [], "source": "discovery",
            "web_listen": "192.168.1.20:8082",
        }],
    }));
    let view = canvas(vec![filling], Vec::new(), host(RunMode::Online, ""));
    let offers = |name: &str| {
        let runtime = runtime_named(&view, name);
        let on_the_card = &runtime.slot.actions[0];
        let in_the_menu = &runtime.context_menu[0];
        [on_the_card, in_the_menu].map(|add| (add.enabled, add.reason.clone()))
    };
    assert_eq!(offers("Filling"), [(true, None), (true, None)]);
    let why = Some("Add this runtime first. Then it can get devices.".to_owned());
    assert_eq!(offers("Labels"), [(false, why.clone()), (false, why)]);
}
