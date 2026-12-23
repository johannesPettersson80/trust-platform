//! The forms that add a computer or a runtime (specification 25 §5.2). They write to no runtime, so
//! they name none; the ones that belong to a computer on the canvas name that computer.

use serde_json::{json, Map, Value};
use trust_runtime::computer_install::target::DEFAULT_RUNTIME;
use trust_runtime::search::project_choices::Computer;

use super::{button, FormRequest, RuntimeSetup};
use crate::texts::chips as chip_texts;
use crate::texts::computers as computer_texts;
use crate::texts::forms as texts;
use crate::topology;
use crate::view::chips;
use crate::view::types::{Emphasis, FieldKind, FieldOption, Form, FormField, FormSection, Op};

/// What a form knows of the computer that it is about.
#[derive(Debug, Default)]
pub struct Site<'a> {
    /// The computer, as the project keeps it or with its address alone.
    pub computer: Option<Computer>,
    /// Who signed in last to a computer over SSH.
    pub user: Option<&'a str>,
    /// The USB serial ports of the chips that can be the one of the form.
    pub ports: Vec<String>,
}

impl RuntimeSetup {
    /// The identity of its form.
    #[must_use]
    pub fn form_id(self) -> &'static str {
        match self {
            Self::Connect => "runtime.connect",
            Self::Local => "runtime.local",
            Self::Computer => "computer",
            Self::Install => "computer.install",
            Self::Chip => "chip.install",
        }
    }
}

/// What one of the forms is made of.
struct Parts {
    title: String,
    purpose: String,
    fields: Vec<FormField>,
    /// What hardly anybody changes, in a closed section.
    more: Vec<FormField>,
    action: &'static str,
    note: Option<&'static str>,
    label: &'static str,
}

/// The form that `request` opens with its `setup`; it starts with what `site` and the request's
/// prefill say.
#[must_use]
pub fn setup_form(setup: RuntimeSetup, request: &FormRequest, site: &Site<'_>) -> Form {
    let name = site.computer.as_ref().map(topology::computer_title);
    let said = |key: &str| request.prefill.as_ref()?.get(key)?.as_str();
    // A runtime that was found has a name, and its address is filled in.
    let label = said("label").filter(|label| !label.trim().is_empty());
    let model = said("chip").map(|chip| chips::model(chip).unwrap_or_else(|| chip.to_owned()));
    let model = model.unwrap_or_default();
    let parts = match setup {
        RuntimeSetup::Connect => Parts {
            title: label.map_or_else(
                || texts::CONNECT_EXISTING_RUNTIME.to_owned(),
                texts::add_named,
            ),
            purpose: texts::CONNECT_RUNTIME_PURPOSE.to_owned(),
            fields: connect_fields(site),
            more: Vec::new(),
            action: "runtime.add_host",
            // On a computer that the user knows, its address is known too.
            note: (name.is_none() && said("endpoint").is_none()).then_some(texts::USE_SEARCH_HINT),
            label: texts::ADD_RUNTIME,
        },
        RuntimeSetup::Local => Parts {
            title: texts::ADD_A_RUNTIME.to_owned(),
            purpose: texts::LOCAL_RUNTIME_PURPOSE.to_owned(),
            fields: local_fields(),
            more: Vec::new(),
            action: "runtime.add_local",
            note: None,
            label: texts::CREATE_RUNTIME,
        },
        RuntimeSetup::Computer => Parts {
            title: name.unwrap_or_else(|| texts::ANOTHER_COMPUTER.to_owned()),
            purpose: computer_texts::COMPUTER_PURPOSE.to_owned(),
            fields: computer_fields(site),
            more: Vec::new(),
            action: "computer.save",
            note: None,
            label: if site.computer.is_some() {
                computer_texts::SAVE
            } else {
                computer_texts::ADD
            },
        },
        RuntimeSetup::Install => Parts {
            title: computer_texts::INSTALL_TRUST.to_owned(),
            purpose: computer_texts::install_purpose(&name.unwrap_or_default()),
            fields: install_fields(site),
            more: Vec::new(),
            action: "computer.install",
            note: None,
            label: computer_texts::INSTALL_TRUST,
        },
        RuntimeSetup::Chip => chip_parts(site, label, &model, said("port").is_some()),
    };
    let id = super::form_id(request);
    let payload = payload(&id, request, site, label);
    Form {
        protocol: id.clone(),
        id,
        title: parts.title,
        breadcrumb: texts::RUNTIME_SETUP_BREADCRUMB.to_owned(),
        owner_line: String::new(),
        purpose: Some(parts.purpose),
        runtime: None,
        runtime_choices: Vec::new(),
        sections: [
            (None, parts.fields),
            (Some(texts::ADVANCED.to_owned()), parts.more),
        ]
        .into_iter()
        .filter(|(_, fields)| !fields.is_empty())
        .map(|(heading, fields)| FormSection {
            collapsed: heading.is_some(),
            heading,
            fields: filled(fields, request.prefill.as_ref()),
        })
        .collect(),
        buttons: vec![button(
            "add_runtime",
            parts.label,
            Emphasis::Primary,
            Op::Rust {
                action: parts.action.to_owned(),
                payload,
            },
        )],
        note: parts.note.map(str::to_owned),
    }
}

