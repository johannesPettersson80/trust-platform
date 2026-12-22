//! The words of a search for devices and of its options (specification 25 §2): the kinds of things it finds,
//! where it looks, how each kind ended, and what a comparison with the project says.

// ---- what is searched for ----

/// The name of a kind of thing, as the options and the comparison show it.
#[must_use]
pub fn source_name(source: &str) -> String {
    let name = match source {
        "trust_runtime" => "truST runtimes",
        "ads" => "TwinCAT controllers",
        "modbus_tcp" => "Modbus devices",
        "mqtt" => "MQTT brokers",
        "opcua" => "OPC UA servers",
        "ethercat" => "EtherCAT bus",
        "gpio" => "Pins",
        "serial" => "Serial ports",
        "usb" => "USB",
        "bluetooth" => "Bluetooth",
        "computer" => "Computers",
        _ => return words(source),
    };
    name.to_owned()
}

/// One thing of a kind, as the comparison names it.
#[must_use]
pub fn one_of(source: &str) -> String {
    let name = match source {
        "trust_runtime" => super::found::RUNTIME,
        "ads" => "TwinCAT controller",
        "modbus_tcp" => "Modbus device",
        "mqtt" => "MQTT broker",
        "opcua" => "OPC UA server",
        "ethercat" => "EtherCAT terminal",
        "gpio" => "Pin",
        "serial" => super::found::SERIAL_PORT,
        "usb" => super::found::USB_DEVICE,
        "computer" => super::found::COMPUTER,
        _ => return words(source),
    };
    name.to_owned()
}

/// How a thing was found, in words.
#[must_use]
pub fn found_through(way: &str) -> String {
    let label = match way {
        "mdns" => "It announces itself",
        "mesh" => "Mesh",
        "tcp_connect" => "It answers at its address",
        "ads_broadcast" => "It answered a call to the network",
        "ads_identify" => "ADS identity",
        "ads_port_browse_results" => "ADS port",
        "ads_port_unavailable" => "ADS port without an answer",
        "lds" => "OPC UA discovery server",
        "opcua_get_endpoints" => "It lists its endpoints",
        "tls_handshake" => "Encrypted connection",
        "mqtt_connack" => "MQTT, it takes a connection",
        "mqtt_connack_rejected" | "mqtt_connack_auth_rejected" => "MQTT, it wants a login",
        "modbus_device_id" | "modbus_device_id_exception" => "Modbus identification",
        "modbus_safe_read" | "modbus_safe_read_exception" => "Modbus, a register was read",
        "usb_descriptor" | "usb_devices" => "USB",
        "usb_bootloader" => "USB boot loader",
        "usb_network" => "USB network",
        "ssh_identification" => "SSH",
        "port_listing" | "serial_ports" => "Serial port",
        "gpio_sysfs" => "Pins",
        "ethercat_bus" | "ethercat_mock" => "EtherCAT bus",
        _ => return words(way),
    };
    label.to_owned()
}

