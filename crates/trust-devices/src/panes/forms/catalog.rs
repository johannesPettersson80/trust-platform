//! The communication catalog as the forms read it: the protocols of a `comm.schema` answer, with
//! the words of the add picker and of the forms that the answer carries (specification 11,
//! "Communication schema, capabilities, and Test"). A runtime says what it can do, and the tool how
//! that is called: a runtime of an earlier release gets the words of the tool's own catalog, so that
//! one thing has one name on the whole canvas (specification 25 §5.14).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::gather::Gathered;
use crate::view::types::{FieldOption, ItemRule, VisibleWhen};

/// The protocols of a communication catalog, with the add picker's groups.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    /// The picker's groups, in their canonical order.
    pub groups: Vec<PickerGroup>,
    /// The protocols, in the catalog's order.
    pub protocols: Vec<CatalogProtocol>,
    /// The kinds that the tool offers and this runtime does not have, in the tool's words.
    pub absent: Vec<CatalogProtocol>,
}

/// A group of the add picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerGroup {
    /// Its stable identity.
    pub id: String,
    /// Its name.
    pub label: String,
    /// The protocols it holds, in their order.
    pub protocols: Vec<String>,
}

/// A protocol's entry in the add picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerText {
    /// The entry's title.
    pub title: String,
    /// Its badge.
    pub badge: String,
    /// What the protocol is for, in the picker's words.
    pub purpose: String,
}

/// A protocol of the catalog.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogProtocol {
    /// Its ID, such as `modbus_tcp`.
    pub id: String,
    /// Its title, the form's word.
    pub title: String,
    /// What it is for, the form's words.
    pub purpose: String,
    /// Whether `Test` can test it.
    pub supports_test: bool,
    /// Whether it holds several instances, the catalog's `supports_multi_instance`.
    pub several_instances: bool,
    /// The actions it allows, such as `disable`.
    pub actions: Vec<String>,
    /// Its fields.
    pub fields: Vec<CatalogField>,
    /// Its entry in the add picker; `None` for a protocol the catalog gives none.
    pub picker: Option<PickerText>,
}

/// A field of a protocol.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the field"
)]
pub struct CatalogField {
    /// Its ID.
    pub id: String,
    /// Its label.
    pub label: String,
    /// Its schema type, such as `number` or `json_array`.
    pub field_type: String,
    /// Whether it is required.
    pub required: bool,
    /// Whether it belongs under `Advanced`.
    pub advanced: bool,
    /// Whether it counts only for a connection as older projects have it, so that the form of a new one
    /// does not ask for it.
    pub kept: bool,
    /// Whether it holds a secret.
    pub secret: bool,
    /// Its help.
    pub help: String,
    /// Its default.
    pub default: Value,
    /// An example of what it takes, for a field that only the user can fill: a new connection
    /// shows it in an empty field and never the default.
    pub example: Option<String>,
    /// The port of its address when the user types none.
    pub default_port: Option<u16>,
    /// The options of a choice.
    pub options: Vec<String>,
    /// What a text field offers beside anything else that the user types: the network ports of the
    /// runtime's computer.
    pub suggestions: Vec<FieldOption>,
    /// The label of each option.
    pub option_labels: BTreeMap<String, String>,
    /// When it is shown.
    pub visible_when: Option<VisibleWhen>,
    /// The words and the seed of a list's editor.
    pub list: Option<ListTexts>,
}

/// The words and the seed of a list editor, as the catalog gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct ListTexts {
    /// What one item is called.
    pub item_noun: String,
    /// Whether an item is known by its place, counted from 0.
    pub places: bool,
    /// What shows while the list is empty.
    pub empty_text: String,
    /// The item that adding appends when the list holds none to copy; null when none can be
    /// added.
    pub item_template: Value,
    /// The type of each item of a list of numbers, such as `unsigned`.
    pub item_type: Option<String>,
    /// The properties of each item of a list of objects, in their order.
    pub item_fields: Vec<ItemField>,
    /// The groups of properties of which an item sets exactly one.
    pub item_one_of: Vec<OneOf>,
}

