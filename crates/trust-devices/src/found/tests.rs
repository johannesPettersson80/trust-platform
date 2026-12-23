//! What stands around this computer, as the canvas shows it and as `Add` uses it (specification 25 §2 and
//! §5.2). Every expected word, address and action is worked out by hand from the specification and from the
//! device that a test describes.

mod choices;
mod reading;

use serde_json::{json, Value};
use trust_runtime::search::project_choices::Computer as KeptComputer;
use trust_runtime::search::{FoundDevice, SearchState};

use super::samples::{
    computer, controller, device, modbus, mqtt, opcua, pin, runtime, runtime_on_chip, serial,
    terminal, usb, ESP32_C6, FTDI, STM32_BOOT_LOADER,
};
use super::{newly_shown, Around, Asked, Origin, Status};
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::{RunMode, ViewOptions};
use crate::targets::TargetOrigin;
use crate::view::project_around;
use crate::view::tests::fixtures::{
    answered, endpoint, gathered, host, no_project, open_project, report, request,
    runtime as reported, runtime_named, status, NOW_MS,
};
use crate::view::types::{Action, DevicesView, FoundCard, Op, RuntimeIcon, Symbol, Tone, UiOp};

/// The press line's runtime, on another computer.
const PRESS: &str = "tls://192.168.50.21:9901";

/// What the tests vary: what is around, what runs, and what the user looks at.
struct Scene {
    project: ProjectInputs,
    targets: Vec<TargetReport>,
    around: Around,
    view: ViewOptions,
}

impl Scene {
    /// An open project without a device, and `here` around this computer.
    fn with(here: Vec<FoundDevice>) -> Self {
        Self {
            project: open_project(),
            targets: Vec::new(),
            around: Around {
                here,
                own: vec!["192.168.50.10".parse().expect("an address")],
                ..Around::default()
            },
            view: ViewOptions::default(),
        }
    }

    /// The same after a search from `origin` that found `devices`.
    fn searched(mut self, origin: Origin, devices: Vec<FoundDevice>) -> Self {
        self.around.asked = Some(Asked {
            origin,
            status: Status {
                state: SearchState::Done,
                devices,
                ..Status::default()
            },
            ..Asked::default()
        });
        self
    }

    /// The same beside the press line's runtime, which answers with the connections `endpoints`.
    fn beside_the_press(mut self, endpoints: Vec<Value>) -> Self {
        let mut said = status("running", "admin");
        said["runtime_id"] = json!("rt-press");
        self.targets = vec![answered(
            TargetOrigin::Configured,
            PRESS,
            None,
            said,
            report(
                "host:press-pc",
                "press-pc",
                &["192.168.50.21"],
                vec![reported("rt", "Press line", "connected", endpoints)],
            ),
        )];
        self
    }

    fn drawn(&self) -> DevicesView {
        let mut host = host(RunMode::Simulate, "");
        if !self.targets.is_empty() {
            host.settings.additional_endpoints = vec![PRESS.to_owned()];
        }
        let mut request = request(host);
        request.view = self.view.clone();
        project_around(
            &gathered(self.project.clone(), self.targets.clone()),
            &request,
            Some("host:desk"),
            NOW_MS,
            &self.around,
        )
    }
}

fn titles(view: &DevicesView) -> Vec<&str> {
    view.shelf
        .cards
        .iter()
        .map(|card| card.title.as_str())
        .collect()
}

fn card<'a>(view: &'a DevicesView, title: &str) -> &'a FoundCard {
    view.shelf
        .cards
        .iter()
        .find(|card| card.title == title)
        .unwrap_or_else(|| panic!("a card {title}; there are {:?}", titles(view)))
}

/// What `Add` offers on `card`.
fn offers(card: &FoundCard) -> &[Action] {
    card.add.as_ref().map_or(&[], |add| add.actions.as_slice())
}

fn labels(actions: &[Action]) -> Vec<&str> {
    actions.iter().map(|action| action.label.as_str()).collect()
}

/// What Rust is asked to do.
fn asks(action: &Action) -> (&str, &Value) {
    match &action.op {
        Op::Rust { action, payload } => (action, payload),
        other => panic!("not for Rust: {other:?}"),
    }
}

