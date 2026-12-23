//! What the button of a found thing does (specification 25 §5.2). A runtime comes onto the canvas at once.
//! A computer or a chip without one gets truST, after a form; where truST cannot install itself, the card
//! says why and what to do instead. Any other device opens its short form with what it said. Until the user
//! confirms, nothing is written to a device.

use serde_json::{json, Map, Value};
use trust_runtime::computer_install::facts::other_system;
use trust_runtime::search::project_choices::Computer;
use trust_runtime::search::{EthercatIdentity, Identity, ProtocolFind, SourceId, UsbRole};

use super::thing::{connection_protocol, device_file, Kind, Thing};
use super::{usb, Canvas, Origin};
use crate::actions::runtimes::guide;
use crate::address;
use crate::panes::add;
use crate::panes::forms::{self, DeviceAt, FormRequest};
use crate::texts::found as texts;
use crate::view::types::{Action, Emphasis, Op, RuntimeRef, Slot};

/// Where a found thing goes.
#[derive(Debug, Clone, Default)]
pub(super) struct Goal {
    /// The runtime whose program gets a found device.
    pub(super) runtime: Option<RuntimeRef>,
    /// Whether a project is open, which keeps the computers of the canvas.
    pub(super) project: bool,
    /// The runtime that found it, unless this computer did: a port that it found is a port of its computer.
    pub(super) found_by: Option<String>,
}

impl Goal {
    /// The goal of what was found from `origin`: a device that a runtime found belongs to that runtime; one
    /// of this computer to `chosen`, else to the one that the add window would take.
    pub(super) fn of(canvas: Canvas<'_>, origin: &Origin, chosen: Option<&str>) -> Self {
        let candidates = add::candidates(canvas.topology, canvas.facts);
        let runtime = match origin {
            Origin::Here => add::add_target(&candidates, chosen),
            Origin::Runtime(id) => candidates
                .iter()
                .find(|candidate| candidate.reference.id.as_str() == id),
        }
        .map(|candidate| candidate.reference.clone());
        Self {
            found_by: runtime
                .as_ref()
                .filter(|_| *origin != Origin::Here)
                .map(|runtime| runtime.name.clone()),
            runtime,
            project: canvas.facts.project_folder.is_some(),
        }
    }
}

/// What can be done with a found thing.
#[derive(Debug, Clone, Default)]
pub(super) struct Ways {
    /// What puts it on the canvas.
    pub(super) add: Option<Slot>,
    /// Why nothing does.
    pub(super) reason: Option<String>,
    /// The other things that it offers.
    pub(super) more: Vec<Action>,
}

/// The ways of `thing` towards `goal`. `known` says that it is on the canvas already, and `used` whether a
/// connection uses one of its services.
pub(super) fn ways(
    thing: &Thing<'_>,
    goal: &Goal,
    known: bool,
    used: &dyn Fn(&ProtocolFind) -> bool,
) -> Ways {
    let title = thing.title();
    let services = services(thing, goal, used);
    match thing.kind() {
        Kind::Runtime | Kind::Computer if known => Ways {
            more: services,
            ..Ways::default()
        },
        Kind::Runtime | Kind::Computer if !thing.runtimes.is_empty() => Ways {
            add: slot(texts::add_to_canvas(&title), runtimes(thing, &title)),
            reason: None,
            more: services,
        },
        Kind::Computer if thing.runs_windows() => Ways {
            add: None,
            reason: Some(other_system("Windows")),
            more: std::iter::once(guide()).chain(services).collect(),
        },
        Kind::Runtime | Kind::Computer if !goal.project => Ways {
            reason: Some(texts::OPEN_A_PROJECT.to_owned()),
            more: services,
            ..Ways::default()
        },
        Kind::Runtime | Kind::Computer => Ways {
            add: computer(thing, &title),
            reason: None,
            more: services,
        },
        Kind::Chip | Kind::Port if known => Ways::default(),
        Kind::Chip | Kind::Port => match &goal.found_by {
            Some(runtime) => Ways {
                reason: Some(texts::on_the_computer_of(runtime)),
                ..Ways::default()
            },
            None => on_usb(thing, &title),
        },
        Kind::Device => match &goal.runtime {
            Some(to) => Ways {
                add: slot(texts::add_to(&title, &to.name), services),
                ..Ways::default()
            },
            None => Ways {
                reason: thing
                    .services
                    .iter()
                    .any(|find| !used(find))
                    .then(|| texts::ADD_A_RUNTIME_FIRST.to_owned()),
                ..Ways::default()
            },
        },
    }
}

