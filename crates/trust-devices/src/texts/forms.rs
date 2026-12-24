//! The texts of the add window and the forms (specification 25 §5.2, §5.4, §5.9 and §5.14).
//! The window's groups and entries for connections, their fields' labels and help, the option labels and
//! the list texts come from the communication catalog (specification 11), not from here.

pub use super::buttons::{
    ADD, ADD_ANYWAY, ADD_RUNTIME, CANCEL, CONTINUE_WITHOUT_ENCRYPTION,
    REMOVE_FROM_PROJECT as REMOVE, SAVE, TEST, TURN_OFF as DISABLE, TURN_ON as ENABLE,
};

pub use super::story::NOT_IN_THE_SIMULATOR;

use super::graph;

// ---- the add window ----

/// The group of the protocols that only a newer runtime knows (specification 25 §5.9).
pub const OTHER_CHOICES: &str = "Other";
/// The entry for a device that truST has no connection for.
pub const OWN_PROTOCOL: &str = "Your own protocol";
/// Its badge.
pub const OWN_PROTOCOL_BADGE: &str = "TCP";
/// What it is for, and what a click does.
pub const OWN_PROTOCOL_PURPOSE: &str =
    "Scales, scanners and anything else that speaks TCP or UDP. Opens the examples.";
/// The window without a catalog of connections.
pub const CATALOG_UNAVAILABLE: &str =
    "truST cannot tell which devices this runtime can use. Update truST, then try again.";
/// The window while no runtime could use a device.
pub const ADD_A_RUNTIME_FIRST: &str = "Add a runtime first. Its program is what uses the devices.";

// ---- a connection without encryption (specification 25 §5.14) ----

/// The question before values go to another computer without encryption.
pub const NOT_ENCRYPTED: &str = "This connection is not encrypted.";
/// What that means, and the other way.
pub const WHO_CAN_READ_IT: &str =
    "Others on the network can read its values, and its password if it \
     has one. When the broker offers encryption, turn on Encrypt instead.";

// ---- the forms of a connection (specification 25 §5.2, §5.3, §5.4 and §5.13) ----

/// The heading of the fields that work for nearly everybody as they are, which stay closed until
/// the user opens them (specification 25 §5.13).
pub const ADVANCED: &str = "More settings";

/// What does not work on a runtime whose computer runs `system`, such as `windows`, and what the user
/// does instead; `None` when the runtime reaches the hardware of `protocol` there.
#[must_use]
pub fn missing_on(protocol: &str, system: &str) -> Option<String> {
    if system.is_empty() || trust_runtime::io::driver_runs_on(protocol, system) {
        return None;
    }
    let what = match protocol {
        "ethercat" => {
            "where truST reaches no EtherCAT cable. Choose a runtime on Linux or macOS. To try your \
             program without hardware, choose Without hardware as the network port."
        }
        "can" => "and truST reaches a CAN bus only on Linux and on chips. Choose a runtime there.",
        _ => {
            "and truST reaches a board's own pins only on Linux and on chips. Choose a runtime \
             there, or use Simulated I/O to try your program."
        }
    };
    let system = graph::operating_system(system);
    Some(format!("This runtime runs on {system}, {what}"))
}
/// What the truST of a chip does not have: `protocol`, which the window calls `title`.
#[must_use]
pub fn not_on_a_chip(protocol: &str, title: &str) -> String {
    let what = match protocol {
        "opcua" => "OPC UA server",
        "ads_server" => "server for TwinCAT",
        "web" => "web pages",
        "mesh" => "connection to other truST runtimes",
        "opcua_client" => "connection to an OPC UA server",
        "ads" => "connection to a TwinCAT controller",
        "s7" => "connection to a Siemens S7 PLC",
        "enip" => "connection to a Rockwell Logix PLC",
        _ => title,
    };
    format!("The truST on a chip has no {what}. Choose a runtime on a computer.")
}
/// A runtime of an older truST, which has no `title` yet.
#[must_use]
pub fn not_known_there(title: &str) -> String {
    format!("This runtime does not know {title} yet. Update truST there, then try again.")
}
/// A second `EtherCAT` bus at `runtime`.
#[must_use]
pub fn second_bus(runtime: &str) -> String {
    format!(
        "{} drives an EtherCAT bus already, and a runtime drives one. Add the terminals to that bus, or \
         choose another runtime.",
        super::subject(runtime)
    )
}
/// A device whose variables truST declares, at a `runtime` whose project is elsewhere.
#[must_use]
pub fn declared_elsewhere(runtime: &str) -> String {
    format!(
        "truST declares the variables of this device in the project of {}, which is not on this computer. Open \
         that project to add the device, or choose another runtime.",
        super::spoken(runtime)
    )
}
/// Any device, at the chip `runtime` whose project is elsewhere: a chip stores no device by itself.
#[must_use]
pub fn chip_elsewhere(runtime: &str) -> String {
    format!(
        "A chip gets its devices with its program, and the project of {} is not on this computer. Open that \
         project to add the device, or choose another runtime.",
        super::spoken(runtime)
    )
}
/// What the removal does.
pub const REMOVE_CONFIRMATION: &str =
    "Remove it from the project? Its settings are deleted from the project's files.";