impl ListTexts {
    /// Whether the catalog describes the list's items, which a new item then starts from.
    #[must_use]
    pub fn describes_items(&self) -> bool {
        self.item_type.is_some() || !self.item_fields.is_empty()
    }
}

/// A property of the items of a list of objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemField {
    /// Its key in an item.
    pub id: String,
    /// Its label.
    pub label: String,
    /// What it does, in one sentence.
    pub help: String,
    /// `string`, `number`, `boolean` or `enum`.
    pub field_type: String,
    /// Whether an item needs it.
    pub required: bool,
    /// The choices of an `enum`.
    pub options: Vec<String>,
    /// The names of the choices that do not read as their values.
    pub option_labels: BTreeMap<String, String>,
    /// An example of what it takes, which an empty one shows.
    pub example: Option<String>,
    /// The choice of the same item that it depends on.
    pub visible_when: Option<ItemRule>,
}

/// Properties of which an item sets exactly one; a new item holds the first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OneOf {
    /// The properties.
    pub fields: Vec<String>,
    /// The protocol's boolean field that, while on, lets an item set none of them.
    pub unless: Option<String>,
}

impl Catalog {
    /// The catalog of a `comm.schema` answer; `None` when the answer holds no list of protocols.
    #[must_use]
    pub fn parse(answer: &Value) -> Option<Self> {
        let protocols = answer.get("protocols")?.as_array()?;
        Some(Self {
            groups: answer
                .get("picker_groups")
                .and_then(Value::as_array)
                .map(|groups| groups.iter().filter_map(PickerGroup::parse).collect())
                .unwrap_or_default(),
            protocols: protocols
                .iter()
                .filter_map(CatalogProtocol::parse)
                .collect(),
            absent: Vec::new(),
        })
    }

    /// The catalog of the runtime at the control endpoint `endpoint` (specification 25 §5.14):
    /// the one it served this gather, in the tool's words, else the tool's own.
    #[must_use]
    pub fn for_runtime(gathered: &Gathered, endpoint: Option<&str>) -> Option<Self> {
        let own = gathered.project.catalog.as_ref().ok().and_then(Self::parse);
        let served = endpoint
            .map(str::trim)
            .filter(|endpoint| !endpoint.is_empty())
            .and_then(|endpoint| {
                gathered
                    .targets
                    .iter()
                    .find(|report| report.target.endpoint.trim() == endpoint)
            })
            .and_then(|report| match &report.live.schema {
                Some(Ok(answer)) => Self::parse(answer),
                _ => None,
            });
        match (served, own) {
            (Some(served), Some(own)) => Some(served.with_words_of(&own)),
            (served, own) => served.or(own),
        }
    }

    /// The catalog of the `comm.schema` answer `served` in the words of the tool's own catalog `own`
    /// (specification 25 §5.14); `None` when `served` holds no list of protocols.
    #[must_use]
    pub fn served_with_words_of(served: &Value, own: Option<&Self>) -> Option<Self> {
        let served = Self::parse(served)?;
        Some(match own {
            Some(own) => served.with_words_of(own),
            None => served,
        })
    }

    /// The protocol `id`, when the runtime has it.
    #[must_use]
    pub fn protocol(&self, id: &str) -> Option<&CatalogProtocol> {
        self.protocols.iter().find(|protocol| protocol.id == id)
    }

    /// The protocol `id`, also when only the tool knows it (specification 25 §5.2: every kind of thing
    /// is on offer at every runtime, and says why it does not work there).
    #[must_use]
    pub fn offered(&self, id: &str) -> Option<&CatalogProtocol> {
        self.protocol(id)
            .or_else(|| self.absent.iter().find(|protocol| protocol.id == id))
    }

