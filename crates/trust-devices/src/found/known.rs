//! Which items of the canvas a found thing is already.

use std::collections::BTreeSet;

use serde_json::Value;
use trust_runtime::search::compare::compare;
use trust_runtime::search::configured::ConfiguredDevice;
use trust_runtime::search::{FoundDevice, Identity, ProtocolFind};

use super::thing::{device_file, Kind, Thing};
use super::{Canvas, Origin};
use crate::texts::cards::card_name;
use crate::topology;
use crate::view::types::{Connection, ItemId, Mark, Runtime};

/// An item of the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shown {
    /// Its identity.
    pub(super) item: ItemId,
    /// Its name there.
    pub(super) name: String,
}

/// What the canvas shows, as finds are compared with it.
pub(super) struct Index<'a> {
    canvas: Canvas<'a>,
    /// The connections of every runtime, with the devices that each names.
    connections: Vec<(&'a Runtime, &'a Connection, Vec<ConfiguredDevice>)>,
}

impl<'a> Index<'a> {
    /// The items of `canvas`.
    pub(super) fn of(canvas: Canvas<'a>) -> Self {
        let connections = canvas
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .flat_map(|runtime| {
                let of = move |connection| (runtime, connection, devices_of(connection));
                runtime.connections.iter().map(of)
            })
            .collect();
        Self {
            canvas,
            connections,
        }
    }

    /// What `thing`, which was found from `origin`, is on the canvas: the runtime, the computer or the
    /// connection that `Add` would make again.
    pub(super) fn item(&self, thing: &Thing<'_>, origin: &Origin) -> Option<Shown> {
        match thing.kind() {
            Kind::Runtime => thing
                .runtimes
                .iter()
                .find_map(|runtime| self.announced(runtime.id.trim())),
            Kind::Computer => thing
                .device
                .addresses
                .iter()
                .find_map(|address| self.computer(address)),
            Kind::Chip | Kind::Port => self.on_port(thing),
            Kind::Device => thing
                .services
                .iter()
                .find_map(|find| self.user(thing.device, find, origin)),
        }
    }

    /// The runtime that announces itself under `id`.
    fn announced(&self, id: &str) -> Option<Shown> {
        let runtime = self
            .canvas
            .topology
            .runtimes()
            .find(|runtime| runtime.announced.as_deref() == Some(id))?;
        self.named(&runtime.id)
    }

    fn named(&self, runtime: &str) -> Option<Shown> {
        self.canvas
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .find(|shown| shown.id.as_str() == runtime)
            .map(|shown| Shown {
                item: shown.id.clone(),
                name: shown.name.clone(),
            })
    }

    /// The computer at `address`.
    fn computer(&self, address: &str) -> Option<Shown> {
        self.canvas
            .topology
            .hosts
            .iter()
            .zip(self.canvas.computers)
            .find(|(host, _)| topology::stands_at(host, address))
            .map(|(_, computer)| Shown {
                item: computer.id.clone(),
                name: computer.heading.clone(),
            })
    }

    /// The runtime that is reached through the port of `thing`.
    fn on_port(&self, thing: &Thing<'_>) -> Option<Shown> {
        let ports = thing
            .usb
            .iter()
            .flat_map(|usb| usb.ports.iter())
            .chain(thing.serial.iter().map(|serial| &serial.port))
            .map(|port| format!("serial://{port}"));
        let on_usb = thing.usb.and_then(|usb| usb.control.clone());
        let ways: Vec<String> = ports.chain(on_usb).collect();
        let runtime = self.canvas.topology.runtimes().find(|runtime| {
            runtime.control_endpoint.as_deref().is_some_and(|endpoint| {
                let endpoint = endpoint.trim();
                ways.iter().any(|way| {
                    endpoint
                        .strip_prefix(way.as_str())
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
            })
        })?;
        self.named(&runtime.id)
    }

    /// The connection that uses `find` of `device`, which was found from `origin`.
    pub(super) fn user(
        &self,
        device: &FoundDevice,
        find: &ProtocolFind,
        origin: &Origin,
    ) -> Option<Shown> {
        let uses = |runtime: &Runtime, connection: &Connection, devices: &[ConfiguredDevice]| {
            // A bus and the pins belong to the computer of the runtime that found them.
            let own = |protocol: &str, key: &str, default: &str, place: &str| {
                *origin == Origin::Runtime(runtime.id.as_str().to_owned())
                    && connection.protocol == protocol
                    && connection.params.as_ref().is_some_and(|params| {
                        params[key].as_str().unwrap_or(default) == place
                    })
            };
            match &find.identity {
                Identity::Ethercat(module) => {
                    own("ethercat", "adapter", DEFAULT_ADAPTER, &module.adapter)
                }
                Identity::Gpio(line) => {
                    own("gpio", "chip", DEFAULT_CHIP, &device_file(&line.chip))
                }
                _ => names(devices, device, find),
            }
        };
        self.connections
            .iter()
            .find(|(runtime, connection, devices)| uses(runtime, connection, devices))
            .map(|(_, connection, _)| Shown {
                item: connection.id.clone(),
                // As its card on the canvas is headed.
                name: card_name(
                    &connection.name,
                    &connection.protocol,
                    connection.address.as_deref(),
                ),
            })
    }
}

/// The adapter of an EtherCAT connection that names none.
const DEFAULT_ADAPTER: &str = "mock";
/// The chip of a connection to the pins that names none.
const DEFAULT_CHIP: &str = "/dev/gpiochip0";

/// Whether one of the `configured` devices is what `find` of `device` is.
fn names(configured: &[ConfiguredDevice], device: &FoundDevice, find: &ProtocolFind) -> bool {
    if configured.is_empty() || !ConfiguredDevice::is_compared(find.protocol) {
        return false;
    }
    let alone = FoundDevice {
        finds: vec![find.clone()],
        ..device.clone()
    };
    compare(&[find.protocol], &[alone], configured, &BTreeSet::new())
        .devices
        .values()
        .any(|standing| !standing.matched.is_empty())
}

/// The devices that the saved settings of `connection` name.
fn devices_of(connection: &Connection) -> Vec<ConfiguredDevice> {
    let params = connection.params.as_ref().unwrap_or(&Value::Null);
    ConfiguredDevice::from_connection(&connection.protocol, params).unwrap_or_default()
}

/// The devices that the project uses, for the comparison of a whole search with it: those of every
/// connection of the canvas that is not turned off.
#[must_use]
pub(super) fn in_project(canvas: Canvas<'_>) -> Vec<ConfiguredDevice> {
    canvas
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.connections)
        .filter(|connection| {
            !connection.marks.contains(&Mark::Disabled)
        })
        .flat_map(devices_of)
        .collect()
}