/// Everything that a desk with a small plant beside it can hold.
fn everything() -> Vec<FoundDevice> {
    vec![
        device(
            "dev:usb:ftdi",
            &[],
            &[usb(
                "serial_adapter",
                FTDI,
                "FT232R USB UART",
                &["/dev/ttyUSB0"],
            )],
        ),
        device(
            "dev:ip:192.168.50.21",
            &["192.168.50.21"],
            &[runtime("Press line", "rt-press", Some(PRESS))],
        ),
        device(
            "dev:ip:192.168.50.25",
            &["192.168.50.25"],
            &[mqtt("192.168.50.25:1883")],
        ),
        device(
            "dev:usb:c6",
            &[],
            &[usb(
                "chip_controller",
                ESP32_C6,
                "USB JTAG",
                &["/dev/ttyACM0"],
            )],
        ),
        device(
            "dev:usb:dfu",
            &[],
            &[usb(
                "boot_loader",
                STM32_BOOT_LOADER,
                "STM32 boot loader (DFU)",
                &[],
            )],
        ),
        device(
            "dev:ip:192.168.7.2",
            &["192.168.7.2"],
            &[computer(
                "BeagleBoneBlack",
                "192.168.7.2",
                "usb_network",
                None,
            )],
        ),
        device(
            "dev:ip:192.168.50.30",
            &["192.168.50.30"],
            &[computer(
                "raspberrypi",
                "192.168.50.30",
                "mdns",
                Some("SSH-2.0-OpenSSH_9.2p1 Raspbian-2"),
            )],
        ),
    ]
}

/// Specification 25 §2: without a search only what the user wants to know of comes by itself: a runtime
/// that announces itself, a chip that can get truST, and a board on a USB cable. After a search everything
/// that was found is there. Catches a shelf that opens for every serial adapter on the desk, and a search
/// whose result leaves something out.
#[test]
fn only_what_the_user_wants_to_know_comes_by_itself() {
    let quiet = Scene::with(everything()).drawn();
    assert!(quiet.shelf.open);
    assert_eq!(quiet.shelf.title, "Found around this computer");
    assert_eq!(
        titles(&quiet),
        ["Press line", "ESP32-C6", "BeagleBoneBlack"]
    );
    assert_eq!(quiet.shelf.summary.as_deref(), Some("3 new"));
    assert_eq!(labels(&quiet.shelf.actions), ["Options"]);

    let asked = Scene::with(everything())
        .searched(Origin::Here, Vec::new())
        .drawn();
    assert_eq!(
        titles(&asked),
        [
            "FT232R USB UART",
            "Press line",
            "MQTT broker",
            "ESP32-C6",
            "STM32 boot loader (DFU)",
            "BeagleBoneBlack",
            "raspberrypi",
        ]
    );
    assert_eq!(asked.shelf.summary.as_deref(), Some("7 new"));
    assert_eq!(labels(&asked.shelf.actions), ["Search again", "Options"]);

    let nothing = Scene::with(Vec::new()).drawn();
    assert!(!nothing.shelf.open, "without a find there is no shelf");
}

/// Specification 25 §5.2: every card says what it is, where it is and how it is connected, and never claims
/// a way that nobody has seen. Catches a guessed `Ethernet`, and a chip that is said to run truST.
#[test]
fn a_card_says_what_it_is_and_how_it_is_connected() {
    let view = Scene::with(everything())
        .searched(
            Origin::Here,
            vec![device(
                "dev:serial:/dev/ttyS0",
                &[],
                &[serial("/dev/ttyS0")],
            )],
        )
        .drawn();
    let said = |title: &str| {
        let card = card(&view, title);
        (
            card.what.as_deref(),
            card.place.as_deref(),
            card.via.as_str(),
        )
    };
    assert_eq!(
        said("Press line"),
        (Some("truST runtime"), Some("192.168.50.21"), "Network")
    );
    assert_eq!(
        said("ESP32-C6"),
        (Some("Chip that can run truST"), Some("/dev/ttyACM0"), "USB")
    );
    assert_eq!(
        said("STM32 boot loader (DFU)"),
        (Some("Chip that waits for its firmware"), None, "USB")
    );
    assert_eq!(
        said("BeagleBoneBlack"),
        (Some("Computer"), Some("192.168.7.2"), "USB network")
    );
    assert_eq!(
        said("raspberrypi"),
        (Some("Raspberry Pi"), Some("192.168.50.30"), "Network")
    );
    assert_eq!(
        said("MQTT broker"),
        (None, Some("192.168.50.25"), "Network")
    );
    assert_eq!(
        said("FT232R USB UART"),
        (Some("USB serial adapter"), Some("/dev/ttyUSB0"), "USB")
    );
    assert_eq!(said("Serial port"), (None, Some("/dev/ttyS0"), "Serial"));
    assert_eq!(
        card(&view, "ESP32-C6").symbol,
        Symbol::Computer { chip: true },
        "a chip looks like a chip"
    );
    let sensor = Scene::with(vec![device(
        "dev:ip:192.168.50.40",
        &["192.168.50.40"],
        &[runtime_on_chip(
            "Sensor hub",
            "rt-hub",
            "tcp://192.168.50.40:9901",
        )],
    )])
    .drawn();
    let hub = card(&sensor, "Sensor hub");
    assert_eq!(hub.what.as_deref(), Some("truST runtime on a chip"));
    assert_eq!(
        hub.symbol,
        Symbol::Runtime {
            icon: RuntimeIcon::Chip
        }
    );
}

