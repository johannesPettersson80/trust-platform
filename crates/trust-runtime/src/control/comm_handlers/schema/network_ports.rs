//! The network ports of the runtime's computer that the forms of EtherCAT and CAN offer (specification
//! 11, "Communication schema"). The user knows which cable goes in where, not the name that the system
//! gave the port.

use std::fs;
use std::path::Path;

use serde::Serialize;

use super::CommProtocolSchema;

/// The hardware type of an Ethernet port (`ARPHRD_ETHER` in `linux/if_arp.h`).
const ETHERNET: &str = "1";
/// The hardware type of a CAN interface (`ARPHRD_CAN`).
const CAN: &str = "280";

/// A value that a text field offers, beside any other that the user types.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Suggestion {
    value: String,
    /// What tells the user which one it is.
    label: String,
}

/// Gives the fields that name a port the ports of this computer. `root` is its root folder.
pub(super) fn describe(protocols: &mut [CommProtocolSchema], root: &Path) {
    for protocol in protocols {
        let (names_a_port, ports) = match protocol.id {
            "ethercat" => ("adapter", ethercat(root)),
            "can" => ("line", can(root)),
            _ => continue,
        };
        for field in &mut protocol.fields {
            if field.id == names_a_port {
                field.suggestions = ports;
                break;
            }
        }
    }
}

/// The wired Ethernet ports, those with a cable first, then the line without hardware.
fn ethercat(root: &Path) -> Vec<Suggestion> {
    let mut ports: Vec<(u8, Suggestion)> = interfaces(root, ETHERNET)
        .into_iter()
        .filter(|name| {
            let holds = |entry: &str| folder(root, name).join(entry).exists();
            // A bridge or a container's port has no device; a Wi-Fi card has no cable.
            holds("device") && !holds("wireless") && !holds("phy80211")
        })
        .map(|name| {
            // The attribute of a port that is turned off cannot be read.
            let (order, cable) = match attribute(root, &name, "carrier").as_deref() {
                Some("1") => (0, "cable plugged in"),
                Some(_) => (1, "no cable"),
                None => (2, "turned off"),
            };
            let label = format!("{name}, {cable}");
            (order, Suggestion { value: name, label })
        })
        .collect();
    ports.sort_by_key(|(order, _)| *order);
    ports
        .into_iter()
        .map(|(_, port)| port)
        .chain([Suggestion {
            value: "mock".to_string(),
            label: "Without hardware".to_string(),
        }])
        .collect()
}

/// The CAN interfaces, also the virtual ones.
fn can(root: &Path) -> Vec<Suggestion> {
    interfaces(root, CAN)
        .into_iter()
        .map(|name| Suggestion {
            label: if attribute(root, &name, "operstate").as_deref() == Some("down") {
                format!("{name}, turned off")
            } else {
                name.clone()
            },
            value: name,
        })
        .collect()
}

/// The names of the interfaces of the hardware type `kind`, sorted; none on a system without
/// `/sys/class/net`.
fn interfaces(root: &Path, kind: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root.join("sys/class/net"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| attribute(root, name, "type").as_deref() == Some(kind))
        .collect();
    names.sort();
    names
}

fn folder(root: &Path, name: &str) -> std::path::PathBuf {
    root.join("sys/class/net").join(name)
}

fn attribute(root: &Path, name: &str, attribute: &str) -> Option<String> {
    let text = fs::read_to_string(folder(root, name).join(attribute)).ok()?;
    Some(text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use trust_test_support::unique_temp_path;

    /// A computer with the interfaces `ports`: each a name and its entries, a folder where the content
    /// is empty.
    fn computer(ports: &[(&str, &[(&str, &str)])]) -> std::path::PathBuf {
        let root = unique_temp_path("network-ports");
        for (name, entries) in ports {
            let folder = folder(&root, name);
            fs::create_dir_all(&folder).expect("an interface");
            for (entry, content) in *entries {
                let path = folder.join(entry);
                if content.is_empty() {
                    fs::create_dir(path).expect("a folder of it");
                } else {
                    fs::write(path, content).expect("an attribute of it");
                }
            }
        }
        root
    }

    fn offered(ports: &[Suggestion]) -> Vec<(&str, &str)> {
        ports
            .iter()
            .map(|port| (port.value.as_str(), port.label.as_str()))
            .collect()
    }

    /// Specification 11, "Communication schema": the EtherCAT form offers the wired ports of the
    /// computer, the ones with a cable first. Catches a user who has to find out what `eth0` is, and
    /// an offer of Wi-Fi, a container's bridge or this computer itself.
    #[test]
    fn ethercat_offers_the_wired_ports_and_a_line_without_hardware() {
        let root = computer(&[
            (
                "eth0",
                &[("type", "1\n"), ("device", ""), ("carrier", "0\n")],
            ),
            (
                "eth1",
                &[("type", "1\n"), ("device", ""), ("carrier", "1\n")],
            ),
            ("eth2", &[("type", "1\n"), ("device", "")]),
            (
                "wlan0",
                &[
                    ("type", "1\n"),
                    ("device", ""),
                    ("wireless", ""),
                    ("carrier", "1\n"),
                ],
            ),
            ("docker0", &[("type", "1\n"), ("carrier", "1\n")]),
            ("lo", &[("type", "772\n"), ("carrier", "1\n")]),
            ("can0", &[("type", "280\n"), ("device", "")]),
        ]);
        assert_eq!(
            offered(&ethercat(&root)),
            [
                ("eth1", "eth1, cable plugged in"),
                ("eth0", "eth0, no cable"),
                ("eth2", "eth2, turned off"),
                ("mock", "Without hardware"),
            ]
        );
        fs::remove_dir_all(&root).expect("the computer is removed");
    }

    /// The CAN form offers the CAN interfaces, and says which one is turned off, since the driver
    /// refuses it (specification 42 §5).
    #[test]
    fn can_offers_its_interfaces() {
        let root = computer(&[
            ("can1", &[("type", "280\n"), ("operstate", "down\n")]),
            ("can0", &[("type", "280\n"), ("operstate", "up\n")]),
            ("vcan0", &[("type", "280\n"), ("operstate", "unknown\n")]),
            (
                "eth0",
                &[("type", "1\n"), ("device", ""), ("carrier", "1\n")],
            ),
        ]);
        assert_eq!(
            offered(&can(&root)),
            [
                ("can0", "can0"),
                ("can1", "can1, turned off"),
                ("vcan0", "vcan0"),
            ]
        );
        fs::remove_dir_all(&root).expect("the computer is removed");
    }

    /// A computer that is no Linux has no such list: CAN offers nothing, and EtherCAT the line without
    /// hardware.
    #[test]
    fn a_computer_without_the_list_offers_no_port() {
        let root = unique_temp_path("network-ports-none");
        assert_eq!(offered(&can(&root)), []);
        assert_eq!(offered(&ethercat(&root)), [("mock", "Without hardware")]);
    }
}
