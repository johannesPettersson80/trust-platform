//! What a found device is, in the words of whoever looks for it. A thing may answer in several ways: a
//! computer over SSH, its runtime over the network, and an OPC UA server on it. What it is follows from
//! the most telling of them.

use std::net::IpAddr;

use trust_runtime::search::{
    ComputerIdentity, ComputerVia, FoundDevice, Identity, ProtocolFind, RuntimeIdentity, SerialBus,
    SerialIdentity, SourceId, UsbIdentity, UsbRole,
};

use super::usb;
use crate::address;
use crate::browse::twincat;
use crate::texts::cards;
use crate::texts::connections::protocol_name;
use crate::texts::found as texts;
use crate::texts::search;
use crate::view::chips;
use crate::view::types::{Row, RuntimeIcon, Symbol};

/// A found device, sorted by what can be done with it.
#[derive(Debug, Clone)]
pub(super) struct Thing<'a> {
    /// The device.
    pub(super) device: &'a FoundDevice,
    /// Its truST runtimes.
    pub(super) runtimes: Vec<&'a RuntimeIdentity>,
    /// The computer that it is.
    pub(super) computer: Option<&'a ComputerIdentity>,
    /// The USB device that it is.
    pub(super) usb: Option<&'a UsbIdentity>,
    /// The serial port that it is.
    pub(super) serial: Option<&'a SerialIdentity>,
    /// What a program can use of it.
    pub(super) services: Vec<&'a ProtocolFind>,
}

/// The kind of a thing: what `Add` is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// One truST runtime.
    Runtime,
    /// A computer without a runtime, or with several.
    Computer,
    /// A chip on a USB cable.
    Chip,
    /// Something else with a port: a USB serial adapter, a debug probe, a serial port.
    Port,
    /// A device or a system that a program can use.
    Device,
}

impl<'a> Thing<'a> {
    /// What `device` is; `None` when nothing of it says anything to the user.
    #[must_use]
    pub(super) fn of(device: &'a FoundDevice, own: &[IpAddr]) -> Option<Self> {
        let mut thing = Self {
            device,
            runtimes: Vec::new(),
            computer: None,
            usb: None,
            serial: None,
            services: Vec::new(),
        };
        for find in &device.finds {
            match &find.identity {
                Identity::TrustRuntime(runtime) => thing.runtimes.push(runtime),
                // This computer finds itself, and is on the canvas already.
                Identity::Computer(computer) if is_own(&computer.address, own) => {}
                Identity::Computer(computer) => {
                    let better = thing
                        .computer
                        .is_none_or(|known| known.ssh.is_none() && computer.ssh.is_some());
                    if better {
                        thing.computer = Some(computer);
                    }
                }
                Identity::Usb(usb) => thing.usb = Some(usb),
                Identity::Serial(serial) => thing.serial = Some(serial),
                _ => thing.services.push(find),
            }
        }
        let says = !thing.runtimes.is_empty()
            || thing.computer.is_some()
            || thing.usb.is_some()
            || thing.serial.is_some()
            || !thing.services.is_empty();
        says.then_some(thing)
    }

    /// What `Add` is about.
    #[must_use]
    pub(super) fn kind(&self) -> Kind {
        if self.runtimes.len() == 1 {
            return Kind::Runtime;
        }
        if !self.runtimes.is_empty() || self.computer.is_some() {
            return Kind::Computer;
        }
        match self.usb.map(|usb| usb.role) {
            Some(UsbRole::BootLoader | UsbRole::ChipController | UsbRole::TrustRuntime) => {
                Kind::Chip
            }
            Some(_) => Kind::Port,
            None if self.serial.is_some() => Kind::Port,
            None => Kind::Device,
        }
    }

    /// Its name, or what it is when it has none.
    #[must_use]
    pub(super) fn title(&self) -> String {
        self.name().unwrap_or_else(|| self.what())
    }

    /// The name that it or its user gave it.
    #[must_use]
    pub(super) fn name(&self) -> Option<String> {
        match self.kind() {
            Kind::Runtime => self
                .runtimes
                .first()
                .and_then(|runtime| text(&runtime.name)),
            Kind::Computer => self.computer_name(),
            Kind::Chip | Kind::Port => self.usb.map(usb::name),
            Kind::Device => self.services.iter().find_map(|find| service_name(find)),
        }
    }