/// Specification 25 §5.2: `Add` puts a runtime that was found on the canvas, with its address and its name;
/// a form opens only when the runtime asks for more. One that announces no control address is reached at the
/// address where it was found. Catches a form with nothing in it to fill in.
#[test]
fn add_on_a_runtime_adds_it() {
    let view = Scene::with(vec![
        device(
            "dev:ip:192.168.50.21",
            &["192.168.50.21"],
            &[runtime("Press line", "rt-press", Some(PRESS))],
        ),
        device(
            "dev:ip:192.168.50.22",
            &["fe80::1", "192.168.50.22"],
            &[runtime("Packer", "rt-pack", None)],
        ),
    ])
    .drawn();
    let add = card(&view, "Press line").add.as_ref().expect("a plus");
    assert_eq!(
        (add.word.as_str(), add.label.as_str()),
        ("Add", "Add Press line to the canvas")
    );
    let at = |title: &str| {
        let (action, asked) = asks(&offers(card(&view, title))[0]);
        assert_eq!(action, "runtime.add");
        (asked["endpoint"].clone(), asked["label"].clone())
    };
    assert_eq!(
        at("Press line"),
        (json!("192.168.50.21:9901"), json!("Press line"))
    );
    // It does not say at which port it is reached, and another runtime of that computer can answer at the
    // usual one: that one is not called Packer.
    assert_eq!(at("Packer"), (json!("192.168.50.22"), Value::Null));
}

/// Specification 25 §5.2: what the canvas shows is not offered a second time: without a search it is no news,
/// and after one its card leads to it. Catches the runtime that stands on the canvas and on the shelf.
#[test]
fn what_the_canvas_shows_is_not_offered_again() {
    let press = || {
        vec![device(
            "dev:ip:192.168.50.21",
            &["192.168.50.21"],
            &[runtime("Press line", "rt-press", None)],
        )]
    };
    let quiet = Scene::with(press()).beside_the_press(Vec::new()).drawn();
    assert!(!quiet.shelf.open, "nothing new: {:?}", titles(&quiet));

    let mut found = press();
    found.push(device(
        "dev:ip:192.168.50.25",
        &["192.168.50.25"],
        &[mqtt("192.168.50.25:1883")],
    ));
    let view = Scene::with(Vec::new())
        .searched(Origin::Here, found)
        .beside_the_press(Vec::new())
        .drawn();
    assert_eq!(
        titles(&view),
        ["MQTT broker", "Press line"],
        "the news stand first"
    );
    assert_eq!(
        view.shelf.summary.as_deref(),
        Some("1 new, 1 on the canvas already")
    );
    let known = card(&view, "Press line");
    assert_eq!(known.add, None);
    let known = known.known.as_ref().expect("on the canvas");
    assert_eq!(known.text, "On the canvas");
    assert_eq!(
        known.show.op,
        Op::Ui {
            ui: UiOp::Focus {
                item: runtime_named(&view, "Press line").id.clone()
            }
        }
    );
}

