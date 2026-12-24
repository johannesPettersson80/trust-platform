//! What a submitted form saves (specification 25 §5.9): the value of every field that is shown,
//! converted to the field's schema type. A field whose `visible_when` predicate does not hold is
//! ignored, and a value that does not fit its type is a field error of its field, never text.
//! The items of a list that the catalog describes are checked as the runtime's configuration
//! parser reads them (specification 11).

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};

use serde_json::{Map, Value};

use super::catalog::{value_text, CatalogField, CatalogProtocol, ItemField, ListTexts};
use super::table;
use crate::texts::forms as texts;
use crate::view::types::FieldError;

/// Whether `field` of `protocol` is shown for the submitted `values`: it has no `visible_when`
/// predicate, or the value of the field the predicate names, or else that field's default,
/// equals the predicate's value (specification 25 §5.9).
#[must_use]
pub fn visible(
    protocol: &CatalogProtocol,
    field: &CatalogField,
    values: &Map<String, Value>,
) -> bool {
    let Some(rule) = &field.visible_when else {
        return true;
    };
    let controlling = values
        .get(&rule.field)
        .or_else(|| protocol.field(&rule.field).map(|field| &field.default));
    controlling.map_or_else(String::new, value_text) == rule.equals
}

/// The parameters that the submitted `values` of a form of `protocol` save: the value of every
/// field that is shown, converted to the field's schema type (specification 25 §5.9). Values of
/// hidden fields and of fields the protocol does not have are left out, and so is a secret left
/// empty as null.
///
/// # Errors
///
/// Every value that does not fit its field's type, as a field error of that field: text in a
/// number field, a value that is not one of a choice's options, a list that is none, each property of
/// an item that the description of the list refuses, as `points[0].address`, and a name that stands in
/// a table twice. Such a value is never sent as text.
pub fn coerce_submission(
    protocol: &CatalogProtocol,
    values: &Map<String, Value>,
) -> Result<Map<String, Value>, Vec<FieldError>> {
    coerce_change(protocol, values, &Map::new())
}

/// [`coerce_submission`] of a form that changes the connection `stored`: an entry of a list that the user left as
/// it is stays so, also when a new one would need more, such as a name (specification 25 §5.14).
///
/// # Errors
///
/// As [`coerce_submission`].
pub fn coerce_change(
    protocol: &CatalogProtocol,
    values: &Map<String, Value>,
    stored: &Map<String, Value>,
) -> Result<Map<String, Value>, Vec<FieldError>> {
    let mut params = Map::new();
    let mut errors = Vec::new();
    for field in &protocol.fields {
        let Some(value) = values.get(&field.id) else {
            continue;
        };
        if !visible(protocol, field, values) {
            continue;
        }
        let stored = stored.get(&field.id).and_then(Value::as_array);
        let stored = stored.map_or(&[][..], Vec::as_slice);
        match coerce(protocol, field, value, values, stored) {
            Ok(Some(converted)) => {
                params.insert(field.id.clone(), converted);
            }
            Ok(None) => {}
            Err(refused) => errors.extend(refused),
        }
    }
    if errors.is_empty() {
        Ok(params)
    } else {
        Err(errors)
    }
}

