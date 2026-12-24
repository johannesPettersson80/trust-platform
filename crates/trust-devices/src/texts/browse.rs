//! The words of the choice of a device's variables (specification 25 §5.4 and §11.2): what the pane
//! is for, what saving will do and did, and what helps when a device cannot be read.

pub use super::buttons::{
    CHOOSE_VARIABLES, CLOSE, CREATE_ROUTE, READ, READ_AGAIN, SAVE, SAVE_CERTIFICATE,
    SETTINGS as OPEN_SETTINGS, SHOW_IN_PROGRAM, SIGN_IN, TRUST_SERVER,
};

/// What stands in the place of the variables while they are read.
pub const READING: &str = "Reading…";

use crate::view::types::BrowseKind;

// ---- the pane ----

#[must_use]
pub fn title(kind: BrowseKind) -> &'static str {
    match kind {
        BrowseKind::Channels => super::buttons::CHOOSE_CHANNELS,
        BrowseKind::Nodes | BrowseKind::AdsTags | BrowseKind::Expose => {
            super::buttons::CHOOSE_VARIABLES
        }
    }
}

/// What a tick means and, for a server of truST, what holds without one: an ADS server publishes nothing then,
/// an OPC UA server every variable.
#[must_use]
pub fn hint(kind: BrowseKind, protocol: &str) -> &'static str {
    match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => {
            "Tick what the program should use. truST declares each one as a variable of the program."
        }
        BrowseKind::Channels => {
            "Tick the channels that the program uses. truST declares each one as a variable of the program."
        }
        BrowseKind::Expose if protocol == "ads_server" => {
            "Tick the variables of the program that others may read. Without a tick, they read none."
        }
        BrowseKind::Expose => {
            "Tick the variables of the program that others may read. Without a tick, they read every one, \
             up to the limit of the server."
        }
    }
}

/// What the bus does whatever is ticked.
pub const EVERY_CHANNEL: &str =
    "The bus still reads every input and switches every output. An output that the \
                                 program does not use stays off.";

/// While the device is being read.
#[must_use]
pub fn reading(kind: BrowseKind, device: &str) -> String {
    let what = match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => "variables",
        BrowseKind::Channels => "channels",
        BrowseKind::Expose => return "Reading the variables of the program…".to_owned(),
    };
    if device.is_empty() {
        format!("Reading the {what}…")
    } else {
        format!("Reading the {what} of {device}…")
    }
}

/// A device that offers nothing.
#[must_use]
pub fn nothing_offered(kind: BrowseKind) -> &'static str {
    match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => "It has no variables that truST can read.",
        BrowseKind::Channels => {
            "No channels yet. Add the terminals of the bus in its settings, then choose their channels."
        }
        BrowseKind::Expose => {
            "The program has no global variables yet. Declare one in VAR_GLOBAL to publish it."
        }
    }
}

#[must_use]
pub fn find(kind: BrowseKind) -> &'static str {
    if kind == BrowseKind::Channels {
        "Find a channel"
    } else {
        "Find a variable"
    }
}

pub const NOTHING_FOUND: &str = "Nothing matches.";
pub const NOTHING_FOUND_YET: &str =
    "Nothing matches in the groups that were read. Open the others to look there too.";
pub const MORE_MATCHES: &str = "There are more. Type more of the name to find yours.";
/// A reading that a defect of truST ended.
pub const NOT_READ: &str = "truST could not read it to the end.";
/// The channel with the `number` that is printed on its terminal, which is a `model` at `place` on the bus.
#[must_use]
pub fn channel(number: u32, model: Option<&str>, place: &str) -> String {
    let of = model
        .map(|model| format!(" of {model}"))
        .unwrap_or_default();
    format!("Channel {number}{of} at place {place}")
}

/// The accessible name of a tick box.
#[must_use]
pub fn use_this(path: &str) -> String {
    format!("Use {path}")
}

/// The switch for the new variables of a device, and for the variables that others see.
#[must_use]
pub fn writable(kind: BrowseKind) -> &'static str {
    if kind == BrowseKind::Expose {
        "Others may also write them"
    } else {
        "The program may also write them"
    }
}

/// What the switch does.
#[must_use]
pub fn writable_help(kind: BrowseKind) -> &'static str {
    if kind == BrowseKind::Expose {
        "Without it, others only read the variables that you tick from now on."
    } else {
        "Without it, the program only reads the variables that you tick from now on."
    }
}
/// A published variable that the others may change too, beside its type.
pub const CAN_BE_CHANGED: &str = "Can be changed";
/// A variable that its device lets nobody write. That one can be written goes without saying.
pub const READ_ONLY: &str = "Read only";