/// A token read in words: underscores become spaces and the first letter is capitalized.
fn words(token: &str) -> String {
    let spaced = token.trim().replace('_', " ");
    let mut characters = spaced.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

// ---- the options ----

/// The title of the options.
pub const TITLE: &str = "Search options";
/// The label of their close button.
pub const CLOSE: &str = super::browse::CLOSE;

/// The heading of the address and the subnet.
pub const HEADING_TARGETS: &str = "Look at an address";
/// The label of the address.
pub const HOSTS: &str = "Address";
/// An example of it.
pub const HOSTS_EXAMPLE: &str = "192.168.0.10";
/// The label of the subnet.
pub const CIDR: &str = "Whole network";
/// An example of it.
pub const CIDR_EXAMPLE: &str = "192.168.0.0/24";

/// The heading of the kinds.
pub const HEADING_KINDS: &str = "Look for";
/// The kinds that are in the network.
pub const IN_THE_NETWORK: &str = "In the network";
/// The kinds that are on the computer that searches.
pub const ON_THE_COMPUTER: &str = "On the computer itself";
/// The kinds that only a runtime reaches.
pub const AT_A_RUNTIME: &str = "On a runtime's own hardware";
/// How a Modbus device is found.
pub const MODBUS_NOTE: &str = "Asks every address of the network.";
/// How a server or a broker is found that does not announce itself.
pub const ANNOUNCED_NOTE: &str = "One that does not announce itself needs its address, above.";
/// Which computers are found.
pub const COMPUTERS_NOTE: &str = "Those that you can sign in to over SSH.";
/// What a scan of a fieldbus does.
pub const FIELDBUS_NOTE: &str = "Can disturb a machine that runs. It asks you first.";

/// The heading of the places to search from.
pub const HEADING_FROM: &str = "Search from";
/// What searching from another place is for.
pub const FROM_HELP: &str =
    "A runtime searches the networks that it is in, its EtherCAT bus and its pins.";

/// Starts the search.
pub const SEARCH: &str = "Search";
/// Ends it.
pub const CANCEL: &str = super::forms::CANCEL;
/// Why it cannot start without a kind.
pub const TICK_A_KIND: &str = "Tick at least one kind of thing to look for.";
/// Opens the setting with the ports that `TwinCAT` controllers are asked on.
pub const ADS_PORTS: &str = "Ports to ask on TwinCAT controllers…";
/// That setting.
pub const ADS_PORTS_SETTING: &str = "trust.ads.discoveryPorts";
/// Shows the finds that the project ignores.
pub const SHOW_IGNORED: &str = "Show what this project ignores";

/// Leaves a find out of the searches of this project.
pub const IGNORE: &str = "Ignore in this project";
/// Takes it back.
pub const STOP_IGNORING: &str = "Stop ignoring";

// ---- why a kind cannot be searched for ----

/// The runtime's own hardware, while this computer searches and a runtime could.
pub const CHOOSE_A_RUNTIME: &str = "Choose a runtime under Search from.";
/// The same while no runtime answers.
pub const START_A_RUNTIME: &str = "Only a runtime reaches it. Start one first.";
/// Computers, while a runtime searches.
pub const ONLY_THIS_COMPUTER: &str = "Only this computer looks for computers.";

/// Why a runtime that does not answer cannot search.
#[must_use]
pub fn does_not_answer(runtime: &str) -> String {
    format!("{} does not answer.", super::spoken_first(runtime))
}

/// The question before a search that reads an EtherCAT bus: the bus, its adapter when the runtime's own
/// connection names one, and what the search does to it.
#[must_use]
pub fn ethercat_confirmation(adapter: Option<&str>) -> String {
    let which = adapter.map_or_else(
        || "the runtime's EtherCAT port".to_owned(),
        |adapter| format!("port {adapter}"),
    );
    format!(
        "This reads every terminal on the EtherCAT bus at {which}. It does not switch any output, but it can disturb a machine that is running. Search the bus?"
    )
}

// ---- how the last search ended ----

/// The heading of the results by kind.
pub const HEADING_RESULTS: &str = "Last search";
/// It still looks.
pub const SEARCHING: &str = "Looking…";
/// The user ended the search.
pub const CANCELLED: &str = "Cancelled";
/// It did not run.
pub const SKIPPED: &str = "Not searched";
/// Nothing was found.
pub const NONE_FOUND: &str = "None";

/// `count` things were found.
#[must_use]
pub fn found(count: u32) -> String {
    match count {
        0 => NONE_FOUND.to_owned(),
        count => format!("{count} found"),
    }
}

/// The search ended before everything was asked; `count` things were found until then.
#[must_use]
pub fn unfinished(count: u32) -> String {
    match count {
        0 => "Not finished in time".to_owned(),
        count => format!("{count} found, not finished in time"),
    }
}

/// `TwinCAT` controllers were found, and none of their `ports` answered.
#[must_use]
pub fn silent_controllers(ports: &[u16]) -> String {
    let list: Vec<String> = ports.iter().map(u16::to_string).collect();
    format!(
        "None of the ports {} answers. TwinCAT does not know this computer yet, or no PLC program runs on it.",
        list.join(", ")
    )
}

/// A runtime found something that this version of truST has no name for.
pub const UPDATE_TRUST: &str = "The runtime found something that this version of truST does not know. Update truST to see it.";

// ---- a search that cannot run ----

/// A typed address that is none.
#[must_use]
pub fn not_an_address(typed: &str) -> String {
    format!("'{typed}' is not an address. Type a name or an IP address, such as {HOSTS_EXAMPLE} or plc.local:502.")
}

/// A typed network that is none, or that is too large.
#[must_use]
pub fn not_a_network(typed: &str) -> String {
    format!("'{typed}' is not a network that can be searched. Type it like {CIDR_EXAMPLE}; the number after the slash is 24 or more.")
}

/// This computer cannot search.
#[must_use]
pub fn cannot_start(reason: &str) -> String {
    format!("The search did not start: {reason}")
}

/// The computer gave the search no thread to run on.
pub const NOT_STARTED: &str = "The search did not start. Try again.";

/// The runtime is not on the canvas any more, or has no address.
pub const RUNTIME_GONE: &str = "That runtime is not on the canvas any more. Search from another place.";

/// The runtime wants a token, or another one.
#[must_use]
pub fn wants_token(runtime: &str) -> String {
    format!(
        "{} wants its access token before it searches. Select it and enter the token.",
        super::spoken_first(runtime)
    )
}

/// The runtime refused the search, and said why.
#[must_use]
pub fn refused(runtime: &str, reason: &str) -> String {
    format!(
        "{} does not search: {reason}",
        super::spoken_first(runtime)
    )
}

/// The runtime did not answer.
#[must_use]
pub fn no_answer(runtime: &str) -> String {
    format!(
        "{} does not answer, so it cannot search.",
        super::spoken_first(runtime)
    )
}

/// The runtime's truST is older than its search.
#[must_use]
pub fn too_old(runtime: &str) -> String {
    format!(
        "{} has a truST version that cannot search yet. Update it first.",
        super::spoken_first(runtime)
    )
}

// ---- the project's choices ----

/// A choice that only a project can remember.
pub const OPEN_A_PROJECT: &str = "Open a project first. It remembers what you ignore.";

/// The project's file of choices cannot be read.
#[must_use]
pub fn choices_unreadable(reason: &str) -> String {
    format!("What this project remembers of its searches cannot be read: {reason}")
}

/// The project's file of choices cannot be written.
#[must_use]
pub fn choices_unsaved(reason: &str) -> String {
    format!("The choice could not be saved: {reason}")
}

// ---- the comparison with the project ----

/// Shows it.
pub const COMPARE: &str = "Compare with project";
/// Hides it.
pub const HIDE_COMPARISON: &str = "Hide comparison";
/// Why it has to wait.
pub const COMPARE_RUNNING: &str = "Wait for the search to end.";
/// Why there is nothing to compare.
pub const COMPARE_NO_SEARCH: &str = "Search first.";
/// Why a cancelled search cannot be compared.
pub const COMPARE_CANCELLED: &str = "The last search was cancelled before it had looked everywhere.";
/// The heading of the four lists.
pub const COMPARED: &str = "Compared with the project";
/// The devices of the project that did not answer.
pub const HEADING_MISSING: &str = "In the project, not found";
/// Without one.
pub const EMPTY_MISSING: &str = "Every device of the project was found.";
/// The devices that the project does not use.
pub const HEADING_UNUSED: &str = "Found, not in the project";
/// Without one.
pub const EMPTY_UNUSED: &str = "The project uses every device that was found.";
/// The devices that are not what the project says.
pub const HEADING_DIFFERS: &str = "Different from the project";
/// Without one.
pub const EMPTY_DIFFERS: &str = "Every device is what the project says.";
/// The devices that this search says nothing about.
pub const HEADING_NOT_COMPARED: &str = "Not compared";
/// Without one.
pub const EMPTY_NOT_COMPARED: &str = "Every device of the project was compared.";

/// The label of a fact that differs, such as `Product code` for `product_code`.
#[must_use]
pub fn difference_label(fact: &str) -> String {
    match fact {
        "vendor_name" => "Maker".to_owned(),
        other => words(other),
    }
}

/// What the project has and what the device says for one fact.
#[must_use]
pub fn difference(fact: &str, configured: &str, found: Option<&str>) -> String {
    format!(
        "{}: the project has {configured}, the device says {}.",
        difference_label(fact),
        found.unwrap_or("nothing")
    )
}

/// A Modbus device of the project, such as `10.0.0.9:502, unit 1`.
#[must_use]
pub fn modbus_device(address: &str, unit_id: u8) -> String {
    format!("{address}, unit {unit_id}")
}

/// An EtherCAT terminal of the project, such as `EL2008 at position 2 on eth1`.
#[must_use]
pub fn ethercat_module(model: &str, position: u16, adapter: &str) -> String {
    format!("{model} at {}", ethercat_place(position, adapter))
}

/// Where an EtherCAT terminal is, such as `position 2 on eth1`.
#[must_use]
pub fn ethercat_place(position: u16, adapter: &str) -> String {
    format!("position {position} on {adapter}")
}

/// A `TwinCAT` controller of the project: its AMS Net ID, and its address when the connection has one.
#[must_use]
pub fn ads_system(ams_net_id: &str, host: &str) -> String {
    if host.is_empty() {
        ams_net_id.to_owned()
    } else {
        format!("{ams_net_id} at {host}")
    }
}

/// A device of the project that was not compared, and why.
#[must_use]
pub fn not_compared(device: &str, reason: &str) -> String {
    format!("{device} ({reason})")
}

/// A device that the project does not use: what it is, and where when its name does not say it.
#[must_use]
pub fn unused_device(kinds: &str, place: Option<&str>) -> String {
    place.map_or_else(|| kinds.to_owned(), |place| format!("{kinds} at {place}"))
}

/// The label of an AMS Net ID among a card's facts.
pub const ROW_AMS_NET_ID: &str = "AMS Net ID";