/// What the form of a chip asks for: of the chip `label`, which has truST and is updated, or of a
/// new one of the model `model`. `plugged` says that its port is known.
fn chip_parts(site: &Site<'_>, label: Option<&str>, model: &str, plugged: bool) -> Parts {
    let mut fields = Vec::from_iter(which_chip(site).filter(|_| !plugged));
    // One that is updated keeps its name and its network.
    if label.is_none() {
        fields.extend(chip_fields());
    }
    Parts {
        title: label.map_or_else(|| chip_texts::install_on(model), chip_texts::update),
        purpose: label.map_or_else(
            || chip_texts::PURPOSE.to_owned(),
            chip_texts::update_purpose,
        ),
        fields,
        more: chip_more(),
        action: "chip.install",
        note: None,
        label: if label.is_some() {
            computer_texts::UPDATE_TRUST
        } else {
            computer_texts::INSTALL_TRUST
        },
    }
}

/// What the button of the form `id` sends beside the user's values.
fn payload(id: &str, request: &FormRequest, site: &Site<'_>, label: Option<&str>) -> Value {
    let said = |key: &str| request.prefill.as_ref()?.get(key);
    let mut payload = json!({ "form": id });
    for key in ["chip", "port"] {
        if let Some(value) = said(key).filter(|value| value.is_string()) {
            payload[key] = value.clone();
        }
    }
    // An installation that failed is tried again on the same chip.
    if let Some(updates) = said("updates") {
        payload["updates"] = updates.clone();
        if let [only] = &site.ports[..] {
            payload["port"] = json!(only);
        }
    }
    if let Some(computer) = &site.computer {
        payload["computer"] = json!(computer.address);
    }
    if let Some(label) = label {
        payload["label"] = json!(label);
    }
    payload
}

/// `fields` with what a find or an earlier answer already says.
fn filled(mut fields: Vec<FormField>, prefill: Option<&Map<String, Value>>) -> Vec<FormField> {
    for field in &mut fields {
        if let Some(value) = prefill.and_then(|prefill| prefill.get(&field.id)) {
            field.value = value.clone();
        }
    }
    fields
}

/// The address of a runtime that already runs, and its token, which is optional.
fn connect_fields(site: &Site<'_>) -> Vec<FormField> {
    let address = site.computer.as_ref().map_or("", Computer::host);
    vec![
        FormField {
            value: json!(address),
            ..field(
                "endpoint",
                texts::RUNTIME_ADDRESS,
                FieldKind::Text,
                texts::RUNTIME_ADDRESS_PLACEHOLDER,
                texts::RUNTIME_ADDRESS_HELP,
            )
        },
        optional(field(
            "token",
            texts::RUNTIME_TOKEN,
            FieldKind::Secret,
            texts::RUNTIME_TOKEN_PLACEHOLDER,
            texts::RUNTIME_TOKEN_HELP,
        )),
    ]
}

/// The name of another runtime on this computer, and its template: the simulator, or loopback
/// I/O.
fn local_fields() -> Vec<FormField> {
    let template = |value: &str, label: &str| FieldOption {
        value: value.to_owned(),
        label: label.to_owned(),
    };
    vec![
        field(
            "name",
            texts::RUNTIME_NAME,
            FieldKind::Text,
            texts::RUNTIME_NAME_PLACEHOLDER,
            texts::RUNTIME_NAME_HELP,
        ),
        FormField {
            value: json!("simulate"),
            options: vec![
                template("simulate", texts::TEMPLATE_SIMULATOR),
                template("empty", texts::TEMPLATE_EMPTY),
            ],
            ..field(
                "template",
                texts::RUNTIME_TEMPLATE,
                FieldKind::Choice,
                "",
                "",
            )
        },
    ]
}