/// The `Add` of a card; none without an action.
fn slot(label: String, actions: Vec<Action>) -> Option<Slot> {
    (!actions.is_empty()).then(|| Slot {
        label,
        word: texts::ADD.to_owned(),
        actions,
    })
}

fn action(id: &str, label: &str, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op,
    }
}

/// Puts the runtime at `endpoint` on the canvas, once truST has asked it. It gets `name`, else the one that
/// it reports.
fn existing(id: &str, label: &str, endpoint: String, name: Option<String>) -> Action {
    let at = DeviceAt {
        endpoint,
        label: name,
        ..DeviceAt::default()
    };
    action(id, label, at.add())
}

/// The runtime of the thing, or each one of a computer with several, by its name.
fn runtimes(thing: &Thing<'_>, title: &str) -> Vec<Action> {
    let several = thing.runtimes.len() > 1;
    thing
        .runtimes
        .iter()
        .map(|runtime| {
            let announced = runtime.control.as_deref().and_then(address::host_and_port);
            let name = super::thing::text(&runtime.name).unwrap_or_else(|| title.to_owned());
            let label = if several { &name } else { texts::ADD };
            match announced {
                Some(at) => existing("add_runtime", label, at, Some(name.clone())),
                // Which runtime answers at the computer's usual port is not known before.
                None => existing(
                    "add_runtime",
                    label,
                    thing.place().unwrap_or_default(),
                    None,
                ),
            }
        })
        .collect()
}

/// Opens the form that installs truST on the computer.
fn computer(thing: &Thing<'_>, title: &str) -> Option<Slot> {
    let ssh = thing
        .device
        .finds
        .iter()
        .find_map(|find| match &find.identity {
            Identity::Computer(_) => find.params["ssh"].as_str().map(str::to_owned),
            _ => None,
        });
    let typed = ssh.or_else(|| thing.place())?;
    let address = Computer::at(&typed).ok()?.address;
    let open = forms::install_there(&address, thing.computer_name().as_deref());
    Some(Slot {
        label: texts::install_on(title),
        word: texts::INSTALL_ON_IT.to_owned(),
        actions: vec![action("install", texts::INSTALL_ON_IT, open)],
    })
}

/// What a chip or an adapter on USB offers. Whether a chip runs truST shows only once it is asked, which
/// the user says: opening its port can restart it.
fn on_usb(thing: &Thing<'_>, title: &str) -> Ways {
    let port = match (thing.usb, thing.serial) {
        // A boot loader and a debug probe answer nobody.
        (Some(usb), _) if matches!(usb.role, UsbRole::BootLoader | UsbRole::DebugProbe) => None,
        (Some(usb), serial) => usb
            .ports
            .first()
            .or_else(|| serial.map(|serial| &serial.port)),
        (None, serial) => serial.map(|serial| &serial.port),
    };
    let there = |label: &str| {
        let endpoint = format!("serial://{}", port?);
        Some(existing(
            "connect_runtime",
            label,
            endpoint,
            Some(title.to_owned()),
        ))
    };
    let Some((usb, chip)) = thing
        .usb
        .and_then(|usb| Some((usb, usb::installable(usb)?)))
    else {
        return Ways {
            add: slot(
                texts::add_to_canvas(title),
                there(texts::ADD).into_iter().collect(),
            ),
            ..Ways::default()
        };
    };
    let open = forms::install_on(&chip.identity.name, usb.ports.first().map(String::as_str));
    Ways {
        add: Some(Slot {
            label: texts::install_on(title),
            word: texts::INSTALL_ON_IT.to_owned(),
            actions: vec![action("install", texts::INSTALL_ON_IT, open)],
        }),
        reason: None,
        // One that runs truST already is used as it is.
        more: there(texts::ADD).into_iter().collect(),
    }
}

