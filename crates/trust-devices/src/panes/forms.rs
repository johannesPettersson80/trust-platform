//! The forms of the panel (specification 25 §5.2 to §5.4, §5.9 and §5.13): the form of a
//! connection, to add one or to edit one, and the forms that add a runtime (`setup`).
//! Rust chooses every field's value, its options and their labels, the list editors, the buttons
//! and the reasons of the disabled ones; the panel draws the form and sends back what the user
//! typed.
//!
//! - `catalog`: the protocols of a `comm.schema` answer, with the words of the add picker and of
//!   the forms that the answer carries (specification 11).
//! - `connection_form` and `setup_form`: the forms that `form.open` answers. `FormRequest` is the
//!   payload of every action that opens a form; `form_id` derives a form's identity from it, so
//!   that the panel keeps an edit in progress until the protocol, the runtime or the prefill
//!   changes.
//! - A server or a controller is added by its address: `browse.server` asks it, and its variables
//!   are chosen next.
//! - `submit`: what a submitted form saves, `visible`, `coerce_submission` and `coerce_change`.
//! - `table`: a table of names and texts as the list of its entries.
//! - `unusable`: what does not work at a runtime, and what the user does instead.

mod catalog;
mod setup;
mod submit;
mod table;
mod unusable;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use trust_runtime::security::SECRET_MARKER;

pub use catalog::{
    Catalog, CatalogField, CatalogProtocol, ItemField, ListTexts, OneOf, PickerGroup, PickerText,
};
pub use setup::{setup_form, Site};
pub(crate) use setup::{ADDRESS, ELSEWHERE, HERE, LABEL, NAME, TOKEN, WHERE};
pub use submit::{coerce_change, coerce_submission, visible};
pub use unusable::At;
pub(crate) use unusable::{limit, Limit, ETHERCAT};

use crate::exchange::{MODBUS, VALUES};
use crate::plants;
use crate::request::ChipInstall;
use crate::texts::browse as browse_texts;
use crate::texts::connections::{self as connection_texts, EVERYTHING};
use crate::texts::forms as texts;
use crate::texts::plants as plant_texts;
use crate::topology;
use crate::view::states;
use crate::view::types::{
    Action, Confirm, Emphasis, FieldKind, FieldOption, Form, FormField, FormSection, ItemId,
    ListEditor, ListProperty, Op, RuntimeChoice, RuntimeRef, UiOp,
};
use crate::words;

// ---- opening a form ----

/// What an action that opens a form sends to `form.open`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormRequest {
    /// The protocol of a connection's form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    /// The form that adds a runtime or changes a computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<RuntimeSetup>,
    /// The address of the computer on the canvas that such a form is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// The runtime that the connection belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// Whether no other runtime can have it, because this one found it in its own network.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_there: bool,
    /// The connection that the form edits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    /// The values that a find fills in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefill: Option<Map<String, Value>>,
}

/// The action that opens the form of `setup`, empty.
pub(crate) fn setup(setup: RuntimeSetup) -> Op {
    opened(&FormRequest {
        setup: Some(setup),
        ..FormRequest::default()
    })
}

/// The action that opens the form of a runtime on this computer, which asks for its name alone.
pub(crate) fn runtime_here() -> Op {
    opened(&FormRequest {
        setup: Some(RuntimeSetup::Runtime),
        prefill: Some(Map::from_iter([(WHERE.to_owned(), json!(HERE))])),
        ..FormRequest::default()
    })
}

/// The device whose runtime a card adds without a form: its address, what the canvas calls the
/// runtime, and the computer of the canvas that it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DeviceAt {
    /// Its address, as the user would type it.
    pub(crate) endpoint: String,
    /// The runtime's name, once it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) label: Option<String>,
    /// The address of the computer on the canvas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) computer: Option<String>,
    /// The operating system of that computer, as a runtime on it reports it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) system: Option<String>,
}