/// Specification 25 §5.2: a computer without a runtime gets truST. The form knows its name and its SSH
/// address, and nothing happens before the user confirms it. The project keeps the computer, so it needs one.
/// Catches a form that asks for the address again, and a computer that would be forgotten.
#[test]
fn a_computer_gets_trust() {
    let raspberry = || {
        device(
            "dev:ip:192.168.50.30",
            &["192.168.50.30"],
            &[computer("raspberrypi", "192.168.50.30", "mdns", None)],
        )
    };
    let view = Scene::with(Vec::new())
        .searched(Origin::Here, vec![raspberry()])
        .drawn();
    assert_eq!(
        asks(&offers(card(&view, "raspberrypi"))[0]),
        (
            "form.open",
            &json!({
                "setup": "install",
                "computer": "192.168.50.30",
                "prefill": { "label": "raspberrypi" },
            })
        )
    );

    let mut nowhere = Scene::with(Vec::new()).searched(Origin::Here, vec![raspberry()]);
    nowhere.project = no_project();
    let view = nowhere.drawn();
    let card = card(&view, "raspberrypi");
    assert_eq!(card.add, None);
    assert!(card
        .reason
        .as_deref()
        .is_some_and(|reason| reason.contains("project")));

    // One that the project keeps already is only shown.
    let mut kept = Scene::with(Vec::new()).searched(Origin::Here, vec![raspberry()]);
    kept.project.computers = Ok(vec![KeptComputer {
        name: "Labeller".to_owned(),
        ..KeptComputer::at("192.168.50.30").expect("an address")
    }]);
    let view = kept.drawn();
    let known = view.shelf.cards[0].known.as_ref().expect("on the canvas");
    assert_eq!(known.text, "On the canvas as Labeller");
}

/// Specification 25 §5.2: a server is one card, however many ways lead into it, and `Add` opens its short
/// form with the address filled in, from which its variables are chosen. A controller of which no port
/// answered is offered too: `Add` leads to the route that it needs. Catches the `TwinCAT` controller of a first
/// visit, which knows nobody yet and which a search used to hide.
#[test]
fn add_on_a_server_leads_to_the_choice_of_its_variables() {
    let url = "opc.tcp://192.168.50.23:4840";
    let view = Scene::with(Vec::new())
        .searched(
            Origin::Here,
            vec![
                device(
                    "dev:ip:192.168.50.23",
                    &["192.168.50.23"],
                    &[
                        opcua(url, "Boiler house", "none", "none"),
                        opcua(url, "Boiler house", "basic256_sha256", "sign_and_encrypt"),
                    ],
                ),
                device(
                    "dev:netid:5.23.91.12.1.1",
                    &["192.168.50.24"],
                    &[controller("CX-23A", "5.23.91.12.1.1", "192.168.50.24", &[])],
                ),
            ],
        )
        .drawn();
    let simulator = runtime_named(&view, "Simulator").id.clone();
    let boiler = card(&view, "Boiler house");
    assert_eq!(boiler.what.as_deref(), Some("OPC UA server"));
    assert_eq!(boiler.note, None);
    assert_eq!(labels(offers(boiler)), ["Add"]);
    assert_eq!(
        boiler.add.as_ref().map(|add| add.label.as_str()),
        Some("Add Boiler house to the Simulator")
    );
    assert_eq!(
        asks(&offers(boiler)[0]),
        (
            "form.open",
            &json!({
                "protocol": "opcua_client", "runtime": simulator.as_str(),
                "prefill": { "address": "192.168.50.23:4840" },
            })
        )
    );

    let twincat = card(&view, "CX-23A");
    assert_eq!(
        twincat.note.as_deref(),
        Some("It does not answer yet. Add it to see why.")
    );
    assert_eq!(labels(offers(twincat)), ["Add"]);
    let (action, form) = asks(&offers(twincat)[0]);
    assert_eq!((action, &form["protocol"]), ("form.open", &json!("ads")));
    assert_eq!(form["prefill"], json!({ "address": "192.168.50.24" }));
}