/// `value` of `field` converted to its type; `None` for a value left out. `stored` is what a list holds already.
fn coerce(
    protocol: &CatalogProtocol,
    field: &CatalogField,
    value: &Value,
    values: &Map<String, Value>,
    stored: &[Value],
) -> Result<Option<Value>, Vec<FieldError>> {
    let one = |message: String| refused(&field.id, message);
    let converted = match field.field_type.as_str() {
        "number" if !field.options.is_empty() => whole_number(value)
            .ok()
            .filter(|number| field.options.contains(&number.to_string()))
            .map(Some)
            .ok_or_else(|| texts::CHOOSE_LISTED_VALUE.to_owned()),
        "number" => whole_number(value).map(Some).map_err(str::to_owned),
        "boolean" => on_off(value).map(Some).map_err(str::to_owned),
        "enum" => value
            .as_str()
            .map(str::trim)
            .filter(|text| field.options.iter().any(|option| option == text))
            .map(|text| Some(Value::String(text.to_owned())))
            .ok_or_else(|| texts::CHOOSE_LISTED_VALUE.to_owned()),
        // The connection has no such list, and nobody has started one.
        "json_array" if value.is_null() => Ok(None),
        "json_array" => {
            let items = parsed(value, Value::Array(Vec::new()))
                .and_then(|value| match value {
                    Value::Array(items) => Some(items),
                    _ => None,
                })
                .ok_or_else(|| one(texts::ENTER_JSON_ARRAY.to_owned()))?;
            return list_items(protocol, field, &items, values, stored)
                .map(|items| Some(Value::Array(items)));
        }
        table::TABLE => {
            let entries = value
                .as_array()
                .ok_or_else(|| one(texts::ENTER_JSON_ARRAY.to_owned()))?;
            let words = table::words(field);
            return described_items(protocol, &words, &field.id, entries, values, &[])
                .and_then(|entries| table::from_entries(field, entries))
                .map(Some);
        }
        "string" | "secret" | "path" | "endpoint" => match value {
            Value::String(text) if field.required && text.trim().is_empty() => {
                Err(texts::enter(field.example.as_deref()))
            }
            Value::String(text) if field.default_port.is_some() => {
                Ok(Some(Value::String(with_port(text, field.default_port))))
            }
            Value::String(_) => Ok(Some(value.clone())),
            Value::Null => Ok(None),
            _ => Err(texts::ENTER_TEXT.to_owned()),
        },
        _ => Ok(Some(value.clone())),
    };
    converted.map_err(one)
}

/// The refusal of what the form calls `field`.
fn refused(field: &str, message: String) -> Vec<FieldError> {
    vec![FieldError {
        field: field.to_owned(),
        message,
    }]
}

/// The address `text` with the port `port` when the user typed none: `192.168.0.10` is the whole
/// answer to where a Modbus device is.
fn with_port(text: &str, port: Option<u16>) -> String {
    let text = text.trim();
    let Some(port) = port else {
        return text.to_owned();
    };
    if let Ok(ip) = text.parse::<IpAddr>() {
        return SocketAddr::new(ip, port).to_string();
    }
    let whole = text.is_empty()
        || text.contains("://")
        || text.starts_with('[') && !text.ends_with(']')
        || !text.starts_with('[') && text.contains(':');
    if whole {
        text.to_owned()
    } else {
        format!("{text}:{port}")
    }
}

/// The items of the list `field`: by the catalog's description of its items when it has one,
/// else by the shape of its default items.
fn list_items(
    protocol: &CatalogProtocol,
    field: &CatalogField,
    items: &[Value],
    values: &Map<String, Value>,
    stored: &[Value],
) -> Result<Vec<Value>, Vec<FieldError>> {
    let whole = |message: String| refused(&field.id, message);
    match field.list.as_ref() {
        Some(words) if !words.item_fields.is_empty() => {
            described_items(protocol, words, &field.id, items, values, stored)
        }
        Some(words) if words.item_type.is_some() => items
            .iter()
            .map(|item| unsigned(item).map_err(whole))
            .collect(),
        _ => {
            let shape = item_shape(field);
            items
                .iter()
                .map(|item| coerce_item(&shape, item).map_err(|why| whole(why.to_owned())))
                .collect()
        }
    }
}

/// The `items` of the list `field`, whose items `words` describes, each as [`described_item`] converts it, and one
/// that is `stored` already as it is there.
fn described_items(
    protocol: &CatalogProtocol,
    words: &ListTexts,
    field: &str,
    items: &[Value],
    values: &Map<String, Value>,
    stored: &[Value],
) -> Result<Vec<Value>, Vec<FieldError>> {
    let is_on = |id: &str| switched_on(protocol, values, id);
    let mut converted = Vec::with_capacity(items.len());
    let mut errors = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if let Some(same) = stored.iter().find(|stored| holds_the_same(item, stored)) {
            converted.push(same.clone());
            continue;
        }
        match described_item(words, item, &format!("{field}[{index}]"), &is_on) {
            Ok(item) => converted.push(item),
            Err(refused) => errors.extend(refused),
        }
    }
    if errors.is_empty() {
        Ok(converted)
    } else {
        Err(errors)
    }
}

