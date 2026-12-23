//! The words of the choice of a device's variables (specification 25 §5.4 and §11.2): what the pane
//! is for, what saving will do and did, and what helps when a device cannot be read.

use crate::view::types::BrowseKind;

// ---- the pane ----

#[must_use]
pub fn title(kind: BrowseKind) -> &'static str {
    match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => "Choose variables",
        BrowseKind::Channels => "Choose channels",
        BrowseKind::Expose => "Choose what to publish",
    }
}

/// What a tick means.
#[must_use]
pub fn hint(kind: BrowseKind) -> &'static str {
    match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => {
            "Tick what the program should use. truST declares each one as a variable of the program."
        }
        BrowseKind::Channels => "Tick the channels that the program uses.",
        BrowseKind::Expose => "Tick the variables of the program that others may read.",
    }
}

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
            "No channels yet. Add the modules of the bus in its settings, then choose their channels."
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
pub const CLOSE: &str = "Close";
pub const READ_AGAIN: &str = "Read again";
/// A reading that a defect of truST ended.
pub const NOT_READ: &str = "truST could not read it to the end.";
/// The accessible name of a tick box.
#[must_use]
pub fn use_this(path: &str) -> String {
    format!("Use {path}")
}

/// The switch for the new variables of a device, and for the variables that others see.
#[must_use]
pub fn writable(kind: BrowseKind) -> &'static str {
    if kind == BrowseKind::Expose {
        "Others may change them too"
    } else {
        "The program may change them"
    }
}
pub const WRITABLE_HELP: &str = "For the variables that you tick now.";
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

pub const SAVE: &str = "Save";
pub const NOTHING_CHANGED: &str = "Tick something to use it, or untick it to stop using it.";

/// The texts of the button for one and for several entries, where `{count}` stands for the number.
#[must_use]
pub fn add(kind: BrowseKind) -> [String; 2] {
    let (verb, one, many) = match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => ("Add", "variable", "variables"),
        BrowseKind::Channels => ("Add", "channel", "channels"),
        BrowseKind::Expose => ("Publish", "variable", "variables"),
    };
    [
        format!("{verb} 1 {one}"),
        format!("{verb} {{count}} {many}"),
    ]
}

#[must_use]
pub fn remove(kind: BrowseKind) -> [String; 2] {
    let (verb, one, many) = match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => ("Remove", "variable", "variables"),
        BrowseKind::Channels => ("Remove", "channel", "channels"),
        BrowseKind::Expose => ("Stop publishing", "variable", "variables"),
    };
    [
        format!("{verb} 1 {one}"),
        format!("{verb} {{count}} {many}"),
    ]
}

/// The text of the button that does both, where `{add}` and `{remove}` stand for the numbers.
#[must_use]
pub fn both(kind: BrowseKind) -> &'static str {
    if kind == BrowseKind::Expose {
        "Publish {add}, stop {remove}"
    } else {
        "Add {add}, remove {remove}"
    }
}

/// What a save did.
#[must_use]
pub fn saved(kind: BrowseKind, added: &[String], removed: &[String]) -> String {
    let nouns = if kind == BrowseKind::Channels {
        "channels"
    } else {
        "variables"
    };
    let mut parts = Vec::new();
    if !added.is_empty() {
        let verb = if kind == BrowseKind::Expose {
            "Published"
        } else {
            "Added"
        };
        parts.push(format!("{verb} {}.", listed(added, nouns)));
    }
    if !removed.is_empty() {
        let what = listed(removed, nouns);
        parts.push(if kind == BrowseKind::Expose {
            format!("Stopped publishing {what}.")
        } else {
            format!("Removed {what}.")
        });
    }
    parts.join(" ")
}

/// Up to three names, or how many there are.
fn listed(names: &[String], nouns: &str) -> String {
    match names {
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, three] => format!("{one}, {two} and {three}"),
        many => format!("{} {nouns}", many.len()),
    }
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
        listed(names, "of them")
    )
}

pub const SHOW_IN_PROGRAM: &str = "Show in the program";

#[must_use]
pub fn not_saved(reason: &str) -> String {
    format!("Nothing was saved. {reason}")
}

/// A device that nothing of is used has no place in the project.
#[must_use]
pub fn last_variable(device: &str) -> String {
    format!("{device} needs at least one variable. To stop using it, remove it from the project.")
}
#[must_use]
pub fn remove_device(device: &str) -> String {
    format!("Remove {device}")
}

pub const WAIT_FOR_RESULTS: &str = "Wait until the device was read.";
pub const NO_BUS: &str = "Add the EtherCAT bus first, then choose its channels.";
pub const NO_SERVER_YET: &str = "Add the server first, then choose what it publishes.";

/// The program and its variables are elsewhere.
#[must_use]
pub fn project_elsewhere(runtime: &str) -> String {
    format!(
        "The program of {runtime} is not on this computer. Open its project here to choose its \
         variables."
    )
}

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
        super::spoken_first(runtime)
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
/// Where the login of a device in the project is.
pub const OPEN_SETTINGS: &str = "Settings";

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
            "Choose a security that the server offers in the settings.",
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
pub const TRUST_SERVER: &str = "Trust this server";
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
pub const SAVE_CERTIFICATE: &str = "Save the certificate";
/// The name that the saved certificate suggests.
pub const CERTIFICATE_FILE: &str = "trust-opcua-client.der";
pub const SIGN_IN: &str = "Sign in";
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
pub const CHOOSE_VARIABLES: &str = "Choose variables";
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
pub const READING: &str = "Reading…";
#[must_use]
pub fn read_port(port: u16) -> String {
    format!("Read port {port}")
}
pub const ANOTHER_PORT: &str = "Another port";
pub const PORT: &str = "ADS port";
pub const READ: &str = "Read";
pub const PORT_HELP: &str = "Each port of a TwinCAT controller has variables of its own.";
pub const ADS_PORT_RANGE: &str = "A port is a whole number from 1 to 65535.";
/// The name of a controller that says none.
pub const ADS_DEVICE: &str = "TwinCAT";

pub const ROUTE_TITLE: &str = "The controller does not know this computer yet";
pub const ROUTE_HELP: &str = "A TwinCAT controller answers only computers that it has a route to. \
Sign in as its administrator once, and truST creates the route.";
pub const ADMINISTRATOR: &str = "Administrator";
pub const CREATE_ROUTE: &str = "Create route";
pub const ROUTE_CREATED: &str = "The controller knows this computer now.";
pub const ROUTE_NEEDS_LOGIN: &str = "Enter the login of the controller's administrator.";
pub const ROUTE_NEEDS_TARGET: &str = "Read the port again first, then create the route.";
pub const ROUTE_BY_HAND: &str = "Create it on the controller instead";
/// The button that copies a file which creates the route, by the file's kind.
#[must_use]
pub fn copy_route(kind: &str) -> Option<&'static str> {
    match kind {
        "powershell" => Some("Copy the PowerShell script"),
        "static_routes_xml" => Some("Copy the entry for StaticRoutes.xml"),
        _ => None,
    }
}