/// Specification 25 §5.2: each unit behind a Modbus gateway is a device of its own, and one that the program
/// uses already is not offered again while the others still are. Catches a gateway of which only the first
/// unit can ever be added.
#[test]
fn every_unit_behind_a_gateway_can_be_added() {
    let gateway = || {
        device(
            "dev:ip:192.168.50.26",
            &["192.168.50.26"],
            &[
                modbus("192.168.50.26:502", 1),
                modbus("192.168.50.26:502", 5),
            ],
        )
    };
    let view = Scene::with(Vec::new())
        .searched(Origin::Here, vec![gateway()])
        .drawn();
    let wago = card(&view, "Wago 750-362");
    assert_eq!(labels(offers(wago)), ["Modbus TCP", "Modbus TCP, unit 5"]);
    let (action, payload) = asks(&offers(wago)[1]);
    assert_eq!(action, "form.open");
    assert_eq!(payload["protocol"], "modbus_tcp");
    assert_eq!(
        payload["prefill"],
        json!({ "address": "192.168.50.26:502", "unit_id": 5 })
    );

    // One without a name of its own is called what its card on the canvas is headed.
    for (name, text) in [
        ("Gateway", "On the canvas as Gateway"),
        (
            "Modbus TCP 192.168.50.26:502",
            "On the canvas as Modbus device",
        ),
    ] {
        let mut first = endpoint("rt", "modbus_tcp", name, "connected");
        first["address"] = json!("192.168.50.26:502");
        first["params"] = json!({ "address": "192.168.50.26:502", "unit_id": 1 });
        let view = Scene::with(Vec::new())
            .searched(Origin::Here, vec![gateway()])
            .beside_the_press(vec![first])
            .drawn();
        let wago = card(&view, "Wago 750-362");
        assert_eq!(
            wago.known.as_ref().map(|known| known.text.as_str()),
            Some(text)
        );
        assert_eq!(labels(offers(wago)), ["Add"]);
    }
}

/// Specification 25 §2: what a search inside a runtime found is added to that runtime, since only it is known
/// to reach the device. What this computer found goes to the runtime that the user looks at. Catches a device
/// that lands in a program which cannot reach it.
#[test]
fn a_find_goes_to_the_runtime_that_reaches_it() {
    let broker = || device("dev:ip:10.0.0.5", &["10.0.0.5"], &[mqtt("10.0.0.5:1883")]);
    let runtime_of =
        |view: &DevicesView| asks(&offers(card(view, "MQTT broker"))[0]).1["runtime"].clone();
    let canvas = Scene::with(Vec::new()).beside_the_press(Vec::new()).drawn();
    let press = runtime_named(&canvas, "Press line").id.clone();
    let simulator = runtime_named(&canvas, "Simulator").id.clone();

    let origin = Origin::Runtime(press.as_str().to_owned());
    let inside = Scene::with(Vec::new())
        .beside_the_press(Vec::new())
        .searched(origin, vec![broker()])
        .drawn();
    assert_eq!(inside.shelf.title, "Found by the runtime Press line");
    assert_eq!(runtime_of(&inside), json!(press.as_str()));

    let mut here = Scene::with(Vec::new())
        .beside_the_press(Vec::new())
        .searched(Origin::Here, vec![broker()]);
    assert_eq!(runtime_of(&here.drawn()), json!(simulator.as_str()));
    here.view.selected = Some(press.as_str().to_owned());
    assert_eq!(runtime_of(&here.drawn()), json!(press.as_str()));
}

/// Specification 25 §2: a port that a runtime found belongs to its computer. It is not offered here, where
/// the same name is another port, unless this computer sees the very same device. Catches a form that would
/// open `/dev/ttyUSB0` of the wrong computer.
#[test]
fn a_port_of_another_computer_is_not_opened_here() {
    let adapter = |serial: &str| {
        let mut found = device(
            &format!("dev:usb:{serial}"),
            &[],
            &[usb(
                "serial_adapter",
                FTDI,
                "FT232R USB UART",
                &["/dev/ttyUSB0"],
            )],
        );
        found.usb_serials = vec![serial.to_owned()];
        found
    };
    let canvas = Scene::with(Vec::new()).beside_the_press(Vec::new()).drawn();
    let inside = || Origin::Runtime(runtime_named(&canvas, "Press line").id.as_str().to_owned());
    let view = Scene::with(Vec::new())
        .beside_the_press(Vec::new())
        .searched(inside(), vec![adapter("A1")])
        .drawn();
    let theirs = card(&view, "FT232R USB UART");
    assert_eq!(theirs.add, None);
    assert_eq!(
        theirs.reason.as_deref(),
        Some(
            "It is plugged into the computer of the runtime Press line. Connect its cable to this \
             computer to use it from here."
        )
    );

    let ours = Scene::with(vec![adapter("A1")])
        .beside_the_press(Vec::new())
        .searched(inside(), vec![adapter("A1")])
        .drawn();
    assert!(
        titles(&ours).is_empty(),
        "this computer's own adapter is no find of that search"
    );
    let ours = Scene::with(vec![adapter("A1")])
        .searched(Origin::Here, Vec::new())
        .drawn();
    let (_, payload) = asks(&offers(card(&ours, "FT232R USB UART"))[0]);
    assert_eq!(payload["endpoint"], "serial:///dev/ttyUSB0");
}