/// Whether the submitted `item` is the `stored` one: the form sends an empty text for what is not set, and a number
/// as the user sees it.
fn holds_the_same(item: &Value, stored: &Value) -> bool {
    let set = |item: &Value| -> Option<BTreeMap<String, String>> {
        let given = item.as_object()?.iter();
        let texts = given.map(|(key, value)| (key.clone(), value_text(value).trim().to_owned()));
        Some(texts.filter(|(_, text)| !text.is_empty()).collect())
    };
    set(item).is_some_and(|given| set(stored) == Some(given))
}

/// Whether the boolean field `id` of the submitted form is on, or else its default.
fn switched_on(protocol: &CatalogProtocol, values: &Map<String, Value>, id: &str) -> bool {
    values
        .get(id)
        .or_else(|| protocol.field(id).map(|field| &field.default))
        .is_some_and(|value| on_off(value) == Ok(Value::Bool(true)))
}

/// The item `path` of a list of objects that the catalog describes: each described property converted
/// to its type, one that does not apply and an empty one left out unless it is required, and of each
/// group exactly one set, unless the group's field is on. Any other property keeps its value.
fn described_item(
    words: &ListTexts,
    item: &Value,
    path: &str,
    switched_on: &dyn Fn(&str) -> bool,
) -> Result<Value, Vec<FieldError>> {
    let Value::Object(given) = item else {
        return Err(refused(path, texts::ENTER_JSON_OBJECT.to_owned()));
    };
    let mut converted = given.clone();
    let mut errors = Vec::new();
    let mut refuse = |id: &str, message: String| {
        errors.push(FieldError {
            field: format!("{path}.{id}"),
            message,
        });
    };
    for property in &words.item_fields {
        let value = given.get(&property.id).filter(|_| applies(property, given));
        match value.map_or(Ok(None), |value| described_value(property, value)) {
            Ok(Some(value)) => {
                converted.insert(property.id.clone(), value);
            }
            Ok(None) if property.required && applies(property, given) => {
                refuse(&property.id, texts::item_required(&property.label));
            }
            Ok(None) => {
                converted.remove(&property.id);
            }
            Err(message) => refuse(&property.id, message),
        }
    }
    for group in &words.item_one_of {
        let set = group
            .fields
            .iter()
            .filter(|id| converted.contains_key(id.as_str()))
            .count();
        let labels: Vec<&str> = group
            .fields
            .iter()
            .map(|id| {
                words
                    .item_fields
                    .iter()
                    .find(|property| property.id == *id)
                    .map_or(id.as_str(), |property| property.label.as_str())
            })
            .collect();
        // The one that the item shows says it.
        let shown = group.fields.iter().find(|id| given.contains_key(*id));
        let shown = shown.or(group.fields.first()).map_or("", String::as_str);
        match set {
            1 => {}
            0 if group.unless.as_deref().is_some_and(switched_on) => {}
            0 => refuse(shown, texts::one_of_missing(&labels)),
            _ => refuse(shown, texts::one_of_both(&labels)),
        }
    }
    if errors.is_empty() {
        Ok(Value::Object(converted))
    } else {
        Err(errors)
    }
}

/// Whether an item with the properties `given` has `property`: one that depends on a choice has it only
/// for some of its values.
fn applies(property: &ItemField, given: &Map<String, Value>) -> bool {
    property.visible_when.as_ref().is_none_or(|rule| {
        let chosen = given.get(&rule.field).map(value_text);
        rule.equals
            .iter()
            .any(|value| Some(value) == chosen.as_ref())
    })
}

