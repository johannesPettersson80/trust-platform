//! What cannot work (specification 25 §5.2): every kind of thing is on offer at every runtime, and its form
//! says why it does not work there and what to do instead.

use serde_json::json;

use super::add::library;
use crate::panes::forms::{connection_form, plant_elsewhere, At, Catalog, FormInputs};
use crate::view::types::{Action, Emphasis, Form, ItemId, Op, RuntimeRef, UiOp};

fn runtime(id: &str, name: &str) -> RuntimeRef {
    RuntimeRef {
        id: ItemId(id.to_owned()),
        name: name.to_owned(),
    }
}

/// The form of a new connection of `protocol` at the runtime Filling, which is as `at` says and has
/// `catalog`; the canvas shows the runtime Packing too.
fn form(catalog: &Catalog, protocol: &str, at: At<'_>, update: Option<&Action>) -> Form {
    form_for(catalog, protocol, at, update, false)
}

/// The same form, for something that Filling alone can have when `only_there` says so.
fn form_for(
    catalog: &Catalog,
    protocol: &str,
    at: At<'_>,
    update: Option<&Action>,
    only_there: bool,
) -> Form {
    let filling = runtime("runtime:filling", "Filling");
    let both = [filling.clone(), runtime("runtime:packing", "Packing")];
    let inputs = FormInputs {
        catalog,
        runtime: &filling,
        runtime_choices: &both,
        only_there,
        at: At {
            name: "Filling",
            ..at
        },
        update,
        asks: true,
        used: "",
        prefill: None,
        connection: None,
    };
    connection_form(protocol, &inputs).expect("the window offers it")
}

fn own() -> Catalog {
    Catalog::parse(&library()).expect("the tool's own catalog")
}

fn buttons(form: &Form) -> Vec<&str> {
    form.buttons
        .iter()
        .map(|button| button.label.as_str())
        .collect()
}

fn others(form: &Form) -> Vec<&str> {
    let choices = form.runtime_choices.iter();
    choices.map(|choice| choice.name.as_str()).collect()
}

/// The table of §5.2 for what the runtime has nothing for: the sentence stands in place of the fields, and
/// another runtime can be chosen. Catches a form that lets the user fill in what its runtime then refuses.
#[test]
fn what_a_runtime_cannot_use_says_why_in_place_of_the_fields() {
    let chip = At {
        chip: true,
        ..At::default()
    };
    let bus = At {
        drives_a_bus: true,
        system: "linux",
        ..At::default()
    };
    for (protocol, at, why) in [
        (
            "opcua",
            chip,
            "The truST on a chip has no OPC UA server. Choose a runtime on a computer.",
        ),
        (
            "opcua_client",
            chip,
            "The truST on a chip has no connection to an OPC UA server. Choose a runtime on a computer.",
        ),
        (
            "ethercat",
            chip,
            "The truST on a chip has no EtherCAT. Choose a runtime on a computer.",
        ),
        (
            "loopback",
            chip,
            "The truST on a chip has no Loopback I/O. Choose a runtime on a computer.",
        ),
        (
            "ethercat",
            bus,
            "The runtime Filling drives an EtherCAT bus already, and a runtime drives one. Add the \
             terminals to that bus, or choose another runtime.",
        ),
    ] {
        let form = form(&own(), protocol, at, None);
        assert_eq!(form.warning.as_deref(), Some(why), "{protocol}");
        assert!(form.sections.is_empty(), "{protocol}: nothing to fill in");
        assert_eq!(buttons(&form), ["Cancel"], "{protocol}");
        assert_eq!(others(&form), ["Filling", "Packing"], "{protocol}");
    }
}

/// Specification 34 TARGET-01: a chip runs simulated I/O, which every new project has. Catches a form that
/// refuses to add it again at the chip on which it ran.
#[test]
fn a_chip_has_simulated_inputs_and_outputs() {
    let chip = At {
        chip: true,
        ..At::default()
    };
    let form = form(&own(), "simulated", chip, None);
    assert_eq!(form.warning, None);
    assert!(buttons(&form).contains(&"Add"), "{:?}", buttons(&form));
}

/// The table of §5.2 for a runtime whose project is not on this computer: truST declares the variables of
/// these devices in that project, so nothing can be filled in here. What needs no variables is added to the
/// runtime itself. Catches a device that is saved without the variables that the user named.
#[test]
fn a_device_with_variables_needs_the_project() {
    let elsewhere = At {
        system: "linux",
        elsewhere: true,
        ..At::default()
    };
    let why = "truST declares the variables of this device in the project of the runtime Filling, which is \
               not on this computer. Open that project to add the device, or choose another runtime.";
    for protocol in [
        "modbus_tcp",
        "ethercat",
        "s7",
        "ads",
        "enip",
        "opcua_client",
    ] {
        let form = form(&own(), protocol, elsewhere, None);
        assert_eq!(form.warning.as_deref(), Some(why), "{protocol}");
        assert!(form.sections.is_empty(), "{protocol}: nothing to fill in");
        assert_eq!(others(&form), ["Filling", "Packing"], "{protocol}");
    }
    for protocol in ["mqtt", "gpio", "can", "opcua"] {
        let form = form(&own(), protocol, elsewhere, None);
        assert_eq!(form.warning, None, "{protocol} works there");
        assert!(!form.sections.is_empty(), "{protocol}");
    }
}