/// Specification 25 §5.2: a chip on a USB cable shows the same numbers with and without truST, so its card
/// installs truST and has a quiet way for one that runs it already; what cannot get truST from here says so.
/// Catches a card that offers an installation which ends in a refusal.
#[test]
fn a_chip_is_connected_or_gets_trust() {
    let view = Scene::with(everything())
        .searched(Origin::Here, Vec::new())
        .drawn();
    let chip = card(&view, "ESP32-C6");
    assert_eq!(labels(offers(chip)), ["Install truST"]);
    assert_eq!(labels(&chip.more), ["Add", "Ignore in this project"]);
    let (action, asked) = asks(&chip.more[0]);
    assert_eq!(action, "runtime.add");
    assert_eq!(
        (&asked["endpoint"], &asked["label"]),
        (&json!("serial:///dev/ttyACM0"), &json!("ESP32-C6"))
    );
    let boot_loader = card(&view, "STM32 boot loader (DFU)");
    assert_eq!(boot_loader.add, None);
    assert_eq!(
        boot_loader.note.as_deref(),
        Some("truST cannot be installed on this chip yet. It installs itself on ESP32-C6.")
    );
}

/// Specification 25 §5.2: a module that truST does not know is shown by its name and its place, with the
/// ones that it knows. Catches an analog terminal that the user adds with the bus and that stops the
/// runtime, without a word before.
#[test]
fn a_module_that_trust_does_not_know_says_so_before_the_bus_is_added() {
    let canvas = Scene::with(Vec::new()).beside_the_press(Vec::new()).drawn();
    let press = runtime_named(&canvas, "Press line").id.as_str().to_owned();
    let found = vec![
        device("dev:eth1:1", &[], &[terminal("eth1", 1, "EL1008")]),
        device("dev:eth1:2", &[], &[terminal("eth1", 2, "EL3064")]),
    ];
    let view = Scene::with(Vec::new())
        .beside_the_press(Vec::new())
        .searched(Origin::Runtime(press), found)
        .drawn();
    let rows = &view.shelf.cards[0].details;
    let said: Vec<_> = rows
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str(), row.tone))
        .collect();
    assert_eq!(
        said,
        [
            ("Terminal 1", "EL1008", None),
            (
                "Terminal 2",
                "EL3064. truST knows the coupler EK1100 and the digital terminals EL1… and EL2…",
                Some(Tone::Warning)
            ),
        ]
    );
}

/// Specification 25 §2: a runtime connects to the bus and to the board's pins, not to one terminal or pin, so
/// each is one card with its parts. Once the runtime uses it, it is on the canvas. Catches sixteen cards for
/// sixteen terminals, and a bus that is offered to the runtime that runs it.
#[test]
fn a_bus_and_the_pins_are_one_card_each() {
    let canvas = Scene::with(Vec::new()).beside_the_press(Vec::new()).drawn();
    let press = runtime_named(&canvas, "Press line").id.as_str().to_owned();
    let hardware = || {
        vec![
            device("dev:eth1:2", &[], &[terminal("eth1", 2, "EL2008")]),
            device("dev:eth1:1", &[], &[terminal("eth1", 1, "EL1008")]),
            device(
                "dev:gpiochip0",
                &[],
                &[pin("gpiochip0", 4), pin("gpiochip0", 17)],
            ),
        ]
    };
    let scene = |endpoints: Vec<Value>| {
        Scene::with(Vec::new())
            .beside_the_press(endpoints)
            .searched(Origin::Runtime(press.clone()), hardware())
            .drawn()
    };
    let view = scene(Vec::new());
    assert_eq!(titles(&view).len(), 2, "one bus, one set of pins");
    let bus = &view.shelf.cards[0];
    assert_eq!(bus.note.as_deref(), Some("2 terminals"));
    let rows: Vec<(&str, &str)> = bus
        .details
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect();
    assert_eq!(rows, [("Terminal 1", "EL1008"), ("Terminal 2", "EL2008")]);
    assert_eq!(
        asks(&offers(bus)[0]).1["prefill"],
        json!({
            "adapter": "eth1",
            "modules": [
                { "model": "EL1008", "channels": 8 },
                { "model": "EL2008", "channels": 8 },
            ],
        }),
        "its own terminals, in their order on the cable"
    );
    assert_eq!(
        asks(&offers(&view.shelf.cards[1])[0]).1["prefill"],
        json!({ "chip": "/dev/gpiochip0" })
    );

    let mut used = endpoint("rt", "ethercat", "Press bus", "connected");
    used["params"] = json!({ "adapter": "eth1" });
    let view = scene(vec![used]);
    let bus = view
        .shelf
        .cards
        .iter()
        .find(|card| card.note.as_deref() == Some("2 terminals"))
        .expect("the bus");
    assert_eq!(
        (bus.known.is_some(), bus.add.is_none()),
        (true, true),
        "the runtime uses its bus already"
    );
}