impl DeviceAt {
    /// The request of its form, which opens when the user has to say more.
    pub(crate) fn form(&self) -> FormRequest {
        let known = [
            (WHERE, Some(ELSEWHERE)),
            (
                ADDRESS,
                Some(self.endpoint.as_str()).filter(|at| !at.is_empty()),
            ),
            (LABEL, self.label.as_deref()),
        ];
        FormRequest {
            setup: Some(RuntimeSetup::Runtime),
            computer: self.computer.clone(),
            prefill: Some(
                known
                    .into_iter()
                    .filter_map(|(key, value)| Some((key.to_owned(), json!(value?))))
                    .collect(),
            ),
            ..FormRequest::default()
        }
    }

    /// The action that adds the runtime there.
    pub(crate) fn add(&self) -> Op {
        let mut payload = serde_json::to_value(self).unwrap_or_default();
        payload["form"] = json!(form_id(&self.form()));
        Op::Rust {
            action: "runtime.add".to_owned(),
            payload,
        }
    }
}

/// The action that opens the form that installs truST on the computer at `address`, which was found
/// under `name`.
pub(crate) fn install_there(address: &str, name: Option<&str>) -> Op {
    opened(&FormRequest {
        setup: Some(RuntimeSetup::Install),
        computer: Some(address.to_owned()),
        prefill: name.map(|name| Map::from_iter([("label".to_owned(), json!(name))])),
        ..FormRequest::default()
    })
}

/// The action that opens the form that installs truST on the chip `chip` of the chip files, at
/// `port` when the user chose one.
pub(crate) fn install_on(chip: &str, port: Option<&str>) -> Op {
    install_again(&ChipInstall {
        chip: chip.to_owned(),
        port: port.map(str::to_owned),
        ..ChipInstall::default()
    })
}

/// The action that opens the form that updates the truST of the chip that the canvas calls `name`, whose
/// runtime `runtime_id` answers at `endpoint`. One that the canvas reaches over its network has to be on
/// a cable for it, and is known there by its identity.
pub(crate) fn update_chip(chip: &str, name: &str, endpoint: &str, runtime_id: &str) -> Op {
    let mut prefill = Map::from_iter([
        ("chip".to_owned(), json!(chip)),
        ("label".to_owned(), json!(name)),
    ]);
    if let Some(port) = endpoint.trim().strip_prefix("serial://") {
        prefill.insert("port".to_owned(), json!(port));
    } else {
        prefill.insert(
            "updates".to_owned(),
            json!({ "endpoint": endpoint, "id": runtime_id, "name": name }),
        );
    }
    opened(&FormRequest {
        setup: Some(RuntimeSetup::Chip),
        prefill: Some(prefill),
        ..FormRequest::default()
    })
}

/// The action that opens the form of an installation with what was typed for `chip`.
pub(crate) fn install_again(chip: &ChipInstall) -> Op {
    let mut typed = serde_json::to_value(chip).unwrap_or_default();
    let prefill = typed.as_object_mut().map(std::mem::take);
    let changed = |(key, value): &(String, Value)| key != "reset" || *value == Value::Bool(true);
    opened(&FormRequest {
        setup: Some(RuntimeSetup::Chip),
        prefill: prefill.map(|prefill| prefill.into_iter().filter(changed).collect()),
        ..FormRequest::default()
    })
}

/// The action that opens the form of `request`.
pub(crate) fn opened(request: &FormRequest) -> Op {
    Op::Rust {
        action: "form.open".to_owned(),
        payload: request.payload(),
    }
}

