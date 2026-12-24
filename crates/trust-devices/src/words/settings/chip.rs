//! What a chip keeps itself.

use super::{group, more, row, Group, Row};

const FILE: &str = "device.toml";

const FIXED: &str = "dhcp lets the network choose; else a fixed one such as 192.168.1.50/24.";
const GATEWAY: &str = "Only for a fixed address: the router that leads to other networks.";
const SERVERS: &str = "Only for a fixed address: who knows the names in the network.";

pub(super) const GROUPS: &[Group] = &[group(FILE, "", CHIP)];

const CHIP: &[Row] = &[
    row(
        "device.name",
        "Name",
        "What the chip is called in the network. Letters, digits and -.",
    ),
    row(
        "network.wifi.ssid",
        "Network",
        "The name of the Wi-Fi network that the chip joins.",
    ),
    row(
        "network.wifi.password",
        "Password",
        "Of the Wi-Fi network. Empty for one that is open.",
    ),
    row("network.wifi.address", "Address", FIXED),
    more("network.wifi.gateway", "Router", GATEWAY),
    more("network.wifi.dns", "Name servers", SERVERS),
    more(
        "network.wifi.country",
        "Country",
        "Such as SE or DE. It decides which radio channels are allowed.",
    ),
    row("network.ethernet.address", "Address", FIXED),
    more("network.ethernet.gateway", "Router", GATEWAY),
    more("network.ethernet.dns", "Name servers", SERVERS),
    row(
        "control.token",
        "Access token",
        "Without one, the chip can only be reached over its USB cable.",
    ),
    more(
        "control.port",
        "Port",
        "Where the chip listens in the network.",
    ),
    row(
        "bluetooth.enabled",
        "On",
        "The chip can be found over Bluetooth.",
    ),
    row(
        "time.server",
        "Time server",
        "Where the chip gets the time from, such as pool.ntp.org.",
    ),
    row(
        "signing.trusted_keys",
        "Trusted keys",
        "The chip takes only programs of these keys. With none, it takes all.",
    ),
    row(
        "hardware.crystal_hz",
        "Crystal",
        "Its frequency, where the chip cannot measure it.",
    ),
    row(
        "hardware.ethernet_phy",
        "Ethernet part",
        "Its type, where the chip cannot tell.",
    ),
];