/// Where a computer is and what the canvas calls it.
fn computer_fields(site: &Site<'_>) -> Vec<FormField> {
    let kept = site.computer.as_ref();
    vec![
        FormField {
            value: json!(kept.map_or("", |computer| computer.address.as_str())),
            ..field(
                "address",
                computer_texts::ADDRESS,
                FieldKind::Text,
                computer_texts::ADDRESS_PLACEHOLDER,
                computer_texts::ADDRESS_HELP,
            )
        },
        optional(FormField {
            value: json!(kept.map_or("", |computer| computer.name.as_str())),
            ..field(
                "name",
                computer_texts::NAME,
                FieldKind::Text,
                computer_texts::NAME_PLACEHOLDER,
                computer_texts::NAME_HELP,
            )
        }),
    ]
}

/// Who signs in, and what the new runtime is called.
fn install_fields(site: &Site<'_>) -> Vec<FormField> {
    vec![
        FormField {
            value: json!(site.user.unwrap_or_default()),
            ..field(
                "user",
                computer_texts::USER,
                FieldKind::Text,
                computer_texts::USER_PLACEHOLDER,
                computer_texts::USER_HELP,
            )
        },
        FormField {
            value: json!(DEFAULT_RUNTIME),
            ..field(
                "name",
                computer_texts::RUNTIME_NAME,
                FieldKind::Text,
                DEFAULT_RUNTIME,
                computer_texts::RUNTIME_NAME_HELP,
            )
        },
    ]
}

/// Which chip, when more than one is connected. None is chosen beforehand: the one that is loses the
/// firmware that is on it.
fn which_chip(site: &Site<'_>) -> Option<FormField> {
    let option = |value: &str, label: &str| FieldOption {
        value: value.to_owned(),
        label: label.to_owned(),
    };
    let ports = site.ports.iter().map(|port| option(port, port));
    (site.ports.len() > 1).then(|| FormField {
        value: json!(""),
        options: [option("", chip_texts::CHOOSE_CHIP)]
            .into_iter()
            .chain(ports)
            .collect(),
        ..field(
            "port",
            chip_texts::PORT,
            FieldKind::Choice,
            "",
            chip_texts::PORT_HELP,
        )
    })
}

/// What the chip is called, and the network that it joins.
fn chip_fields() -> [FormField; 3] {
    [
        optional(field(
            "name",
            chip_texts::NAME,
            FieldKind::Text,
            chip_texts::NAME_PLACEHOLDER,
            chip_texts::NAME_HELP,
        )),
        optional(field(
            "wifi",
            chip_texts::WIFI,
            FieldKind::Text,
            "",
            chip_texts::WIFI_HELP,
        )),
        optional(field(
            "password",
            chip_texts::WIFI_PASSWORD,
            FieldKind::Secret,
            "",
            chip_texts::WIFI_PASSWORD_HELP,
        )),
    ]
}

/// What only a new start with the chip, or a firmware of one's own, needs.
fn chip_more() -> Vec<FormField> {
    vec![
        FormField {
            value: json!(false),
            ..optional(field(
                "reset",
                chip_texts::RESET,
                FieldKind::Boolean,
                "",
                chip_texts::RESET_HELP,
            ))
        },
        optional(field(
            "folder",
            chip_texts::FOLDER,
            FieldKind::Text,
            "",
            chip_texts::FOLDER_HELP,
        )),
    ]
}

/// A field that the user may leave empty.
fn optional(field: FormField) -> FormField {
    FormField {
        required: false,
        required_mark: None,
        ..field
    }
}

/// A required field of a setup form, empty until the user types.
pub(super) fn field(
    id: &str,
    label: &str,
    kind: FieldKind,
    placeholder: &str,
    help: &str,
) -> FormField {
    FormField {
        id: id.to_owned(),
        label: label.to_owned(),
        required: true,
        required_mark: Some(texts::REQUIRED_MARK.to_owned()),
        kind,
        value: Value::String(String::new()),
        options: Vec::new(),
        help: help.to_owned(),
        error: None,
        visible_when: None,
        list: None,
        placeholder: Some(placeholder.to_owned()).filter(|text| !text.is_empty()),
        forget_after_post: false,
    }
}
