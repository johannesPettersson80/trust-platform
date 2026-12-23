//! The forms of the panel (specification 25 §5.2 to §5.4, §5.9 and §5.13): the form of a
//! connection, to add one or to edit one, and the forms that add a computer or a runtime (`setup`).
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
//! - `submit`: what a submitted form saves, `visible` and `coerce_submission`.

mod catalog;
mod setup;
mod submit;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use trust_runtime::security::SECRET_MARKER;

pub use catalog::{
    Catalog, CatalogField, CatalogProtocol, ItemField, ListTexts, OneOf, PickerGroup, PickerText,
};
pub use setup::{setup_form, Site};
pub use submit::{coerce_submission, visible};

use crate::request::ChipInstall;
use crate::texts::browse as browse_texts;
use crate::texts::connections as connection_texts;
use crate::texts::forms as texts;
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
    /// The form that adds a computer or a runtime.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<RuntimeSetup>,
    /// The address of the computer on the canvas that such a form is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// The runtime that the connection belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// The connection that the form edits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    /// The values that a quick start or a find fills in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefill: Option<Map<String, Value>>,
}

/// The action that opens the form of an entry of `Runtimes`.
pub(crate) fn setup(setup: RuntimeSetup) -> Op {
    opened(&FormRequest {
        setup: Some(setup),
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

/// The forms that add a computer or a runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSetup {
    /// `Runtime you already have`.
    Connect,
    /// `Runtime on this computer`.
    Local,
    /// `Raspberry Pi or Linux computer`: a computer goes on the canvas, or gets another address or
    /// name there.
    Computer,
    /// `Install truST` on a computer of the canvas.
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
    /// Whether that runtime is the simulator, which runs no service.
    pub simulator: bool,
    /// Whether a device can be asked from where that runtime reaches it (`write::asker`).
    pub asks: bool,
    /// The values that a quick start or a find fills in.
    pub prefill: Option<&'a Map<String, Value>>,
    /// The connection that the form edits; `None` for a new one.
    pub connection: Option<&'a EditedConnection>,
}

/// The form of a connection of `protocol`: a new one on `inputs.runtime`, with the values of
/// `inputs.prefill`, or `inputs.connection` to edit. Every field shows its current value, the
/// prefill or its default, and never a secret; the advanced fields follow under `Advanced`, open
/// (specification 25 §5.13).
///
/// # Errors
///
/// The catalog does not hold `protocol`; the text says so for the pane's notice.
pub fn connection_form(protocol: &str, inputs: &FormInputs<'_>) -> Result<Form, String> {
    let Some(schema) = inputs.catalog.protocol(protocol) else {
        return Err(texts::NO_NATIVE_SCHEMA.to_owned());
    };
    let edited = inputs.connection;
    let request = FormRequest {
        protocol: Some(schema.id.clone()),
        runtime: Some(inputs.runtime.id.0.clone()),
        connection: edited.map(|connection| connection.id.0.clone()),
        prefill: inputs.prefill.filter(|_| edited.is_none()).cloned(),
        ..FormRequest::default()
    };
    let id = form_id(&request);
    // A client's server is asked for its variables before anything is written.
    let by_address = edited.is_none() && topology::lists_variables(&schema.id);
    let (basic, advanced): (Vec<&CatalogField>, Vec<&CatalogField>) =
        schema.fields.iter().partition(|field| !field.advanced);
    let section = |heading: Option<&str>, fields: Vec<&CatalogField>| FormSection {
        heading: heading.map(str::to_owned),
        collapsed: heading.is_some(),
        fields: fields
            .into_iter()
            .map(|field| FormField {
                placeholder: kept_secret(field, inputs).or_else(|| field.example.clone()),
                ..form_field(field, current_value(field, inputs))
            })
            .collect(),
    };
    let sections = if by_address {
        vec![FormSection {
            heading: None,
            collapsed: false,
            fields: vec![address_field(&schema.id, inputs.prefill)],
        }]
    } else {
        let mut sections = vec![section(None, basic)];
        if !advanced.is_empty() {
            sections.push(section(Some(texts::ADVANCED), advanced));
        }
        sections
    };
    let (title, breadcrumb, runtime_choices) = match edited {
        Some(connection) => (
            connection.protocol_name.clone(),
            texts::edit_breadcrumb(&connection.protocol_name),
            // An edit writes to the runtime the connection belongs to, so it offers no other one.
            Vec::new(),
        ),
        None => (
            texts::add_title(&schema.title),
            texts::ADD_FORM_BREADCRUMB.to_owned(),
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
    Ok(Form {
        buttons: if by_address {
            address_buttons(schema, &id, inputs)
        } else {
            form_buttons(schema, &id, inputs)
        },
        id,
        protocol: schema.id.clone(),
        title,
        breadcrumb,
        owner_line: texts::owner_line(&inputs.runtime.name),
        purpose: (!schema.purpose.is_empty()).then(|| schema.purpose.clone()),
        runtime: Some(inputs.runtime.clone()),
        runtime_choices,
        sections,
        note: match edited {
            Some(connection) if connection.disabled => Some(texts::DISABLED_NOTE.to_owned()),
            Some(_) => None,
            None if by_address => None,
            None if inputs.simulator && states::is_service(&schema.id) => {
                Some(texts::ADD_NOTE_SIMULATOR.to_owned())
            }
            None => Some(texts::add_note(&inputs.runtime.name)),
        },
    })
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
            Value::String(String::new())
        } else {
            field.default.clone()
        }
    })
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
        "json_array" => FieldKind::List,
        "json_object" => FieldKind::Object,
        _ => FieldKind::Text,
    }
}