impl FormRequest {
    /// The request as the payload of a `form.open` action.
    #[must_use]
    pub fn payload(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// The forms that add a runtime, install truST for one, or change a computer of the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSetup {
    /// One more runtime, on this computer or on another device.
    Runtime,
    /// A computer of the canvas gets another address or name.
    Computer,
    /// `Install truST` on another computer.
    Install,
    /// `Install truST` on a chip on this computer's USB.
    Chip,
}

/// The identity of the form that `request` opens: what it adds and where, the connection it edits, and a
/// digest of its prefill, so that two finds never share a draft.
#[must_use]
pub fn form_id(request: &FormRequest) -> String {
    let mut id = match (request.setup, &request.computer) {
        (Some(setup), Some(computer)) => format!("{}@{computer}", setup.form_id()),
        (Some(setup), None) => setup.form_id().to_owned(),
        (None, _) => format!(
            "{}@{}",
            request.protocol.as_deref().unwrap_or_default(),
            request.runtime.as_deref().unwrap_or_default()
        ),
    };
    if let Some(connection) = &request.connection {
        id = format!("{id}#{connection}");
    }
    if let Some(prefill) = request
        .prefill
        .as_ref()
        .filter(|prefill| !prefill.is_empty())
    {
        let sorted: BTreeMap<&String, &Value> = prefill.iter().collect();
        let canonical = serde_json::to_string(&sorted).unwrap_or_default();
        id = format!("{id}~{:016x}", digest(&canonical));
    }
    id
}

/// The FNV-1a digest of `text`, which stays the same across builds.
fn digest(text: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    text.bytes().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    })
}

// ---- the form of a connection ----

/// A configured connection that a form edits.
#[derive(Debug, Clone, PartialEq)]
pub struct EditedConnection {
    /// The connection's identity.
    pub id: ItemId,
    /// Its protocol's name as its pill shows it, such as `Modbus TCP`.
    pub protocol_name: String,
    /// Its configuration, without secrets.
    pub params: Map<String, Value>,
    /// Whether the view gave its configuration, which its form's actions then name
    /// (`form_buttons`).
    pub params_known: bool,
    /// Whether it is disabled.
    pub disabled: bool,
}

/// What the form of a connection is built from.
#[derive(Debug, Clone, Copy)]
pub struct FormInputs<'a> {
    /// The catalog of the runtime that the form writes to.
    pub catalog: &'a Catalog,
    /// That runtime.
    pub runtime: &'a RuntimeRef,
    /// The runtimes that a new connection can be saved to instead.
    pub runtime_choices: &'a [RuntimeRef],
    /// Whether it can go to that runtime only, which found the device in its own network.
    pub only_there: bool,
    /// What decides which things it can use.
    pub at: At<'a>,
    /// Its `Update truST`, where that can be done from here.
    pub update: Option<&'a Action>,
    /// Whether a device can be asked from where that runtime reaches it (`write::asker`).
    pub asks: bool,
    /// When that runtime uses what the form adds.
    pub used: &'a str,
    /// The values that a find fills in, or that the user typed for another runtime.
    pub prefill: Option<&'a Map<String, Value>>,
    /// The connection that the form edits; `None` for a new one.
    pub connection: Option<&'a EditedConnection>,
}