    /// What it is.
    #[must_use]
    pub(super) fn what(&self) -> String {
        match self.kind() {
            Kind::Runtime if self.on_chip() => texts::RUNTIME_ON_A_CHIP.to_owned(),
            Kind::Runtime => match self.computer_name() {
                Some(computer) => texts::runtime_on(&computer),
                None => texts::RUNTIME.to_owned(),
            },
            Kind::Computer => {
                let computer = self.hardware();
                match self.runtimes.len() {
                    0 => computer.to_owned(),
                    count => texts::with_runtimes(computer, count),
                }
            }
            Kind::Chip | Kind::Port => self
                .usb
                .map_or_else(|| texts::SERIAL_PORT.to_owned(), usb::what),
            Kind::Device => self
                .services
                .first()
                .map_or_else(String::new, |find| service_word(find)),
        }
    }

    /// The name of the computer, unless that is only its address.
    #[must_use]
    pub(super) fn computer_name(&self) -> Option<String> {
        let computer = self.computer?;
        let name = text(&computer.name)?.replace('_', " ");
        (name.parse::<IpAddr>().is_err() && name != computer.address).then_some(name)
    }

    /// What kind of computer it is, as its SSH server says.
    fn hardware(&self) -> &'static str {
        let said = self
            .computer
            .and_then(|computer| computer.ssh.as_deref())
            .unwrap_or_default();
        let is = |word: &str| said.to_ascii_lowercase().contains(word);
        if is("raspbian") {
            texts::RASPBERRY_PI
        } else if is("windows") {
            texts::WINDOWS_COMPUTER
        } else if is("debian") || is("ubuntu") || is("dropbear") {
            texts::LINUX_COMPUTER
        } else {
            texts::COMPUTER
        }
    }

    /// Whether its SSH server is the one of Windows.
    #[must_use]
    pub(super) fn runs_windows(&self) -> bool {
        self.hardware() == texts::WINDOWS_COMPUTER
    }

    /// Whether its runtime is the firmware of a chip.
    fn on_chip(&self) -> bool {
        self.runtimes
            .iter()
            .filter_map(|runtime| runtime.platform.as_deref())
            .any(|platform| chips::model(platform).is_some())
    }

    /// Where it is: its address in the network, or its port on this computer.
    #[must_use]
    pub(super) fn place(&self) -> Option<String> {
        address_of(self.device)
            .or_else(|| self.usb.and_then(|usb| usb.ports.first().cloned()))
            .or_else(|| self.serial.map(|serial| serial.port.clone()))
            .or_else(|| match &self.services.first()?.identity {
                Identity::Ethercat(module) => Some(module.adapter.clone()),
                Identity::Gpio(line) => Some(line.chip.clone()),
                _ => None,
            })
            .and_then(|place| text(&place))
    }

    /// How it is connected.
    #[must_use]
    pub(super) fn via(&self) -> &'static str {
        if self.on_usb_network() {
            return texts::USB_NETWORK;
        }
        if self.usb.is_some() {
            return texts::USB;
        }
        if let Some(serial) = self.serial {
            return match serial.bus {
                SerialBus::Usb => texts::USB_SERIAL,
                SerialBus::Bluetooth => texts::BLUETOOTH,
                SerialBus::Pci | SerialBus::Other => texts::SERIAL,
            };
        }
        match self.services.first().map(|find| find.protocol) {
            Some(SourceId::Ethercat) => texts::FIELDBUS,
            Some(SourceId::Gpio) => texts::BOARD_PINS,
            _ => texts::NETWORK,
        }
    }

    /// Whether it is a board whose USB cable gives this computer a network.
    #[must_use]
    pub(super) fn on_usb_network(&self) -> bool {
        self.computer
            .is_some_and(|computer| computer.via == ComputerVia::UsbNetwork)
    }

    /// Its symbol.
    #[must_use]
    pub(super) fn symbol(&self) -> Symbol {
        let protocol = |name: &str| Symbol::Protocol {
            protocol: name.to_owned(),
        };
        match self.kind() {
            Kind::Runtime => Symbol::Runtime {
                icon: if self.on_chip() {
                    RuntimeIcon::Chip
                } else {
                    RuntimeIcon::Computer
                },
            },
            Kind::Computer => Symbol::Computer { chip: false },
            Kind::Chip => Symbol::Computer { chip: true },
            Kind::Port => protocol("serial"),
            Kind::Device => protocol(
                self.services
                    .first()
                    .map_or("", |find| connection_protocol(find.protocol)),
            ),
        }
    }

    /// Whether nothing of it is hardware: a stand-in that a runtime offers for trying things out.
    #[must_use]
    pub(super) fn simulated(&self) -> bool {
        self.device.finds.iter().all(|find| find.simulated)
    }

    /// How it was found and what it said of itself, for whoever wants to know.
    #[must_use]
    pub(super) fn details(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        let mut add = |label: &str, value: String| {
            let row = Row {
                label: label.to_owned(),
                value,
                tone: None,
                wide: false,
                copy: None,
                link: None,
            };
            if !rows.contains(&row) && rows.len() < MOST_DETAILS {
                rows.push(row);
            }
        };
        for address in &self.device.addresses {
            add(texts::ROW_ADDRESS, address.clone());
        }
        for id in &self.device.ams_net_ids {
            add(search::ROW_AMS_NET_ID, id.clone());
        }
        for find in &self.device.finds {
            add(texts::ROW_FOUND, search::found_through(&find.source));
        }
        rows
    }
}