/// The entries that the project uses and the device no longer shows.
#[must_use]
pub fn gone(kind: BrowseKind) -> &'static str {
    if kind == BrowseKind::Expose {
        "Not in the program any more"
    } else {
        "In use, but not found on the device"
    }
}

/// What the project uses, while groups that may hold it were not read.
pub const USED_ELSEWHERE: &str = "Used by the program, in groups that are not open";
/// A server with more variables than one answer holds.
pub const READ_WHEN_OPENED: &str =
    "This is a large server. What is in the closed groups is read when you open them.";

/// Why a variable cannot be chosen.
pub const TYPE_NOT_READABLE: &str = "truST cannot read this type.";
#[must_use]
pub fn published_by(rule: &str) -> String {
    format!("Published by {rule}, which you change in the settings.")
}

// ---- saving ----

pub const NOTHING_CHANGED: &str = "Tick something to use it, or untick it to stop using it.";

/// What a save does, beside its button, for one and for several entries, where `{count}` stands for
/// the number.
#[must_use]
pub fn add(kind: BrowseKind) -> [String; 2] {
    let (verb, one, many) = match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => ("Adds", "variable", "variables"),
        BrowseKind::Channels => ("Adds", "channel", "channels"),
        BrowseKind::Expose => ("Publishes", "variable", "variables"),
    };
    [
        format!("{verb} 1 {one}."),
        format!("{verb} {{count}} {many}."),
    ]
}

#[must_use]
pub fn remove(kind: BrowseKind) -> [String; 2] {
    let (verb, one, many) = match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => ("Removes", "variable", "variables"),
        BrowseKind::Channels => ("Removes", "channel", "channels"),
        BrowseKind::Expose => ("Stops publishing", "variable", "variables"),
    };
    [
        format!("{verb} 1 {one}."),
        format!("{verb} {{count}} {many}."),
    ]
}

/// What a save that does both does, for one and for several new entries, where `{add}` and `{remove}` stand
/// for the numbers.
#[must_use]
pub fn both(kind: BrowseKind) -> [String; 2] {
    let removes = if kind == BrowseKind::Expose {
        "stops publishing"
    } else {
        "removes"
    };
    add(kind).map(|adds| {
        let adds = adds.trim_end_matches('.').replace("{count}", "{add}");
        format!("{adds}, {removes} {{remove}}.")
    })
}

/// What a save did.
#[must_use]
pub fn saved(kind: BrowseKind, added: &[String], removed: &[String]) -> String {
    let mut parts = Vec::new();
    if !added.is_empty() {
        let verb = if kind == BrowseKind::Expose {
            "Published"
        } else {
            "Added"
        };
        parts.push(format!("{verb} {}.", named(added)));
    }
    if !removed.is_empty() {
        let what = named(removed);
        parts.push(if kind == BrowseKind::Expose {
            format!("Stopped publishing {what}.")
        } else {
            format!("Removed {what}.")
        });
    }
    parts.join(" ")
}

fn named(names: &[String]) -> String {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    super::listed(&names)
}

/// Variables without a device that the program still uses.
#[must_use]
pub fn still_used(names: &[String]) -> String {
    let stays = if names.len() == 1 {
        "it stays"
    } else {
        "they stay"
    };
    format!(
        "The program still uses {}, so {stays} declared without a device.",
        named(names)
    )
}

#[must_use]
pub fn not_saved(reason: &str) -> String {
    format!("Nothing was saved. {reason}")
}

/// A device that nothing of is used has no place in the project.
#[must_use]
pub fn last_variable(device: &str) -> String {
    format!("{device} needs at least one variable. To stop using it, remove it from the project.")
}

pub const WAIT_FOR_RESULTS: &str = "Wait until the device was read.";
pub const NO_BUS: &str = "Add the EtherCAT bus first, then choose its channels.";
pub const NO_SERVER_YET: &str = "Add the server first, then choose what it publishes.";

// ---- a device that cannot be read ----