/// The form of a connection of `protocol`: a new one on `inputs.runtime`, with the values of
/// `inputs.prefill`, or `inputs.connection` to edit. Every field shows its current value, the
/// prefill or its default, and never a secret; what hardly anybody changes follows under
/// `More settings` (specification 25 §5.13).
///
/// # Errors
///
/// The catalog does not hold `protocol`; the text says so for the pane's notice.
pub fn connection_form(protocol: &str, inputs: &FormInputs<'_>) -> Result<Form, String> {
    let Some(schema) = inputs.catalog.offered(protocol) else {
        return Err(texts::NO_NATIVE_SCHEMA.to_owned());
    };
    let edited = inputs.connection;
    let limit = limit(inputs.catalog, protocol, inputs.at).filter(|_| edited.is_none());
    let request = FormRequest {
        protocol: Some(schema.id.clone()),
        runtime: Some(inputs.runtime.id.0.clone()),
        only_there: inputs.only_there,
        connection: edited.map(|connection| connection.id.0.clone()),
        prefill: inputs.prefill.filter(|_| edited.is_none()).cloned(),
        ..FormRequest::default()
    };
    let id = form_id(&request);
    // A client's server is asked for its variables before anything is written.
    let by_address = edited.is_none() && topology::lists_variables(&schema.id);
    let (title, runtime_choices) = match edited {
        // An edit writes to the runtime the connection belongs to, so it offers no other one.
        Some(connection) => (connection.protocol_name.clone(), Vec::new()),
        None => (
            // The word that was just chosen in the window.
            schema
                .picker
                .as_ref()
                .map_or(&schema.title, |picker| &picker.title)
                .clone(),
            inputs
                .runtime_choices
                .iter()
                .map(|runtime| RuntimeChoice {
                    id: runtime.id.clone(),
                    name: runtime.name.clone(),
                    action: choice_action(runtime, schema, &id),
                })
                .collect(),
        ),
    };
    let unusable = matches!(limit, Some(Limit::Unusable(_)));
    Ok(Form {
        buttons: if unusable {
            let known = inputs.catalog.protocol(protocol).is_some();
            let update = inputs.update.filter(|_| !known && !inputs.at.chip);
            update.cloned().into_iter().chain([cancel()]).collect()
        } else if by_address {
            address_buttons(schema, &id, inputs)
        } else {
            let mut buttons = form_buttons(schema, &id, inputs);
            if serves_nobody(protocol, inputs) {
                buttons.push(button(
                    "add_runtime",
                    texts::ADD_RUNTIME,
                    Emphasis::Secondary,
                    setup(RuntimeSetup::Runtime),
                ));
            }
            buttons
        },
        id,
        protocol: schema.id.clone(),
        title,
        purpose: (!schema.purpose.is_empty()).then(|| schema.purpose.clone()),
        runtime: Some(inputs.runtime.clone()),
        runtime_fixed: inputs.only_there,
        runtime_choices,
        warning: limit.as_ref().map(|limit| limit.text().to_owned()),
        sections: if unusable {
            Vec::new()
        } else {
            sections(schema, inputs, by_address)
        },
        note: match edited {
            Some(connection) if connection.disabled => Some(texts::DISABLED_NOTE.to_owned()),
            Some(_) => None,
            None if by_address || limit.is_some() => None,
            None if matches!(protocol, "s7" | "enip") => {
                Some(format!("{} {}", inputs.used, texts::CARD_TELLS))
            }
            None => Some(inputs.used.to_owned()),
        },
    })
}

/// What the user fills in: the address alone where the other side is asked for its variables, else every
/// field. What hardly anybody changes follows under `More settings`.
fn sections(
    schema: &CatalogProtocol,
    inputs: &FormInputs<'_>,
    by_address: bool,
) -> Vec<FormSection> {
    let headed = |heading: Option<&str>, fields: Vec<FormField>| FormSection {
        heading: heading.map(str::to_owned),
        collapsed: heading.is_some(),
        fields,
    };
    if by_address {
        let address = vec![address_field(&schema.id, inputs.prefill)];
        let mut sections = vec![headed(None, address)];
        if schema.id == "ads" {
            let net_id = vec![net_id_field(inputs.prefill)];
            sections.push(headed(Some(texts::ADVANCED), net_id));
        }
        return sections;
    }
    let shown = |field: &&CatalogField| {
        let everything = exchanges_everything(&schema.id, field, inputs);
        let value = match everything {
            Some(_) => Value::Null,
            None => current_value(field, inputs),
        };
        let mut shown = form_field(field, value);
        shown.placeholder = kept_secret(field, inputs).or(shown.placeholder);
        if let Some(list) = &mut shown.list {
            list.absent_text = everything.map(str::to_owned);
        }
        shown
    };
    let (basic, advanced): (Vec<&CatalogField>, Vec<&CatalogField>) = schema
        .fields
        .iter()
        .filter(|field| inputs.connection.is_some() || !field.kept)
        .partition(|field| !field.advanced);
    let mut sections = vec![headed(None, basic.iter().map(shown).collect())];
    if !advanced.is_empty() {
        let fields = advanced.iter().map(shown).collect();
        sections.push(headed(Some(texts::ADVANCED), fields));
    }
    sections
}