/// The table of §5.2 for a chip whose project is not on this computer: no kind of device can be added to
/// it. Catches a form that the user fills in for a chip, which then refuses it.
#[test]
fn a_chip_gets_its_devices_with_its_program() {
    let chip = At {
        chip: true,
        elsewhere: true,
        ..At::default()
    };
    let why = "A chip gets its devices with its program, and the project of the runtime Filling is not on \
               this computer. Open that project to add the device, or choose another runtime.";
    for protocol in [
        "gpio",
        "analog",
        "pwm",
        "counter",
        "can",
        "modbus_tcp",
        "mqtt",
        "simulated",
    ] {
        let form = form(&own(), protocol, chip, None);
        assert_eq!(form.warning.as_deref(), Some(why), "{protocol}");
        assert!(form.sections.is_empty(), "{protocol}: nothing to fill in");
    }
    let with_its_project = At {
        elsewhere: false,
        ..chip
    };
    assert_eq!(form(&own(), "gpio", with_its_project, None).warning, None);
    // What no chip has stays the first reason: its project would not help.
    assert_eq!(
        form(&own(), "opcua", chip, None).warning.as_deref(),
        Some("The truST on a chip has no OPC UA server. Choose a runtime on a computer.")
    );
}

/// The table of §5.2 for what depends on the computer, and for a server at the Simulator: the sentence
/// stands above the fields, because the project can have another runtime that uses it.
#[test]
fn what_the_computer_cannot_reach_is_said_above_the_fields() {
    let on = |system: &'static str| At {
        system,
        ..At::default()
    };
    let pins = |system: &str| {
        format!(
            "This runtime runs on {system}, and truST reaches a board's own pins only on Linux and on \
             chips. Choose a runtime there, or use Simulated I/O to try your program."
        )
    };
    let simulator = At {
        simulator: true,
        system: "linux",
        ..At::default()
    };
    for (protocol, at, why) in [
        (
            "ethercat",
            on("windows"),
            "This runtime runs on Windows, where truST reaches no EtherCAT cable. Choose a runtime on \
             Linux or macOS. To try your program without hardware, choose Without hardware as the \
             network port."
                .to_owned(),
        ),
        (
            "can",
            on("macos"),
            "This runtime runs on macOS, and truST reaches a CAN bus only on Linux and on chips. Choose \
             a runtime there."
                .to_owned(),
        ),
        ("gpio", on("windows"), pins("Windows")),
        ("analog", on("macos"), pins("macOS")),
        (
            "opcua",
            simulator,
            "The Simulator leaves it out. A truST runtime on a device or on this computer runs it."
                .to_owned(),
        ),
    ] {
        let form = form(&own(), protocol, at, None);
        assert_eq!(form.warning, Some(why), "{protocol}");
        assert!(!form.sections.is_empty(), "{protocol} keeps its fields");
    }
    for (protocol, at) in [
        ("ethercat", on("linux")),
        ("modbus_tcp", on("windows")),
        ("modbus_tcp", simulator),
        ("gpio", on("")),
    ] {
        let form = form(&own(), protocol, at, None);
        assert_eq!(form.warning, None, "{protocol} works there");
    }
}

/// A runtime of an older truST: the kinds that it does not know stay on offer, and the form offers the
/// update where that can be done from here. Catches a window from which Siemens S7 has disappeared.
#[test]
fn an_older_runtime_says_what_it_does_not_know_yet() {
    let mut older = library();
    let kinds = older["protocols"].as_array_mut().expect("the protocols");
    kinds.retain(|kind| kind["id"] != json!("s7"));
    let catalog = Catalog::served_with_words_of(&older, Some(&own())).expect("its catalog");
    let update = Action {
        id: "update".to_owned(),
        label: "Update truST".to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui { ui: UiOp::Refresh },
    };
    let why = "This runtime does not know Siemens S7 yet. Update truST there, then try again.";
    let offered = form(&catalog, "s7", At::default(), Some(&update));
    assert_eq!(offered.warning.as_deref(), Some(why));
    assert_eq!(buttons(&offered), ["Update truST", "Cancel"]);
    let elsewhere = form(&catalog, "s7", At::default(), None);
    assert_eq!(elsewhere.warning.as_deref(), Some(why));
    assert_eq!(buttons(&elsewhere), ["Cancel"]);
    assert_eq!(form(&catalog, "enip", At::default(), None).warning, None);
}

/// A plant at a runtime that gets its program by `Download`: the sentence of §5.2, and the runtimes that
/// can have one, whose choice opens the plant's own window.
#[test]
fn a_plant_goes_to_a_runtime_that_can_have_one() {
    let packing = runtime("runtime:packing", "Packing");
    let form = plant_elsewhere(&runtime("runtime:filling", "Filling"), &[packing]);
    assert_eq!(
        form.warning.as_deref(),
        Some(
            "A simulated plant runs with the Simulator and with the runtimes of this computer. A \
             download does not bring it, so that a controller never works with made-up values."
        )
    );
    assert_eq!(others(&form), ["Packing"]);
    let opened = serde_json::to_value(&form.runtime_choices[0].action.op).expect("the operation");
    assert_eq!(opened["kind"], json!("ui"));
    assert_eq!(opened["ui"]["pane"]["runtime"], json!("runtime:packing"));
}

/// Specification 25 §5.2: what a runtime found in its own network belongs to that runtime. Catches a terminal of
/// the cable at one computer that is added to the runtime of another one, which never reaches it.
#[test]
fn what_a_runtime_found_in_its_own_network_stays_there() {
    let at = At {
        system: "linux",
        ..At::default()
    };
    let found = form_for(&own(), "ethercat", at, None, true);
    assert!(found.runtime_fixed);
    assert_eq!(
        found.runtime.as_ref().map(|runtime| runtime.name.as_str()),
        Some("Filling")
    );
    assert!(!form(&own(), "ethercat", at, None).runtime_fixed);
}