pub const BROWSE_FAILED: &str = "It could not be read";
pub const NO_SOURCE: &str = "The choice does not say which device it belongs to.";
#[must_use]
pub fn did_not_decode(error: &impl std::fmt::Display) -> String {
    format!("The choice did not decode: {error}")
}
#[must_use]
pub fn connection_not_shown(connection: &str) -> String {
    format!("The device {connection} is no longer on the canvas.")
}
#[must_use]
pub fn runtime_did_not_answer(runtime: &str) -> String {
    format!(
        "{} reads the device from where it runs, and it does not answer.",
        super::subject(runtime)
    )
}
pub const NO_PROJECT: &str = "Open a project folder first.";
#[must_use]
pub fn not_browsable(protocol: &str) -> String {
    format!(
        "{} has nothing to choose.",
        super::connections::protocol_name(protocol)
    )
}
/// Why the choice cannot be opened: the runtime that reads the device does not answer.
pub const NOT_BROWSED: &str = "Connect the runtime first: it reads the device from where it runs.";

/// What helps when a server does not offer the security of the settings.
pub const ANOTHER_SECURITY: &str = "Choose a security that the server offers in the settings.";
/// The security that the settings ask for and the server does not offer.
#[must_use]
pub fn asked_for_security(security: &str) -> String {
    format!("The settings ask for {security}. {ANOTHER_SECURITY}")
}

/// The security of an OPC UA connection in the words of its choices, from its `policy` and its `mode`. Settings
/// that name none ask for none.
#[must_use]
pub fn opcua_security(policy: Option<&str>, mode: Option<&str>) -> String {
    let policy = match policy {
        Some("basic256sha256") => "Basic256Sha256",
        Some("aes128sha256rsaoaep") => "Aes128-Sha256-RsaOaep",
        _ => return "a connection without encryption".to_owned(),
    };
    match mode {
        Some("sign_and_encrypt") => format!("{policy} with signed and encrypted messages"),
        Some("sign") => format!("{policy} with signed messages"),
        _ => format!("{policy} with messages that are not protected"),
    }
}

/// An error with its title, what helps, and whether the settings of the device are the place.
#[must_use]
pub fn problem(code: &str, device: &str) -> Option<(String, &'static str)> {
    let device = if device.is_empty() {
        "The device"
    } else {
        device
    };
    Some(match code {
        "cert_untrusted" => (
            format!("{device} is not trusted yet"),
            "Is it the server that you expect? Trust it once, and truST recognises it from now on.",
        ),
        "client_cert_refused" => (
            format!("{device} does not accept truST yet"),
            super::connections::LET_TRUST_IN,
        ),
        "auth_required" => (
            format!("{device} asks for a login"),
            "Sign in with a user that may read its variables.",
        ),
        "unsupported_security_profile" => (
            format!("{device} does not offer this security"),
            ANOTHER_SECURITY,
        ),
        "endpoint_unreachable" => (
            format!("{device} does not answer"),
            "Check that it is switched on, that its address is right and that both are on the same \
             network.",
        ),
        "browse_denied" => (
            format!("{device} does not show its variables"),
            "It refuses to list them for this user. Sign in with one that may see them.",
        ),
        "ads_port_unavailable" => (
            "This port does not answer".to_owned(),
            "Check that its program runs on the controller, then read it again.",
        ),
        "symbol_upload_unsupported" => (
            "This port does not list its variables".to_owned(),
            "Turn on the symbols of this program in TwinCAT, or choose another port.",
        ),
        "empty_symbol_table" => (
            "This port has no variables that truST can read".to_owned(),
            "Choose another port of the controller.",
        ),
        _ => return None,
    })
}
/// The certificate of a server that nobody trusted yet.
#[must_use]
pub fn certificate(sum: &str) -> String {
    format!("Its certificate: {}", super::story::fingerprint(sum))
}
/// What lets truST into a server that does not know its certificate, by the name and the
/// thumbprint that the server's list shows.
#[must_use]
pub fn let_trust_in(name: &str, thumbprint: &str) -> String {
    format!(
        "{} Its name is \u{201c}{name}\u{201d}, its thumbprint {}.",
        super::connections::LET_TRUST_IN,
        super::story::fingerprint(thumbprint)
    )
}
/// The name that the saved certificate suggests.
pub const CERTIFICATE_FILE: &str = "trust-opcua-client.der";
pub const LOGIN_INCOMPLETE: &str = "Enter the user name and the password.";
pub const LOGIN_REFUSED: &str = "It did not take this login. Check the user name and the password.";
pub const USER_NAME: &str = "User name";
pub const PASSWORD: &str = "Password";
#[must_use]
pub fn enter(label: &str) -> String {
    format!("Enter the {}.", label.to_lowercase())
}
/// The login that the project has does not open the server.
pub const SAVED_LOGIN_REFUSED: &str =
    "The saved login does not open it. Change it in the settings.";