/// Whether the form adds what others read to the simulator, which runs none, and the canvas has no other
/// runtime to choose.
fn serves_nobody(protocol: &str, inputs: &FormInputs<'_>) -> bool {
    inputs.at.simulator
        && states::is_service(protocol)
        && inputs.connection.is_none()
        && inputs
            .runtime_choices
            .iter()
            .all(|other| other.id == inputs.runtime.id)
}

/// The form of a simulated plant at a `runtime` that cannot have one, with the runtimes that can: choosing
/// one opens the plant's own window there (specification 25 §5.2 and specification 47).
pub(crate) fn plant_elsewhere(runtime: &RuntimeRef, others: &[RuntimeRef]) -> Form {
    let request = FormRequest {
        protocol: Some(plants::PROTOCOL.to_owned()),
        runtime: Some(runtime.id.0.clone()),
        ..FormRequest::default()
    };
    let choices = others.iter().map(|other| RuntimeChoice {
        id: other.id.clone(),
        name: other.name.clone(),
        action: button(
            other.id.as_str(),
            &other.name,
            Emphasis::Secondary,
            plants::new_plant(&other.id),
        ),
    });
    Form {
        id: form_id(&request),
        protocol: plants::PROTOCOL.to_owned(),
        title: plant_texts::PLANT.to_owned(),
        purpose: Some(plant_texts::PURPOSE.to_owned()),
        runtime: Some(runtime.clone()),
        runtime_fixed: false,
        runtime_choices: choices.collect(),
        warning: Some(plant_texts::NOT_BY_DOWNLOAD.to_owned()),
        sections: Vec::new(),
        buttons: vec![cancel()],
        note: None,
    }
}

/// Where the server or the controller is; everything else it says itself.
fn address_field(protocol: &str, typed: Option<&Map<String, Value>>) -> FormField {
    let (example, help) = browse_texts::by_address(protocol);
    let mut field = setup::field(
        "address",
        browse_texts::ADDRESS,
        FieldKind::Text,
        example,
        help,
    );
    if let Some(address) = typed.and_then(|typed| typed.get("address")) {
        field.value = address.clone();
    }
    field
}

/// Who a `TwinCAT` controller is, for one that does not tell it.
fn net_id_field(typed: Option<&Map<String, Value>>) -> FormField {
    let mut field = setup::field(
        "ams_net_id",
        browse_texts::NET_ID,
        FieldKind::Text,
        browse_texts::NET_ID_EXAMPLE,
        browse_texts::NET_ID_HELP,
    );
    (field.required, field.required_mark) = (false, None);
    if let Some(id) = typed.and_then(|typed| typed.get("ams_net_id")) {
        field.value = id.clone();
    }
    field
}

fn address_buttons(schema: &CatalogProtocol, form: &str, inputs: &FormInputs<'_>) -> Vec<Action> {
    let mut choose = button(
        "choose_variables",
        browse_texts::CHOOSE_VARIABLES,
        Emphasis::Primary,
        Op::Rust {
            action: "browse.server".to_owned(),
            payload: json!({
                "form": form,
                "protocol": schema.id,
                "runtime": inputs.runtime.id.as_str(),
            }),
        },
    );
    if !inputs.asks {
        choose.enabled = false;
        choose.reason = Some(browse_texts::NOT_BROWSED.to_owned());
    }
    vec![choose, cancel()]
}

fn cancel() -> Action {
    button(
        "cancel",
        texts::CANCEL,
        Emphasis::Secondary,
        Op::Ui {
            ui: UiOp::CloseInspector,
        },
    )
}

/// What choosing a runtime in a form does (specification 25 §5.14): `form.open` of the same form
/// on that runtime. The panel sends the values typed so far with the action, which become the
/// reopened form's prefill, so a chooser that changes the runtime keeps what the user typed.
fn choice_action(runtime: &RuntimeRef, schema: &CatalogProtocol, form: &str) -> Action {
    button(
        runtime.id.as_str(),
        &runtime.name,
        Emphasis::Secondary,
        Op::Rust {
            action: "form.open".to_owned(),
            payload: json!({
                "form": form,
                "protocol": schema.id.as_str(),
                "runtime": runtime.id.as_str(),
            }),
        },
    )
}