/// The most facts that a card tells about itself.
const MOST_DETAILS: usize = 8;

/// The title that `device` has as a card; its address, or its ID, when nothing of it has a name.
#[must_use]
pub(super) fn title_of(device: &FoundDevice) -> String {
    Thing::of(device, &[])
        .map(|thing| thing.title())
        .filter(|title| !title.is_empty())
        .or_else(|| address_of(device))
        .unwrap_or_else(|| device.id.clone())
}

/// The address at which `device` is reached: an IPv4 address first, which people know.
#[must_use]
pub(super) fn address_of(device: &FoundDevice) -> Option<String> {
    let is_ipv4 = |address: &&String| address.parse::<std::net::Ipv4Addr>().is_ok();
    device
        .addresses
        .iter()
        .find(is_ipv4)
        .or_else(|| device.addresses.first())
        .cloned()
}

/// Whether `address` is one of this computer's `own` addresses.
pub(super) fn is_own(address: &str, own: &[IpAddr]) -> bool {
    address::is_loopback(address)
        || address
            .parse::<IpAddr>()
            .is_ok_and(|address| own.contains(&address))
}

/// Whether `find` is a `TwinCAT` controller that said that it exists, and of which no port answered: it does
/// not know this computer yet, or no PLC program runs on it.
pub(super) fn is_silent_controller(find: &ProtocolFind) -> bool {
    matches!(find.identity, Identity::Ads(_))
        && find
            .params
            .as_object()
            .is_none_or(|target| twincat::responding_ports(target).is_empty())
}

/// The protocol of the connection that uses what a source finds.
#[must_use]
pub(super) fn connection_protocol(source: SourceId) -> &'static str {
    match source {
        SourceId::Opcua => "opcua_client",
        other => other.as_str(),
    }
}

/// The device file of the GPIO chip `name`.
pub(super) fn device_file(name: &str) -> String {
    if name.starts_with('/') {
        name.to_owned()
    } else {
        format!("/dev/{name}")
    }
}

/// The name that a service gives itself.
fn service_name(find: &ProtocolFind) -> Option<String> {
    match &find.identity {
        Identity::Opcua(server) => text(server.application_name.as_deref()?),
        Identity::Ads(controller) => text(controller.computer_name.as_deref()?),
        Identity::Modbus(device) => {
            let parts = [&device.vendor_name, &device.product_code];
            let said: Vec<String> = parts
                .into_iter()
                .filter_map(|part| text(part.as_deref()?))
                .collect();
            (!said.is_empty()).then(|| said.join(" "))
        }
        _ => None,
    }
}

/// What a service is, such as `OPC UA server`.
pub(super) fn service_word(find: &ProtocolFind) -> String {
    let protocol = connection_protocol(find.protocol);
    cards::unnamed(protocol).map_or_else(|| protocol_name(protocol), str::to_owned)
}

/// A text that a device gives itself, as a card may show it: one short line, and none that looks like a
/// login.
#[must_use]
pub(super) fn text(said: &str) -> Option<String> {
    let plain: String = said
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = plain.to_ascii_lowercase();
    let secret = ["@", "password=", "token=", "secret=", "private_key="]
        .iter()
        .any(|part| lower.contains(part));
    if plain.is_empty() || secret {
        return None;
    }
    Some(if plain.chars().count() > LONGEST_TEXT {
        let cut: String = plain.chars().take(LONGEST_TEXT - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        plain
    })
}

/// How much of a text that a device gives itself fits on a card.
const LONGEST_TEXT: usize = 60;