/// Specification 25 §5.2: without a runtime a device has nobody who would use it, and the card says what to
/// do first. Catches a plus that does nothing.
#[test]
fn a_device_needs_a_runtime_first() {
    let mut scene = Scene::with(Vec::new()).searched(
        Origin::Here,
        vec![device(
            "dev:ip:192.168.50.25",
            &["192.168.50.25"],
            &[mqtt("192.168.50.25:1883")],
        )],
    );
    scene.project = no_project();
    let view = scene.drawn();
    let has_runtime = view
        .computers
        .iter()
        .any(|computer| !computer.runtimes.is_empty());
    let broker = card(&view, "MQTT broker");
    assert_eq!(broker.add.is_some(), has_runtime);
    assert_eq!(
        broker.reason.as_deref(),
        (!has_runtime).then_some("Add a runtime first. Its program is what uses the devices.")
    );
}

/// Specification 25 §2: a card that the user puts aside goes until the next search; one that the project
/// ignores stays away until the user asks for it. Cards keep their order while more arrive. Catches a card
/// that moves away under the pointer.
#[test]
fn cards_keep_their_place_and_go_when_told() {
    let mut scene = Scene::with(everything());
    let first = scene.drawn();
    let order = newly_shown(&first.shelf, &[]);
    assert_eq!(
        order,
        ["dev:ip:192.168.50.21", "dev:usb:c6", "dev:ip:192.168.7.2"]
    );

    scene.around.order = order.clone();
    let mut scene = scene.searched(Origin::Here, Vec::new());
    assert_eq!(
        titles(&scene.drawn())[..3],
        ["Press line", "ESP32-C6", "BeagleBoneBlack"],
        "the earlier cards stay in front"
    );
    assert_eq!(newly_shown(&scene.drawn().shelf, &order).len(), 4);

    scene.view.dismissed = vec!["dev:usb:c6".to_owned()];
    scene.around.choices.ignored = ["dev:usb:ftdi".to_owned()].into();
    let view = scene.drawn();
    assert!(!titles(&view).contains(&"ESP32-C6"));
    assert!(!titles(&view).contains(&"FT232R USB UART"));
    scene.around.choices.show_ignored = true;
    let view = scene.drawn();
    let ignored = card(&view, "FT232R USB UART");
    assert_eq!(ignored.note.as_deref(), Some("This project ignores it"));
    assert_eq!(labels(&ignored.more), ["Stop ignoring"]);
}

/// Specification 11, "Devices": a thing names itself, so its name is shown as plain text of one line and
/// never when it looks like a login. Catches a broker's banner that puts a password on the screen.
#[test]
fn a_name_from_outside_is_shown_as_plain_text() {
    let named = |name: &str| {
        let view = Scene::with(vec![device(
            "dev:ip:192.168.50.40",
            &["192.168.50.40"],
            &[runtime(name, "x", None)],
        )])
        .drawn();
        view.shelf.cards[0].title.clone()
    };
    assert_eq!(named("Press\n\u{7} line"), "Press line");
    assert_eq!(named("admin@press password=1234"), "truST runtime");
    assert_eq!(named(&"x".repeat(80)).chars().count(), 60);
}