/// What the form of a connection with the settings `stored` sends when the user leaves it as it is.
pub(crate) fn untouched(
    schema: &CatalogProtocol,
    stored: &Map<String, Value>,
) -> Map<String, Value> {
    let whole = |field: &CatalogField| {
        schema.id == MODBUS
            && VALUES.contains(&field.id.as_str())
            && !stored.contains_key(&field.id)
    };
    let shown = |field: &CatalogField| match stored.get(&field.id) {
        _ if field.secret || whole(field) => Value::Null,
        Some(kept) => form_field(field, kept.clone()).value,
        None => form_field(field, field.default.clone()).value,
    };
    let fields = schema.fields.iter();
    fields
        .map(|field| (field.id.clone(), shown(field)))
        .collect()
}

/// A field's value in the form: never a secret; else the edited connection's value, or the
/// prefill of a new one, or the field's default.
fn current_value(field: &CatalogField, inputs: &FormInputs<'_>) -> Value {
    if field.secret {
        return Value::Null;
    }
    let (given, new) = match inputs.connection {
        Some(connection) => (connection.params.get(&field.id), false),
        None => (
            inputs.prefill.and_then(|prefill| prefill.get(&field.id)),
            true,
        ),
    };
    given.cloned().unwrap_or_else(|| {
        if new && field.example.is_some() {
            // Only the user knows it, so a new connection starts without one.
            if field.field_type == "json_array" {
                Value::Array(Vec::new())
            } else {
                Value::String(String::new())
            }
        } else {
            field.default.clone()
        }
    })
}

/// What stands in place of the list `field` of the edited Modbus device when its file has none: it then
/// exchanges every input or every output, which an empty list would end (specification 25 §5.14).
fn exchanges_everything(
    protocol: &str,
    field: &CatalogField,
    inputs: &FormInputs<'_>,
) -> Option<&'static str> {
    let params = &inputs.connection.filter(|_| protocol == MODBUS)?.params;
    let way = VALUES.iter().position(|list| *list == field.id)?;
    (!params.contains_key(&field.id)).then_some(EVERYTHING[way])
}

/// What stands in the empty field of a secret that the edited connection has.
fn kept_secret(field: &CatalogField, inputs: &FormInputs<'_>) -> Option<String> {
    let stored = inputs.connection?.params.get(&field.id)?;
    (field.secret && stored == SECRET_MARKER).then(|| texts::SECRET_IS_SAVED.to_owned())
}

fn field_kind(field: &CatalogField) -> FieldKind {
    if field.secret {
        return FieldKind::Secret;
    }
    match field.field_type.as_str() {
        "number" if field.options.is_empty() => FieldKind::Number,
        "boolean" => FieldKind::Boolean,
        "number" | "enum" => FieldKind::Choice,
        "json_array" | table::TABLE => FieldKind::List,
        _ => FieldKind::Text,
    }
}

/// The options of `field`, of which `value` is the chosen one. Two options with one name are the same
/// to the user, who gets the first of them, or the one that is chosen.
fn options(field: &CatalogField, value: &Value) -> Vec<FieldOption> {
    let name = |option: &String| {
        field
            .option_labels
            .get(option)
            .cloned()
            .unwrap_or_else(|| option.clone())
    };
    let chosen = catalog::value_text(value);
    let mut offered: Vec<FieldOption> = Vec::new();
    for option in &field.options {
        let own = FieldOption {
            value: option.clone(),
            label: name(option),
        };
        match offered.iter_mut().find(|other| other.label == own.label) {
            Some(same) if own.value == chosen => *same = own,
            Some(_) => {}
            None => offered.push(own),
        }
    }
    offered
}

/// Whether the user has to fill `field` in: it is needed, and a new connection starts without a value.
fn has_to_be_filled(field: &CatalogField) -> bool {
    field.required && (field.example.is_some() || catalog::value_text(&field.default).is_empty())
}

