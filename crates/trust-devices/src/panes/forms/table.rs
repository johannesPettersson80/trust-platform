//! A table of names and texts, such as what the mesh takes from the other runtimes. A form shows it as
//! the list of its entries, each with its two sides, and saves it as the table again (specification 11,
//! "Communication schema").

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::catalog::{CatalogField, ItemField, ListTexts};
use crate::texts::forms as texts;
use crate::view::types::FieldError;

/// The schema type of such a field.
pub(super) const TABLE: &str = "json_object";

/// The words of the list that shows the table `field`. An older runtime sends none.
pub(super) fn words(field: &CatalogField) -> Cow<'_, ListTexts> {
    let known = field.list.as_ref();
    match known.filter(|words| words.item_fields.len() == 2) {
        Some(words) => Cow::Borrowed(words),
        None => Cow::Owned(ListTexts {
            item_noun: texts::ENTRY.to_owned(),
            places: false,
            empty_text: texts::NO_ENTRY.to_owned(),
            item_template: json!({ "name": "", "value": "" }),
            item_type: None,
            item_fields: vec![side("name", texts::NAME), side("value", texts::VALUE)],
            item_one_of: Vec::new(),
        }),
    }
}

fn side(id: &str, label: &str) -> ItemField {
    ItemField {
        id: id.to_owned(),
        label: label.to_owned(),
        help: String::new(),
        field_type: "string".to_owned(),
        required: true,
        options: Vec::new(),
        option_labels: BTreeMap::new(),
        example: None,
        visible_when: None,
    }
}

/// The IDs of the two sides of an entry: its name, and its text.
fn sides(words: &ListTexts) -> [&str; 2] {
    [0, 1].map(|side| words.item_fields[side].id.as_str())
}

/// The entries of the table `value` of `field`. Any other value is given back: the entries that a form
/// showed before, or what it then refuses.
pub(super) fn entries(field: &CatalogField, value: Value) -> Value {
    let Value::Object(table) = value else {
        return value;
    };
    let words = words(field);
    let [name, text] = sides(&words);
    let entry = |(key, value): (String, Value)| json!({ name: key, text: value });
    table.into_iter().map(entry).collect()
}

/// The table of the `entries` of `field`, which have both sides.
///
/// # Errors
///
/// Every entry whose name another one before it has, as an error of its name.
pub(super) fn from_entries(
    field: &CatalogField,
    entries: Vec<Value>,
) -> Result<Value, Vec<FieldError>> {
    let words = words(field);
    let [name, text] = sides(&words);
    let mut table = Map::new();
    let mut errors = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        let key = entry[name].as_str().unwrap_or_default().trim().to_owned();
        if table.insert(key, entry[text].clone()).is_some() {
            errors.push(FieldError {
                field: format!("{}[{index}].{name}", field.id),
                message: texts::IN_THE_LIST_ALREADY.to_owned(),
            });
        }
    }
    if errors.is_empty() {
        Ok(Value::Object(table))
    } else {
        Err(errors)
    }
}
