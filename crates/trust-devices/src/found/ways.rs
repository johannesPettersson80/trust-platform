//! What `Add` does with a found thing (specification 25 §5.2). A computer comes onto the canvas at once; a
//! runtime opens its form with the address filled in; a server or a controller opens the choice of its
//! variables; any other device opens its form with what it said. Until the user confirms, nothing is
//! written and nothing is opened.

use serde_json::{json, Map, Value};
use trust_runtime::search::{Identity, ProtocolFind, SourceId, UsbRole};

use super::thing::{connection_protocol, device_file, Kind, Thing};
use super::{usb, Canvas, Origin};
use crate::address;
use crate::browse::server::safest;
use crate::panes::add;
use crate::panes::browse::Found;
use crate::panes::forms::{self, FormRequest, RuntimeSetup};
use crate::texts::found as texts;
use crate::view::types::{Action, Emphasis, Op, RuntimeRef, Slot, UiOp};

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
    let services = services(thing, &title, goal, used);
    match thing.kind() {
        Kind::Runtime if known => Ways {
            more: services,
            ..Ways::default()
        },
        Kind::Runtime => Ways {
            add: slot(texts::add_to_canvas(&title), vec![runtime(thing, &title)]),
            reason: None,
            more: services,
        },
        Kind::Computer if known => Ways {
            more: services,
            ..Ways::default()
        },
        Kind::Computer if !goal.project => Ways {
            reason: Some(texts::OPEN_A_PROJECT.to_owned()),
            more: services,
            ..Ways::default()
        },
        Kind::Computer => Ways {
            add: slot(
                texts::add_to_canvas(&title),
                computer(thing).into_iter().collect(),
            ),
            reason: None,
            more: services,
        },
        Kind::Chip | Kind::Port if known => Ways::default(),
        Kind::Chip | Kind::Port => match &goal.found_by {
            Some(runtime) => Ways {
                reason: Some(texts::on_the_computer_of(runtime)),
                ..Ways::default()
            },
            None => Ways {
                add: slot(texts::add_to_canvas(&title), on_usb(thing, &title)),
                ..Ways::default()
            },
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

/// The plus of a card; none without an action.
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

/// The form of a runtime that runs already, with what is known of it.
fn existing(id: &str, label: &str, endpoint: &str, name: &str) -> Action {
    let prefill = Map::from_iter([
        ("endpoint".to_owned(), json!(endpoint)),
        ("label".to_owned(), json!(name)),
    ]);
    let request = FormRequest {
        setup: Some(RuntimeSetup::Connect),
        prefill: Some(prefill),
        ..FormRequest::default()
    };
    action(id, label, forms::opened(&request))
}

fn runtime(thing: &Thing<'_>, title: &str) -> Action {
    let announced = thing
        .runtimes
        .first()
        .and_then(|runtime| runtime.control.as_deref())
        .and_then(address::host_and_port);
    let at = announced.or_else(|| thing.place()).unwrap_or_default();
    existing("add_runtime", texts::ADD, &at, title)
}

/// Puts the computer on the canvas.
fn computer(thing: &Thing<'_>) -> Option<Action> {
    let ssh = thing.device.finds.iter().find_map(|find| match &find.identity {
        Identity::Computer(_) => find.params["ssh"].as_str().map(str::to_owned),
        _ => None,
    });
    let address = ssh.or_else(|| thing.place())?;
    Some(action(
        "add_computer",
        texts::ADD,
        Op::Rust {
            action: "computer.save".to_owned(),
            payload: json!({
                "address": address,
                "name": thing.computer_name().unwrap_or_default(),
            }),
        },
    ))
}

/// What a chip or an adapter on USB offers. Whether a chip runs truST shows only once it is asked, so the
/// user says it.
fn on_usb(thing: &Thing<'_>, title: &str) -> Vec<Action> {
    let mut actions = Vec::new();
    let port = match (thing.usb, thing.serial) {
        // A boot loader and a debug probe answer nobody.
        (Some(usb), _) if matches!(usb.role, UsbRole::BootLoader | UsbRole::DebugProbe) => None,
        (Some(usb), serial) => usb
            .ports
            .first()
            .or_else(|| serial.map(|serial| &serial.port)),
        (None, serial) => serial.map(|serial| &serial.port),
    };
    if let Some(port) = port {
        let endpoint = format!("serial://{port}");
        actions.push(existing(
            "connect_runtime",
            texts::IT_RUNS_TRUST,
            &endpoint,
            title,
        ));
    }
    if let Some(usb) = thing.usb
        && let Some(chip) = usb::installable(usb)
    {
        let port = usb.ports.first().map(String::as_str);
        actions.push(action(
            "install",
            texts::INSTALL_ON_IT,
            forms::install_on(&chip.identity.name, port),
        ));
    }
    actions
}

/// How the program of the goal's runtime can use `thing`: one action for each server, broker, unit, bus or
/// set of pins that no connection uses yet.
fn services(
    thing: &Thing<'_>,
    title: &str,
    goal: &Goal,
    used: &dyn Fn(&ProtocolFind) -> bool,
) -> Vec<Action> {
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
        let label = texts::use_it(protocol, unit(find));
        let op = match find.protocol {
            SourceId::Opcua | SourceId::Ads => {
                let ways = thing.services.iter().copied().filter(|other| {
                    other.protocol == find.protocol && server(other) == server(find)
                });
                let ways: Vec<&ProtocolFind> = ways.collect();
                let best = safest(ways.iter(), |way| &way.params).copied().unwrap_or(find);
                let found = Found {
                    id: &thing.device.id,
                    name: title,
                    protocol,
                    target: &best.params,
                    runtime: Some(to.id.as_str()),
                };
                Op::Ui {
                    ui: UiOp::Open {
                        pane: found.choose(None),
                    },
                }
            }
            _ => forms::opened(&FormRequest {
                protocol: Some(protocol.to_owned()),
                runtime: Some(to.id.as_str().to_owned()),
                prefill: settings(find),
                ..FormRequest::default()
            }),
        };
        actions.push(action(&id, &label, op));
    }
    actions
}

/// What tells two servers of one device apart: a unit of a Modbus device, a port of a server. The ways
/// into one server and the terminals of one bus are one.
fn server(find: &ProtocolFind) -> String {
    match &find.identity {
        Identity::Modbus(device) => {
            format!("{}#{}", find.params["address"], device.unit_id)
        }
        Identity::Opcua(server) => {
            address::host_and_port(&server.endpoint_url).unwrap_or_default()
        }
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

/// The settings that a find gives its connection's form.
fn settings(find: &ProtocolFind) -> Option<Map<String, Value>> {
    match &find.identity {
        // The driver reads the terminals of its bus itself.
        Identity::Ethercat(module) => Some(Map::from_iter([(
            "adapter".to_owned(),
            json!(module.adapter),
        )])),
        // The pins are the user's choice.
        Identity::Gpio(line) => Some(Map::from_iter([(
            "chip".to_owned(),
            json!(device_file(&line.chip)),
        )])),
        _ => find.params.as_object().cloned(),
    }
    .filter(|settings| !settings.is_empty())
}