// ---- a server or a controller by its address ----

#[must_use]
pub fn by_address(protocol: &str) -> (&'static str, &'static str) {
    if protocol == "ads" {
        (
            "192.168.0.10",
            "The address of the TwinCAT controller. truST asks it for its variables.",
        )
    } else {
        (
            "192.168.0.10:4840",
            "The address of the OPC UA server. truST asks it for its variables.",
        )
    }
}
pub const ADDRESS: &str = "Address";
pub const ENTER_ADDRESS: &str = "Enter the address.";
/// What a `TwinCAT` controller is known by among others, which it tells itself unless something is in between.
pub const NET_ID: &str = "AMS Net ID";
pub const NET_ID_EXAMPLE: &str = "5.23.91.12.1.1";
pub const NET_ID_HELP: &str =
    "The controller tells it by itself. Enter it only when it does not: on the \
controller, the TwinCAT symbol in the task bar shows it under About TwinCAT.";
/// A controller did not answer when it was asked for it.
pub const ENTER_NET_ID: &str =
    "If the address is right, the controller does not tell its AMS Net ID. Enter it here.";
pub const NET_ID_FORM: &str =
    "An AMS Net ID is six numbers with dots between them, such as 5.23.91.12.1.1.";
/// Why a question comes before the first variables of a controller on another computer.
pub const ADS_IS_OPEN: &str =
    "The protocol of TwinCAT has no encryption. Others on the network can read \
and change these values.";
#[must_use]
pub fn no_server(protocol: &str, address: &str) -> String {
    let what = if protocol == "ads" {
        "No TwinCAT controller"
    } else {
        "No OPC UA server"
    };
    format!("{what} answers at {address}. Check the address and that it is switched on.")
}

// ---- the ports and the route of a TwinCAT controller ----

/// The ports that a controller usually has, each with what runs there.
pub const PORTS: [(u16, &str); 4] = [
    (301, "I/O"),
    (501, "Motion"),
    (851, "PLC 1"),
    (852, "PLC 2"),
];
#[must_use]
pub fn port_title(port: u16) -> String {
    PORTS.iter().find(|(known, _)| *known == port).map_or_else(
        || format!("Port {port}"),
        |(_, name)| format!("{name} (port {port})"),
    )
}
#[must_use]
pub fn count(count: usize) -> String {
    if count == 1 {
        "1 variable".to_owned()
    } else {
        format!("{count} variables")
    }
}
pub const ANOTHER_PORT: &str = "Another port";
pub const PORT: &str = "ADS port";
pub const PORT_HELP: &str = "Each port of a TwinCAT controller has variables of its own.";
pub const ADS_PORT_RANGE: &str = "A port is a whole number from 1 to 65535.";
/// The name of a controller that says none.
pub const ADS_DEVICE: &str = "TwinCAT";

/// A controller that has no route to the computer that runs the program of `runtime`.
#[must_use]
pub fn no_route(runtime: &str) -> String {
    format!("The controller does not know {} yet", computer_of(runtime))
}
/// The computer that runs the program of `runtime`: this one for the simulator, and where there is none yet.
#[must_use]
pub fn computer_of(runtime: &str) -> String {
    if runtime.is_empty() || runtime == super::graph::SIMULATOR {
        "this computer".to_owned()
    } else {
        format!("the computer of {}", super::spoken(runtime))
    }
}
/// The controller itself, among the two ends of a route.
pub const CONTROLLER: &str = "The controller";
pub const ROUTE_HELP: &str = "A TwinCAT controller answers only computers that it has a route to. \
Sign in as its administrator once, and truST creates the route.";
pub const ADMINISTRATOR: &str = "Administrator";
/// The route to the computer of `runtime` is there.
#[must_use]
pub fn route_created(runtime: &str) -> String {
    format!("The controller knows {} now.", computer_of(runtime))
}
pub const ROUTE_NEEDS_LOGIN: &str = "Enter the login of the controller's administrator.";
pub const ROUTE_NEEDS_TARGET: &str = "Read the port again first, then create the route.";
pub const ROUTE_BY_HAND: &str = "Create it on the controller instead";
/// The button that copies a file which creates the route, by the file's kind.
#[must_use]
pub fn copy_route(kind: &str) -> Option<&'static str> {
    match kind {
        "powershell" => Some(super::buttons::COPY_SCRIPT),
        "static_routes_xml" => Some(super::buttons::COPY_ROUTE_ENTRY),
        _ => None,
    }
}