/// How the program of the goal's runtime can use `thing`: one action for each server, broker, unit, bus or
/// set of pins that no connection uses yet.
fn services(thing: &Thing<'_>, goal: &Goal, used: &dyn Fn(&ProtocolFind) -> bool) -> Vec<Action> {
    let Some(to) = &goal.runtime else {
        // Without a runtime nothing can use it; a device's card says so.
        return Vec::new();
    };
    let mut seen: Vec<(SourceId, String)> = Vec::new();
    let mut actions = Vec::new();
    for find in &thing.services {
        let place = (find.protocol, server(find));
        if used(find) || seen.contains(&place) {
            continue;
        }
        seen.push(place);
        let protocol = connection_protocol(find.protocol);
        let id = format!("add_{protocol}_{}", actions.len());
        let label = texts::way(protocol, unit(find));
        let prefill = match find.protocol {
            // Its variables are chosen from there, after truST has asked the server itself.
            SourceId::Opcua | SourceId::Ads => address_of(find, thing)
                .map(|address| Map::from_iter([("address".to_owned(), json!(address))])),
            SourceId::Ethercat => Some(bus(thing, &server(find))),
            _ => settings(find),
        };
        let form = forms::opened(&FormRequest {
            protocol: Some(protocol.to_owned()),
            runtime: Some(to.id.as_str().to_owned()),
            only_there: goal.found_by.is_some(),
            prefill,
            ..FormRequest::default()
        });
        actions.push(action(&id, &label, form));
    }
    if let [only] = actions.as_mut_slice() {
        // Nothing to choose: the button says what it does.
        texts::ADD.clone_into(&mut only.label);
    }
    actions
}

/// The address of a server or a controller, as the user would type it.
fn address_of(find: &ProtocolFind, thing: &Thing<'_>) -> Option<String> {
    match &find.identity {
        Identity::Opcua(server) => address::host_and_port(&server.endpoint_url),
        _ => thing.place(),
    }
}

/// What tells two servers of one device apart: a unit of a Modbus device, a port of a server. The ways
/// into one server and the terminals of one bus are one.
fn server(find: &ProtocolFind) -> String {
    match &find.identity {
        Identity::Modbus(device) => {
            format!("{}#{}", find.params["address"], device.unit_id)
        }
        Identity::Opcua(server) => address::host_and_port(&server.endpoint_url).unwrap_or_default(),
        Identity::Mqtt(_) => find.params["broker"].to_string(),
        Identity::Ethercat(module) => module.adapter.clone(),
        Identity::Gpio(line) => line.chip.clone(),
        _ => String::new(),
    }
}

/// The unit of a Modbus device behind a gateway, where the number tells which device it is.
fn unit(find: &ProtocolFind) -> Option<u8> {
    match &find.identity {
        Identity::Modbus(device) if device.unit_id > 1 => Some(device.unit_id),
        _ => None,
    }
}

/// The bus at the port `adapter` as its form has it: with its terminals, in their order on the cable.
fn bus(thing: &Thing<'_>, adapter: &str) -> Map<String, Value> {
    let mut terminals: Vec<&EthercatIdentity> = thing
        .services
        .iter()
        .filter_map(|find| match &find.identity {
            Identity::Ethercat(terminal) if terminal.adapter == adapter => Some(terminal),
            _ => None,
        })
        .collect();
    terminals.sort_by_key(|terminal| terminal.slot);
    let entry = |terminal: &&EthercatIdentity| {
        let model = terminal.model.trim();
        // A coupler has no channels.
        if model.to_ascii_uppercase().starts_with("EK") {
            json!({ "model": model })
        } else {
            json!({ "model": model, "channels": terminal.channels })
        }
    };
    let terminals: Vec<Value> = terminals.iter().map(entry).collect();
    Map::from_iter([
        ("adapter".to_owned(), json!(adapter)),
        ("modules".to_owned(), json!(terminals)),
    ])
}

/// The settings that a find gives its connection's form.
fn settings(find: &ProtocolFind) -> Option<Map<String, Value>> {
    match &find.identity {
        // The pins are the user's choice.
        Identity::Gpio(line) => Some(Map::from_iter([(
            "chip".to_owned(),
            json!(device_file(&line.chip)),
        )])),
        _ => find.params.as_object().cloned(),
    }
    .filter(|settings| !settings.is_empty())
}