    /// This catalog in the words of `own`: its groups, the titles, the help and the list words of
    /// every protocol and field that `own` knows too, and the kinds that only `own` has.
    fn with_words_of(mut self, own: &Self) -> Self {
        self.groups.clone_from(&own.groups);
        let lacks = |protocol: &&CatalogProtocol| {
            protocol.picker.is_some() && self.protocol(&protocol.id).is_none()
        };
        self.absent = own.protocols.iter().filter(lacks).cloned().collect();
        for protocol in &mut self.protocols {
            let Some(known) = own.protocol(&protocol.id) else {
                // Nobody knows whether it is a device or a setting, so the user can choose it.
                protocol.picker = protocol
                    .picker
                    .take()
                    .or_else(|| Some(protocol.own_words()));
                continue;
            };
            protocol.title.clone_from(&known.title);
            protocol.purpose.clone_from(&known.purpose);
            protocol.picker.clone_from(&known.picker);
            for field in &mut protocol.fields {
                if let Some(known) = known.field(&field.id) {
                    field.in_the_words_of(known);
                }
            }
        }
        self
    }
}

impl PickerGroup {
    fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            id: value.get("id")?.as_str()?.to_owned(),
            label: text(value, "label"),
            protocols: strings(value, "protocols"),
        })
    }
}

impl PickerText {
    fn parse(value: &Value) -> Option<Self> {
        let word = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            title: word("title")?,
            badge: word("badge")?,
            purpose: word("purpose")?,
        })
    }
}

impl CatalogProtocol {
    /// The protocol that the catalog's entry `value` describes; `None` without an ID.
    pub(crate) fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            id: value.get("id")?.as_str()?.to_owned(),
            title: text(value, "title"),
            purpose: text(value, "purpose"),
            supports_test: flag(value, "supports_test"),
            several_instances: flag(value, "supports_multi_instance"),
            actions: strings(value, "actions"),
            fields: value
                .get("fields")
                .and_then(Value::as_array)
                .map(|fields| fields.iter().filter_map(CatalogField::parse).collect())
                .unwrap_or_default(),
            picker: value.get("picker").and_then(PickerText::parse),
        })
    }

    /// An entry of the add picker in the protocol's own words.
    fn own_words(&self) -> PickerText {
        let badge: String = self
            .id
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(3)
            .collect();
        PickerText {
            title: self.title.clone(),
            badge: badge.to_uppercase(),
            purpose: self.purpose.clone(),
        }
    }

    /// What the form calls `path`: a field, or a property of an item of a list, such as
    /// `points[0].address`.
    #[must_use]
    pub fn label(&self, path: &str) -> Option<&str> {
        if let Some(field) = self.field(path) {
            return Some(&field.label);
        }
        let (list, item) = path.split_once('[')?;
        let (_, property) = item.split_once("].")?;
        let items = &self.field(list)?.list.as_ref()?.item_fields;
        let property = items.iter().find(|field| field.id == property)?;
        Some(&property.label)
    }

    /// The field `id`.
    #[must_use]
    pub fn field(&self, id: &str) -> Option<&CatalogField> {
        self.fields.iter().find(|field| field.id == id)
    }

    /// Whether the protocol allows `action`.
    #[must_use]
    pub fn allows(&self, action: &str) -> bool {
        self.actions.iter().any(|allowed| allowed == action)
    }

    /// The action of the add form's Save and `Apply to running runtime`, in the panel and on the
    /// canvas (specification 25 §5.9): `add` to a protocol that holds several instances and can be
    /// added to, else `upsert`, which writes the one connection of any other protocol. An `upsert`
    /// without an instance writes over a protocol's first connection, so the add form of a second
    /// device must not send one.
    #[must_use]
    pub fn add_form_action(&self) -> &'static str {
        if self.several_instances && self.allows("add") {
            "add"
        } else {
            "upsert"
        }
    }
}