/// A described property's value converted to its type: `None` when it is empty, an `enum` only
/// as one of its options, a number also as the hexadecimal text `0x181`, which identifiers are written
/// in, and a number or a text as the number that it is or else as the text.
fn described_value(property: &ItemField, value: &Value) -> Result<Option<Value>, String> {
    let text = value.as_str().map(str::trim);
    if value.is_null() || text == Some("") {
        return Ok(None);
    }
    match (property.field_type.as_str(), text) {
        ("number", Some(text)) => text
            .strip_prefix("0x")
            .or_else(|| text.strip_prefix("0X"))
            .map_or_else(
                || text.parse().ok(),
                |digits| i64::from_str_radix(digits, 16).ok(),
            )
            .map(|number| Some(Value::from(number)))
            .ok_or_else(|| texts::item_number(&property.label)),
        ("number", None) => value
            .as_i64()
            .map(|number| Some(Value::from(number)))
            .ok_or_else(|| texts::item_number(&property.label)),
        ("boolean", _) => on_off(value)
            .map(Some)
            .map_err(|_| texts::item_choice(&property.label)),
        ("enum", Some(text)) if property.options.iter().any(|option| option == text) => {
            Ok(Some(Value::String(text.to_owned())))
        }
        ("enum", _) => Err(texts::item_choice(&property.label)),
        // The line of a pin: a computer numbers it, and a chip gives it a name.
        ("number_or_text", Some(text)) => Ok(Some(
            text.parse::<i64>()
                .map_or_else(|_| Value::from(text), Value::from),
        )),
        ("number_or_text", None) if value.is_i64() => Ok(Some(value.clone())),
        (_, Some(_)) => Ok(Some(value.clone())),
        (_, None) => Err(texts::item_text(&property.label)),
    }
}

/// An item of a list of numbers that the catalog describes: a whole number of 0 or more.
fn unsigned(value: &Value) -> Result<Value, String> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
    .map(Value::from)
    .ok_or_else(|| texts::ENTER_UNSIGNED.to_owned())
}

/// A JSON value, or the JSON text that a text box holds; `empty` for an empty text box.
fn parsed(value: &Value, empty: Value) -> Option<Value> {
    match value {
        Value::String(text) if text.trim().is_empty() => Some(empty),
        Value::String(text) => serde_json::from_str(text).ok(),
        other => Some(other.clone()),
    }
}

fn whole_number(value: &Value) -> Result<Value, &'static str> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    }
    .map(Value::from)
    .ok_or(texts::ENTER_WHOLE_NUMBER)
}

fn on_off(value: &Value) -> Result<Value, &'static str> {
    match value {
        Value::Bool(_) => Ok(value.clone()),
        Value::String(text) if text.trim() == "true" => Ok(Value::Bool(true)),
        Value::String(text) if text.trim() == "false" => Ok(Value::Bool(false)),
        _ => Err(texts::CHOOSE_LISTED_VALUE),
    }
}

/// The shape a list's items are converted to: its default items, whose objects' properties are
/// merged, and else its template.
fn item_shape(field: &CatalogField) -> Value {
    let defaults = field
        .default
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let template = field.list.as_ref().map(|list| &list.item_template);
    let mut shape = Value::Null;
    for item in defaults.iter().chain(template) {
        if shape.is_null() {
            shape = item.clone();
        } else if let (Value::Object(merged), Value::Object(more)) = (&mut shape, item) {
            for (key, value) in more {
                merged.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
    }
    shape
}

/// `item` converted to `shape`: a number or an on/off value of the shape is converted, and so is
/// such a property of an object; anything else keeps its value.
fn coerce_item(shape: &Value, item: &Value) -> Result<Value, &'static str> {
    match shape {
        Value::Number(_) => whole_number(item),
        Value::Bool(_) => on_off(item),
        Value::Object(properties) => {
            let Value::Object(values) = item else {
                return Err(texts::ENTER_JSON_OBJECT);
            };
            values
                .iter()
                .map(|(key, value)| {
                    let converted = match properties.get(key) {
                        Some(property @ (Value::Number(_) | Value::Bool(_))) => {
                            coerce_item(property, value)?
                        }
                        _ => value.clone(),
                    };
                    Ok((key.clone(), converted))
                })
                .collect::<Result<Map<_, _>, _>>()
                .map(Value::Object)
        }
        _ => Ok(item.clone()),
    }
}