/// What a change of a connection did.
pub const SAVED: &str = "Saved";
/// What a removal did.
pub const REMOVED: &str = "Removed";
/// What turning a connection off did.
pub const TURNED_OFF: &str = "Turned off";
/// What turning a connection on did.
pub const TURNED_ON: &str = "Turned on";
/// What was done; for a runtime whose project is not here, with the runtime that has it now.
#[must_use]
pub fn done(done: &str, runtime: Option<&str>) -> String {
    let word = if done == REMOVED { "from" } else { "in" };
    runtime.map_or_else(
        || format!("{done}."),
        |runtime| format!("{done} {word} {}.", super::spoken(runtime)),
    )
}
/// The note of a connection that is turned off.
pub const DISABLED_NOTE: &str =
    "This connection is turned off. Its settings are kept, and the runtime leaves it out.";
/// Why a test of an OPC UA client failed: its server did not answer (specification 25 §5.10).
pub const OPCUA_UNREACHABLE: &str =
    "The OPC UA server is not reachable. Check its address, and that it is running.";
/// Why it failed: the server needs valid credentials.
pub const OPCUA_AUTH_REQUIRED: &str =
    "The server wants a login. Enter the user name and password, then test again.";
/// Why it failed: the server's certificate is not trusted.
pub const OPCUA_CERT_UNTRUSTED: &str =
    "The certificate of this server is not trusted yet. Choose variables shows it, and Trust this \
     server accepts it.";
/// Why it failed: the server does not accept the certificate of truST.
pub const OPCUA_CLIENT_REFUSED: &str =
    "The server does not accept truST yet. Accept truST's certificate in its settings, then test \
     again.";
/// Why it failed: the server offers neither the selected security policy nor its mode.
#[must_use]
pub fn opcua_unsupported_security(security: Option<&str>) -> String {
    format!(
        "The server does not offer {}. Choose another one in the settings, then test again.",
        security.unwrap_or("this kind of security")
    )
}
/// Why it failed: the server denied access.
pub const OPCUA_BROWSE_DENIED: &str =
    "The server does not let this user in. Check the user's rights on the server.";
/// Why a form's values were not sent: one of them is a secret, and the runtime is reached over
/// plain TCP from another computer (specification 25 §5.9).
pub const SECRET_NOT_SENT: &str =
    "The connection to this runtime is not encrypted, so truST sends no password over it. Set the \
     password on that device itself.";
/// The field error of that secret.
pub const SECRET_FIELD_NOT_SENT: &str =
    "Not sent: the connection to this runtime is not encrypted.";
/// A form of a protocol that the catalog does not hold.
pub const NO_NATIVE_SCHEMA: &str =
    "This runtime does not know this kind of device. Update truST there, then try again.";
/// A connection action that named no runtime.
pub const NO_RUNTIME: &str = "The action did not name the runtime.";
/// A runtime that the canvas does not show: only its identity is known, which says nothing to anybody.
pub const RUNTIME_NOT_SHOWN: &str =
    "This runtime is not on the canvas any more. Open Devices & Connections again.";
/// A runtime that did not answer while it is not the open project's own runtime.
#[must_use]
pub fn runtime_did_not_answer(runtime: &str) -> String {
    format!(
        "{} does not answer, and its project is not on this computer, so nothing was saved.",
        super::subject(runtime)
    )
}

// ---- the browse pane's `Create route` login form (specification 25 §5.4, its lines 387-394) ----

// ---- list editors ----