fn form_field(field: &CatalogField, value: Value) -> FormField {
    let kind = field_kind(field);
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
        required_mark: field.required.then(|| texts::REQUIRED_MARK.to_owned()),
        kind,
        value,
        options: field
            .options
            .iter()
            .map(|option| FieldOption {
                value: option.clone(),
                label: field
                    .option_labels
                    .get(option)
                    .cloned()
                    .unwrap_or_else(|| option.clone()),
            })
            .collect(),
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
    let words = field.list.clone().unwrap_or_else(|| ListTexts {
        item_noun: "item".to_owned(),
        empty_text: String::new(),
        item_template: Value::String(String::new()),
        item_type: None,
        item_fields: Vec::new(),
        item_one_of: Vec::new(),
    });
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
        item_title: texts::item_title(&words.item_noun),
        add_label: texts::add_item(&words.item_noun),
        properties: properties(&words, &template, items),
        item_noun: words.item_noun,
        empty_text: words.empty_text,
        can_add: !template.is_null(),
        item_kind,
        item_template: template,
    }
}

/// The properties of the object items of a list: the described ones in their order, each with
/// the properties it can be exchanged for, then any other key of the template or the items.
fn properties(words: &ListTexts, template: &Value, items: &[Value]) -> Vec<ListProperty> {
    let described = words.item_fields.iter().map(|field| ListProperty {
        key: field.id.clone(),
        label: field.label.clone(),
        kind: match field.field_type.as_str() {
            "enum" => FieldKind::Choice,
            "number" => FieldKind::Number,
            "boolean" => FieldKind::Boolean,
            _ => FieldKind::Text,
        },
        required: field.required,
        options: field
            .options
            .iter()
            .map(|option| FieldOption {
                value: option.clone(),
                label: words::choice(option),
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
            if !known.contains(key) {
                others.entry(key).or_insert(value);
            }
        }
    }
    described
        .chain(others.into_iter().map(|(key, value)| ListProperty {
            key: key.clone(),
            label: texts::property_label(key),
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
                &match inputs.connection {
                    Some(_) => texts::SAVE.to_owned(),
                    None => texts::add_to(&inputs.runtime.name),
                },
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
                confirm: texts::CONFIRM_REMOVE.to_owned(),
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