impl CatalogField {
    fn in_the_words_of(&mut self, known: &Self) {
        self.label.clone_from(&known.label);
        self.help.clone_from(&known.help);
        self.example.clone_from(&known.example);
        self.option_labels.clone_from(&known.option_labels);
        match (&mut self.list, &known.list) {
            // What an item holds stays as the runtime reads it.
            (Some(list), Some(known)) if list.describes_items() || !known.describes_items() => {
                list.item_noun.clone_from(&known.item_noun);
                list.empty_text.clone_from(&known.empty_text);
                for field in &mut list.item_fields {
                    let known = known.item_fields.iter().find(|own| own.id == field.id);
                    if let Some(known) = known {
                        field.label.clone_from(&known.label);
                        field.help.clone_from(&known.help);
                        field.option_labels.clone_from(&known.option_labels);
                    }
                }
            }
            (list, Some(known)) => *list = Some(known.clone()),
            (_, None) => {}
        }
    }

    fn parse(value: &Value) -> Option<Self> {
        let field_type = text(value, "type");
        Some(Self {
            id: value.get("id")?.as_str()?.to_owned(),
            label: text(value, "label"),
            secret: flag(value, "secret") || field_type == "secret",
            field_type,
            required: flag(value, "required"),
            advanced: flag(value, "advanced"),
            kept: flag(value, "kept"),
            help: text(value, "help"),
            default: value.get("default").cloned().unwrap_or(Value::Null),
            example: value
                .get("example")
                .and_then(Value::as_str)
                .map(str::to_owned),
            default_port: value
                .get("validation")
                .and_then(|rules| rules.get("default_port"))
                .and_then(Value::as_u64)
                .and_then(|port| u16::try_from(port).ok()),
            options: strings(value, "options"),
            suggestions: value
                .get("suggestions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|port| FieldOption {
                    value: text(port, "value"),
                    label: text(port, "label"),
                })
                .collect(),
            option_labels: labels(value),
            visible_when: value.get("visible_when").and_then(|rule| {
                Some(VisibleWhen {
                    field: rule.get("field")?.as_str()?.to_owned(),
                    equals: rule.get("equals").map(value_text).unwrap_or_default(),
                })
            }),
            list: value.get("list").and_then(ListTexts::parse),
        })
    }
}

impl ListTexts {
    fn parse(list: &Value) -> Option<Self> {
        let objects = |key: &str| {
            list.get(key)
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
        };
        Some(Self {
            item_noun: list.get("item_noun")?.as_str()?.to_owned(),
            places: flag(list, "places"),
            empty_text: text(list, "empty_text"),
            item_template: list.get("item_template").cloned().unwrap_or(Value::Null),
            item_type: list
                .get("item_type")
                .and_then(Value::as_str)
                .map(str::to_owned),
            item_fields: objects("item_fields")
                .iter()
                .filter_map(|field| {
                    Some(ItemField {
                        id: field.get("id")?.as_str()?.to_owned(),
                        label: text(field, "label"),
                        help: text(field, "help"),
                        field_type: text(field, "type"),
                        required: flag(field, "required"),
                        options: strings(field, "options"),
                        option_labels: labels(field),
                        example: Some(text(field, "example")).filter(|text| !text.is_empty()),
                        visible_when: field.get("visible_when").map(|rule| ItemRule {
                            field: text(rule, "field"),
                            equals: strings(rule, "equals"),
                        }),
                    })
                })
                .collect(),
            item_one_of: objects("item_one_of")
                .iter()
                .map(|group| OneOf {
                    fields: strings(group, "fields"),
                    unless: group
                        .get("unless")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                })
                .collect(),
        })
    }
}

/// The names of the options of the field or property `value`.
fn labels(value: &Value) -> BTreeMap<String, String> {
    value
        .get("option_labels")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(option, label)| Some((option.clone(), label.as_str()?.to_owned())))
        .collect()
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// A value as the text that a visibility predicate compares.
pub(super) fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