/// A list whose value is not a list.
pub const INVALID_LIST: &str = "What is stored here is not a list. Add its entries again.";

/// The heading of an item called `noun`, before its number: its first letter in capitals.
#[must_use]
pub fn item_title(noun: &str) -> String {
    let mut characters = noun.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// The label of the property `key` of an item: its underscores as spaces and each word's first
/// letter in capitals, such as `Ams Net Id` for `ams_net_id`.
#[must_use]
pub fn property_label(key: &str) -> String {
    let mut label = String::with_capacity(key.len());
    let mut word_starts = true;
    for character in key.chars() {
        let character = if character == '_' { ' ' } else { character };
        let in_word = character.is_ascii_alphanumeric();
        if word_starts && in_word {
            label.push(character.to_ascii_uppercase());
        } else {
            label.push(character);
        }
        word_starts = !in_word;
    }
    label
}

// ---- the checks of submitted values (specification 25 §5.9) ----

/// A number field that holds no whole number.
pub const ENTER_WHOLE_NUMBER: &str = "Enter a whole number.";
/// A choice field, or an on/off field, that holds none of its values.
pub const CHOOSE_LISTED_VALUE: &str = "Choose one of the listed values.";
/// A list field that holds no list.
pub const ENTER_JSON_ARRAY: &str = "This is not a list. Add its entries again.";
/// An entry of a table of names and texts, in the words for a runtime that has none of its own.
pub const ENTRY: &str = "entry";
/// Such a table without an entry.
pub const NO_ENTRY: &str = "No entry yet.";
/// The first side of such an entry.
pub const NAME: &str = "Name";
/// Its other side.
pub const VALUE: &str = "Value";
/// An entry whose name an earlier one has.
pub const IN_THE_LIST_ALREADY: &str = "This one is in the list already.";
/// A list item that holds no object.
pub const ENTER_JSON_OBJECT: &str = "This entry cannot be read. Remove it and add it again.";
/// A field that must not stay empty, with an example of what it takes when there is one.
#[must_use]
pub fn enter(example: Option<&str>) -> String {
    match example {
        Some(example) => format!("Enter a value, for example {example}."),
        None => "Enter a value.".to_owned(),
    }
}
/// A text field that holds no text.
pub const ENTER_TEXT: &str = "Enter a text.";
/// An entry of a list of unsigned numbers, such as a CPU index, that is no such number.
pub const ENTER_UNSIGNED: &str = "Enter a whole number of 0 or more.";

/// The heading of an item that is known by its place, before the number.
pub const PLACE: &str = "Place";

/// A list item whose required property `label` is empty.
#[must_use]
pub fn item_required(label: &str) -> String {
    format!("Enter a value for {label}.")
}

/// A list item whose text property `label` holds no text.
#[must_use]
pub fn item_text(label: &str) -> String {
    format!("Enter a text for {label}.")
}

/// A list item whose number `label` holds no whole number.
#[must_use]
pub fn item_number(label: &str) -> String {
    format!("Enter a whole number for {label}.")
}

/// A list item whose choice `label` holds none of its options.
#[must_use]
pub fn item_choice(label: &str) -> String {
    format!("Choose one of the listed values for {label}.")
}

/// A list item that sets none of the properties `labels`, of which it must set one, such as
/// `Enter Source IP or Source CIDR.`.
#[must_use]
pub fn one_of_missing(labels: &[&str]) -> String {
    format!("Enter {}.", listed(labels, "or"))
}

/// A list item that sets more than one of the properties `labels`, such as
/// `Enter only one of Source IP and Source CIDR.`.
#[must_use]
pub fn one_of_both(labels: &[&str]) -> String {
    format!("Enter only one of {}.", listed(labels, "and"))
}

/// `labels` as a phrase: `A`, `A or B`, `A, B or C`.
fn listed(labels: &[&str], conjunction: &str) -> String {
    match labels {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [rest @ .., last] => format!("{} {conjunction} {last}", rest.join(", ")),
    }
}

// ---- the form of a runtime (specification 25 §5.2) ----

/// What stands in the empty field of a password or token that is saved already.
pub const SECRET_IS_SAVED: &str = "Saved. Type a new one to replace it.";
/// The badge of the entry that adds a runtime.
pub const RUNTIME_BADGE: &str = "PLC";
/// What a runtime is for.
pub const RUNTIME_PURPOSE: &str = "It runs your program.";
/// What its form asks first.
pub const WHERE_IT_RUNS: &str = "Where does it run?";
/// The address of the other device.
pub const RUNTIME_ADDRESS: &str = "Address";
/// Its example.
pub const RUNTIME_ADDRESS_PLACEHOLDER: &str = "192.168.0.20";
/// Its help.
pub const RUNTIME_ADDRESS_HELP: &str =
    "The device's name or IP address. truST finds out what is there, and installs itself when it has \
     to. A chip on a USB cable needs no address: it shows up by itself.";
/// The refusal of an address that cannot be read.
pub const RUNTIME_ADDRESS_WRONG: &str =
    "Enter a name or an IP address, for example 192.168.0.20 or 192.168.0.20:9901.";
/// The runtime's token.
pub const RUNTIME_TOKEN: &str = "Access token";
/// Its help.
pub const RUNTIME_TOKEN_HELP: &str =
    "Only for a runtime that asks for one. On that device it stands in runtime.toml, as auth_token.";
/// Why an address with a runtime behind it is refused without a token.
pub const RUNTIME_WANTS_TOKEN: &str = "This runtime asks for its access token.";
/// Why the typed token is refused.
pub const RUNTIME_REFUSES_TOKEN: &str = "The runtime does not accept this access token.";
/// What a test proved that only reached the device's port.
pub const PORT_ANSWERS: &str =
    "The port answers. The running program shows whether its values arrive.";
/// Beside the buttons of a new PLC, which has no `Test`.
pub const CARD_TELLS: &str = "The card of the PLC then says whether it answers.";
/// What to check when nothing answers.
pub const NOTHING_ANSWERS_HELP: &str =
    "Is the device switched on, and in the same network as this computer? On a Windows computer or a \
     Mac, install truST there once and start your runtime. Connect a chip with a USB cable instead.";
/// What to check when a port was typed and nothing answers behind it.
pub const PORT_ANSWERS_NOT_HELP: &str =
    "Is the device switched on, is its runtime started, and is the port right?";
/// A computer without a runtime answers.
#[must_use]
pub fn no_runtime_yet(address: &str) -> String {
    format!("No truST runtime runs at {address} yet.")
}
/// What truST does about it.
pub const INSTALLS_ITSELF: &str = "truST can install itself there.";
/// Nothing on the serial port `port` is a runtime.
#[must_use]
pub fn no_runtime_on_port(port: &str) -> String {
    format!("No truST runtime answers on {port}.")
}
/// What the user does about it.
pub const NO_RUNTIME_ON_PORT_HELP: &str =
    "Press the RESET button of the chip, wait a few seconds and try again. If truST is not on it yet, \
     install it first.";
/// The address of the computer that the user sits at.
pub const ADDRESS_IS_THIS_COMPUTER: &str = "That is this computer. Choose This computer above.";
/// A runtime cannot be created without a project.
pub const RUNTIME_NEEDS_PROJECT: &str = "Open a project first. The runtime gets a folder in it.";
/// The extension did not find the tool that creates runtimes.
pub const NO_TOOLS: &str =
    "truST's own programs were not found. Install the truST extension again, \
     or check the setting trust.runtime.cli.path.";
/// The new runtime's name.
pub const RUNTIME_NAME: &str = "Name";
/// Its example.
pub const RUNTIME_NAME_PLACEHOLDER: &str = "Filling_line";
/// What the name may hold, and what it is used for.
pub const RUNTIME_NAME_HELP: &str =
    "Letters, digits, - and _. The runtime gets a folder with this name in your project.";
/// What the name of a runtime on another device is.
pub const RUNTIME_LABEL_HELP: &str =
    "What the canvas calls it. Leave it empty to use the runtime's own name.";
/// The refusal of the name `typed`, with one that would do.
#[must_use]
pub fn runtime_name_wrong(typed: &str) -> String {
    let words: Vec<String> = typed
        .split(|character: char| !(character.is_ascii_alphanumeric() || "-_".contains(character)))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let example = if words.is_empty() {
        RUNTIME_NAME_PLACEHOLDER.to_owned()
    } else {
        words.join("_")
    };
    format!("Enter a name with letters, digits, - and _, for example {example}.")
}

/// The mark that a required field carries after its label.
pub const REQUIRED_MARK: &str = " *";
