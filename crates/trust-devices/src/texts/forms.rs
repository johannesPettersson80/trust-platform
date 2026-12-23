//! The texts of the add dialog and the forms (specification 25 §5.2, §5.4, §5.9 and §5.14).
//! The picker's entries and groups, the fields' labels and help, the option labels and the list texts come from the communication
//! catalog, which the runtime serves (specification 11), not from here.

use super::graph::PANEL;

// ---- the add dialog ----

/// The group of the protocols that the catalog's groups do not hold (specification 25 §5.9).
pub const OTHER_CHOICES: &str = "Other choices";
/// The entry for a device that truST has no connection for.
pub const OWN_PROTOCOL: &str = "Your own protocol";
/// Its badge.
pub const OWN_PROTOCOL_BADGE: &str = "TCP";
/// What it is for, and what a click does.
pub const OWN_PROTOCOL_PURPOSE: &str =
    "Scales, scanners and all else that talks TCP or UDP. Opens the examples.";
/// The toggle that shows the advanced groups.
pub const SHOW_ADVANCED: &str = "Show advanced integrations";
/// The toggle that hides them.
pub const HIDE_ADVANCED: &str = "Hide advanced integrations";
/// The dialog without a catalog.
pub const CATALOG_UNAVAILABLE: &str =
    "Catalog unavailable (needs a runtime that serves the schema).";
/// The dialog with a catalog that offers nothing.
pub const NO_TYPES: &str = "No device or connection types are available.";

/// The badge of a protocol that the catalog gives no picker entry: its ID without underscores,
/// cut to three letters, in capitals.
#[must_use]
pub fn fallback_badge(protocol: &str) -> String {
    protocol
        .chars()
        .filter(|character| *character != '_')
        .take(3)
        .collect::<String>()
        .to_uppercase()
}

// ---- the Runtimes group (specification 25 §5.2 and §5.14) ----

/// The entry for a runtime that runs already.
pub const CONNECT_EXISTING_RUNTIME: &str = "Runtime you already have";
/// What it does.
pub const CONNECT_EXISTING_DETAIL: &str = "Shows it here by its address.";
/// The title of its form for a runtime that was found, whose address is filled in.
#[must_use]
pub fn add_named(runtime: &str) -> String {
    format!("Add {runtime}")
}
/// The entry for one more runtime on this computer.
pub const RUN_LOCAL_RUNTIME: &str = "Runtime on this computer";
/// What it does.
pub const RUN_LOCAL_DETAIL: &str = "Runs your program here, without extra hardware.";
/// The entry for another computer.
pub const ANOTHER_COMPUTER: &str = "Raspberry Pi or Linux computer";
/// What it does.
pub const ANOTHER_COMPUTER_DETAIL: &str = "truST is installed there from here, over SSH.";

/// A chip's link kinds as an entry of `Runtimes` names them.
pub const LINK_ETHERNET: &str = "Ethernet";
/// Wi-Fi.
pub const LINK_WIFI: &str = "Wi-Fi";
/// Bluetooth.
pub const LINK_BLUETOOTH: &str = "Bluetooth";
/// USB.
pub const LINK_USB: &str = "USB";

/// What a chip's entry of `Runtimes` offers: the truST firmware, reached over `links`, such as
/// `truST firmware · Ethernet, USB`.
#[must_use]
pub fn chip_purpose(links: &[&str]) -> String {
    if links.is_empty() {
        "truST firmware".to_owned()
    } else {
        format!("truST firmware · {}", links.join(", "))
    }
}

// ---- the quick starts (specification 25 §5.14) ----

/// The quick start of simulated I/O.
pub const QUICK_SIMULATED: &str = "Local simulated counter";
/// What it adds.
pub const QUICK_SIMULATED_DETAIL: &str =
    "No hardware. Adds simulated inputs/outputs with a counter pattern.";
/// The quick start of loopback I/O.
pub const QUICK_LOOPBACK: &str = "Loopback sanity check";
/// What it adds.
pub const QUICK_LOOPBACK_DETAIL: &str =
    "Echoes outputs back into inputs for a fast local wiring check.";
/// The quick start of a Modbus device.
pub const QUICK_MODBUS: &str = "Modbus drive or meter";
/// What it adds.
pub const QUICK_MODBUS_DETAIL: &str = "TCP device at 192.168.1.50:502 with Unit ID 1.";
/// The quick start of an MQTT broker.
pub const QUICK_MQTT: &str = "MQTT broker";
/// What it adds.
pub const QUICK_MQTT_DETAIL: &str = "Broker at 127.0.0.1:1883 with default process topics.";

// ---- the forms of a connection (specification 25 §5.2, §5.3, §5.4 and §5.13) ----