fn form_field(field: &CatalogField, value: Value) -> FormField {
    let kind = field_kind(field);
    let value = if field.field_type == table::TABLE {
        table::entries(field, value)
    } else {
        value
    };
    let (list, error) = if kind == FieldKind::List {
        let editor = list_editor(field, &value);
        let valid = value.is_array() || value.is_null();
        (
            Some(editor),
            (!valid).then(|| texts::INVALID_LIST.to_owned()),
        )
    } else {
        (None, None)
    };
    FormField {
        id: field.id.clone(),
        label: field.label.clone(),
        required: field.required,
        required_mark: has_to_be_filled(field).then(|| texts::REQUIRED_MARK.to_owned()),
        kind,
        options: if kind == FieldKind::Text {
            field.suggestions.clone()
        } else {
            options(field, &value)
        },
        value,
        help: field.help.clone(),
        error,
        visible_when: field.visible_when.clone(),
        list,
        placeholder: field.example.clone(),
        forget_after_post: false,
    }
}

/// The editor of the list `field` holding `value`. A list whose items the catalog describes
/// starts a new item from that description; any other list copies its first item, else the
/// catalog's template, and without either no item can be added.
fn list_editor(field: &CatalogField, value: &Value) -> ListEditor {
    let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
    let words = if field.field_type == table::TABLE {
        table::words(field).into_owned()
    } else {
        field.list.clone().unwrap_or_else(|| ListTexts {
            item_noun: "item".to_owned(),
            places: false,
            empty_text: String::new(),
            item_template: Value::String(String::new()),
            item_type: None,
            item_fields: Vec::new(),
            item_one_of: Vec::new(),
        })
    };
    let template = if words.describes_items() {
        words.item_template.clone()
    } else {
        items
            .iter()
            .find(|item| !item.is_null())
            .cloned()
            .unwrap_or_else(|| words.item_template.clone())
    };
    let item_kind = if words.item_type.is_some() {
        FieldKind::Number
    } else if words.item_fields.is_empty() {
        value_kind(&template)
    } else {
        FieldKind::Object
    };
    ListEditor {
        item_title: if words.places {
            texts::PLACE.to_owned()
        } else {
            texts::item_title(&words.item_noun)
        },
        first_number: u32::from(!words.places),
        add_label: texts::ADD.to_owned(),
        properties: properties(&words, &template, items),
        empty_text: words.empty_text,
        absent_text: None,
        can_add: !template.is_null(),
        item_kind,
        item_template: template,
    }
}

/// The properties of the object items of a list: the described ones in their order, each with
/// the properties it can be exchanged for, then any other key of the template or the items. What holds
/// more than one value cannot be typed in one line: it keeps what it has.
fn properties(words: &ListTexts, template: &Value, items: &[Value]) -> Vec<ListProperty> {
    let described = words.item_fields.iter().map(|field| ListProperty {
        key: field.id.clone(),
        label: field.label.clone(),
        help: field.help.clone(),
        visible_when: field.visible_when.clone(),
        kind: match field.field_type.as_str() {
            "enum" => FieldKind::Choice,
            "number" => FieldKind::Number,
            "boolean" => FieldKind::Boolean,
            _ => FieldKind::Text,
        },
        // What a new item holds already need not be filled in.
        required: field.required
            && template
                .get(&field.id)
                .map(catalog::value_text)
                .is_none_or(|text| text.is_empty()),
        options: field
            .options
            .iter()
            .map(|option| FieldOption {
                value: option.clone(),
                label: field
                    .option_labels
                    .get(option)
                    .cloned()
                    .unwrap_or_else(|| words::choice(option)),
            })
            .collect(),
        placeholder: field.example.clone(),
        alternatives: words
            .item_one_of
            .iter()
            .filter(|group| group.fields.contains(&field.id))
            .flat_map(|group| group.fields.iter().filter(|other| **other != field.id))
            .cloned()
            .collect(),
    });
    let known: BTreeSet<&String> = words.item_fields.iter().map(|field| &field.id).collect();
    let mut others: BTreeMap<&String, &Value> = BTreeMap::new();
    for object in std::iter::once(template)
        .chain(items)
        .filter_map(Value::as_object)
    {
        for (key, value) in object {
            if !known.contains(key) && !value.is_object() && !value.is_array() {
                others.entry(key).or_insert(value);
            }
        }
    }
    described
        .chain(others.into_iter().map(|(key, value)| ListProperty {
            key: key.clone(),
            label: texts::property_label(key),
            help: String::new(),
            visible_when: None,
            kind: value_kind(value),
            required: false,
            options: Vec::new(),
            placeholder: None,
            alternatives: Vec::new(),
        }))
        .collect()
}

/// What a list item holds, by the item that a new one copies.
fn value_kind(value: &Value) -> FieldKind {
    match value {
        Value::Object(_) => FieldKind::Object,
        Value::Number(_) => FieldKind::Number,
        Value::Bool(_) => FieldKind::Boolean,
        _ => FieldKind::Text,
    }
}

/// The buttons of a connection's form (specification 25 §5.3 and §5.4): `Save`, or `Enable` for
/// a disabled connection; `Cancel`; `Test` when the protocol has one, which says why while the
/// runtime does not answer; and for a connection being edited, `Disable` and the two-step
/// `Remove` when the catalog allows them. The actions of a connection being edited name it and, when
/// the view gave them, the parameters that the form shows of it, so that its runtime refuses them
/// once that connection has changed (specification 25 §5.9).
fn form_buttons(schema: &CatalogProtocol, form: &str, inputs: &FormInputs<'_>) -> Vec<Action> {
    let mut payload = json!({
        "form": form,
        "protocol": schema.id,
        "runtime": inputs.runtime.id.as_str(),
    });
    if let Some(connection) = inputs.connection {
        payload["connection"] = Value::String(connection.id.0.clone());
        if connection.params_known {
            payload["expected_params"] = Value::Object(connection.params.clone());
        }
    }
    let rust = |action: &str| Op::Rust {
        action: action.to_owned(),
        payload: payload.clone(),
    };
    let edited = inputs.connection.is_some();
    let disabled = inputs
        .connection
        .is_some_and(|connection| connection.disabled);
    let mut buttons = vec![
        if disabled {
            button(
                "enable",
                texts::ENABLE,
                Emphasis::Primary,
                rust("connection.enable"),
            )
        } else {
            button(
                "save",
                if edited { texts::SAVE } else { texts::ADD },
                Emphasis::Primary,
                rust("connection.save"),
            )
        },
        cancel(),
    ];
    let live = |id: &str, label: &str, reason: &str, op: Op| {
        let mut action = button(id, label, Emphasis::Secondary, op);
        if !inputs.asks {
            action.enabled = false;
            action.reason = Some(reason.to_owned());
            action.emphasis = Emphasis::Quiet;
        }
        action
    };
    if schema.supports_test {
        buttons.push(live(
            "test",
            texts::TEST,
            connection_texts::TEST_NEEDS_RUNTIME,
            rust("connection.test"),
        ));
    }
    if inputs.connection.is_some() {
        if schema.allows("disable") && !disabled {
            buttons.push(button(
                "disable",
                texts::DISABLE,
                Emphasis::Secondary,
                rust("connection.disable"),
            ));
        }
        if schema.allows("remove") {
            let mut remove = button(
                "remove",
                texts::REMOVE,
                Emphasis::Danger,
                rust("connection.remove"),
            );
            remove.confirm = Some(Confirm {
                text: texts::REMOVE_CONFIRMATION.to_owned(),
                confirm: texts::REMOVE.to_owned(),
                cancel: texts::CANCEL.to_owned(),
            });
            buttons.push(remove);
        }
    }
    buttons
}

fn button(id: &str, label: &str, emphasis: Emphasis, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op,
    }
}