/// The breadcrumb of the form that adds a connection.
pub const ADD_FORM_BREADCRUMB: &str = "Devices & Connections / Add device or connection";

/// The title of the form that adds a connection of the protocol titled `title`.
#[must_use]
pub fn add_title(title: &str) -> String {
    format!("Add {title}")
}

/// The breadcrumb of the form that edits a connection of `protocol_name`.
#[must_use]
pub fn edit_breadcrumb(protocol_name: &str) -> String {
    format!("{PANEL} / Edit {protocol_name}")
}

/// The line that names the runtime a form writes to.
#[must_use]
pub fn owner_line(runtime: &str) -> String {
    format!("on {runtime}")
}

/// The heading of the fields that work for nearly everybody as they are, which stay closed until
/// the user opens them (specification 25 §5.13).
pub const ADVANCED: &str = "More settings";
/// The button that saves.
pub const SAVE: &str = "Save";
/// The button that saves a new connection.
#[must_use]
pub fn add_to(runtime: &str) -> String {
    format!("Add to {}", super::spoken(runtime))
}
/// What adding a connection does, before the user does it.
#[must_use]
pub fn add_note(runtime: &str) -> String {
    format!(
        "It is saved in your project and connects when {} starts.",
        super::spoken(runtime)
    )
}
/// What adding a service does in the simulator, which runs none.
pub const ADD_NOTE_SIMULATOR: &str = "It is saved in your project. The Simulator does not run it. \
A runtime does: on this computer, on another one or on a device.";
/// The save button of a connection that is turned off.
pub const ENABLE: &str = "Turn on";
/// The button that closes the form.
pub const CANCEL: &str = "Cancel";
/// The button that tests.
pub const TEST: &str = "Test";
/// The button that disables a connection.
pub const DISABLE: &str = "Turn off";
/// The button that removes a connection.
pub const REMOVE: &str = "Remove";
/// The button that confirms the removal.
pub const CONFIRM_REMOVE: &str = "Remove";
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
        |runtime| format!("{done} {word} {runtime}."),
    )
}
/// The run target that kept its own settings of a connection that was saved in the project.
#[must_use]
pub fn copy_refused(runtime: &str, reason: &str) -> String {
    let reason = reason.trim();
    let end = if reason.is_empty() || reason.ends_with('.') {
        ""
    } else {
        "."
    };
    format!("{runtime} kept its own settings: {reason}{end} The next Download replaces them.")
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
pub const OPCUA_UNSUPPORTED_SECURITY: &str =
    "The server does not offer this kind of security. Choose another one in the settings, then test \
     again.";
/// Why it failed: the server denied access.
pub const OPCUA_BROWSE_DENIED: &str =
    "The server does not let this user in. Check the user's rights on the server.";
/// Why a form's values were not sent: one of them is a secret, and the runtime is reached over
/// plain TCP from another computer (specification 25 §5.9).
pub const SECRET_NOT_SENT: &str =
    "Secret fields cannot be sent over this runtime control channel. Use a same-host runtime \
     endpoint or apply a generated snippet on the runtime host.";
/// The field error of that secret.
pub const SECRET_FIELD_NOT_SENT: &str =
    "Secret fields cannot be sent over an untrusted remote plain-TCP channel.";
/// A form of a protocol that the catalog does not hold.
pub const NO_NATIVE_SCHEMA: &str =
    "This runtime did not return a native setup schema for this protocol.";
/// A form without a catalog.
pub const DEVICE_CATALOG_UNAVAILABLE: &str =
    "Device catalog unavailable (needs a newer trust-runtime).";
/// A connection action that named no runtime.
pub const NO_RUNTIME: &str = "The action did not name the runtime.";
/// A runtime that the panel's session has not shown.
#[must_use]
pub fn runtime_not_shown(runtime: &str) -> String {
    format!("Devices & Connections has not shown the runtime {runtime}. Open the panel again and retry.")
}
/// A runtime that did not answer while it is not the open project's own runtime.
#[must_use]
pub fn runtime_did_not_answer(runtime: &str) -> String {
    format!(
        "{runtime} does not answer, and its project is not on this computer, so nothing was saved."
    )
}

// ---- the browse pane's `Create route` login form (specification 25 §5.4, its lines 387-394) ----

// ---- list editors ----

/// A list whose value is not a list.
pub const INVALID_LIST: &str =
    "Existing value is not a valid list yet. Fix it here or reset the field.";

/// The button that adds an item called `noun`.
#[must_use]
pub fn add_item(noun: &str) -> String {
    format!("Add {noun}")
}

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
pub const CHOOSE_LISTED_VALUE: &str = "Choose a listed value.";
/// A list field that holds no list.
pub const ENTER_JSON_ARRAY: &str = "Enter a JSON array.";
/// An object field, or a list item, that holds no object.
pub const ENTER_JSON_OBJECT: &str = "Enter a JSON object.";
/// A field that must not stay empty, with an example of what it takes when there is one.
#[must_use]
pub fn enter(example: Option<&str>) -> String {
    match example {
        Some(example) => format!("Type it here, for example {example}."),
        None => "This cannot stay empty.".to_owned(),
    }
}
/// A text field that holds no text.
pub const ENTER_TEXT: &str = "Enter text.";
/// An entry of a list of unsigned numbers, such as a CPU index, that is no such number.
pub const ENTER_UNSIGNED: &str = "Enter a whole number of 0 or more.";

/// A list item whose required property `label` is empty.
#[must_use]
pub fn item_required(label: &str) -> String {
    format!("{label} is required.")
}

/// A list item whose text property `label` holds no text.
#[must_use]
pub fn item_text(label: &str) -> String {
    format!("Enter text for {label}.")
}

/// A list item whose number `label` holds no whole number.
#[must_use]
pub fn item_number(label: &str) -> String {
    format!("Enter a whole number for {label}.")
}

/// A list item whose choice `label` holds none of its options.
#[must_use]
pub fn item_choice(label: &str) -> String {
    format!("Choose a listed value for {label}.")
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

// ---- the forms of `Runtimes` (specification 25 §5.2) ----

/// What stands in the empty field of a password or token that is saved already.
pub const SECRET_IS_SAVED: &str = "Saved. Type a new one to replace it.";
/// The breadcrumb of the runtime setup forms.
pub const RUNTIME_SETUP_BREADCRUMB: &str = "Devices & Connections / Runtime setup";
/// What connecting an existing runtime does.
pub const CONNECT_RUNTIME_PURPOSE: &str =
    "Shows a runtime that already runs, on another computer or a controller, on this canvas.";
/// The runtime's address.
pub const RUNTIME_ADDRESS: &str = "Address";
/// Its example.
pub const RUNTIME_ADDRESS_PLACEHOLDER: &str = "192.168.0.20";
/// Its help.
pub const RUNTIME_ADDRESS_HELP: &str =
    "Its name or IP address. The port is 9901 unless you add another one, such as 192.168.0.20:5000.";
/// The refusal of an address that cannot be read.
pub const RUNTIME_ADDRESS_WRONG: &str =
    "Type a name or an IP address, for example 192.168.0.20 or 192.168.0.20:9901.";
/// The runtime's token.
pub const RUNTIME_TOKEN: &str = "Token";
/// Its placeholder.
pub const RUNTIME_TOKEN_PLACEHOLDER: &str = "Only when the runtime asks for one";
/// Its help.
pub const RUNTIME_TOKEN_HELP: &str = "It is auth_token under [runtime.control] in the runtime's runtime.toml. VS Code keeps it in the secret store of this computer.";
/// Why an address with a runtime behind it is refused without a token.
pub const RUNTIME_WANTS_TOKEN: &str = "This runtime answers, and asks for its token.";
/// Why the typed token is refused.
pub const RUNTIME_REFUSES_TOKEN: &str = "The runtime does not accept this token.";
/// What to check when nothing answers.
pub const NOTHING_ANSWERS_HELP: &str =
    "Is the machine on and in the same network? Is the port right?";
/// The way on when the machine is off now.
pub const ADD_ANYWAY: &str = "Add it anyway";
/// The hint to search instead.
pub const USE_SEARCH_HINT: &str =
    "You do not know the address? Search for devices finds the runtimes in your network.";
/// The button that shows a runtime that runs already. It opens no session, which `Connect` does.
pub const ADD_RUNTIME: &str = "Add";
/// The button that creates a runtime on this computer.
pub const CREATE_RUNTIME: &str = "Create";
/// The title of the form that runs another runtime on this computer.
pub const ADD_A_RUNTIME: &str = "Runtime on this computer";
/// What it does.
pub const LOCAL_RUNTIME_PURPOSE: &str =
    "A controller of its own on this computer. It gets its own folder in your project.";
/// The new runtime's name.
pub const RUNTIME_NAME: &str = "Name";
/// Its example.
pub const RUNTIME_NAME_PLACEHOLDER: &str = "cell1";
/// What the name may hold.
pub const RUNTIME_NAME_HELP: &str = "Letters, digits, - and _.";
/// The new runtime's template.
pub const RUNTIME_TEMPLATE: &str = "Inputs and outputs";
/// The template with the simulated plant.
pub const TEMPLATE_SIMULATOR: &str = "Simulated";
/// The template with loopback I/O.
pub const TEMPLATE_EMPTY: &str = "None yet";

/// The mark that a required field carries after its label.
pub const REQUIRED_MARK: &str = " *";
