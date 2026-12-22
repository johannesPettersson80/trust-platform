//! Every setting that a file can hold, from the schema of the file's own reader, which hover and
//! completion use too, and the change of exactly one of them.
use super::super::describe::{self, Kind};
use serde_json::{json, Map, Value};
use std::sync::LazyLock;
use trust_devices::words;

/// Simulated and loopback parameters are described by comm.schema. Physical
/// drivers also describe their mappings in the configuration reader.
pub(super) fn driver_schema(name: &str) -> Option<Value> {
    static CATALOG: LazyLock<Option<Value>> =
        LazyLock::new(|| trust_runtime::control::offline_comm_schema_json(None).ok());
    if let Some(schema) = trust_runtime::config::io_driver_settings_schema(name) {
        return Some(schema);
    }
    let protocol = CATALOG
        .as_ref()?
        .get("protocols")?
        .as_array()?
        .iter()
        .find(|protocol| protocol["id"] == name && protocol["config_home"] == "io.toml")?;
    let mut props = Map::new();
    for field in protocol["fields"].as_array()? {
        let ty = match field["type"].as_str()? {
            "number" => "integer",
            "boolean" => "boolean",
            "enum" | "string" => "string",
            _ => return None,
        };
        let mut prop = json!({"type":ty, "default":field["default"], "description":field["help"]});
        if let Some(choices) = field.get("options") {
            prop["enum"] = choices.clone();
        }
        props.insert(field["id"].as_str()?.to_owned(), prop);
    }
    Some(json!({"type":"object", "properties":props}))
}

/// One setting of a file.
#[derive(Clone)]
pub(super) struct Field {
    /// Its path as JSON text, which a change names.
    pub(super) id: String,
    /// Its path in the file.
    pub(super) path: Vec<String>,
    /// Its path with dots, as the file's documentation writes it.
    pub(super) key: String,
    /// The name that the user or the file gave it, where the key is not a word of truST.
    pub(super) named: String,
    /// `text`, `number`, `boolean`, `choice`, `secret`, `list`, `map` or `entry`.
    pub(super) kind: &'static str,
    /// The values it can have, when they are fixed.
    pub(super) choices: Vec<Choice>,
    /// What the reader's documentation says.
    pub(super) help: String,
    /// What a table of names asks for.
    pub(super) placeholder: String,
    /// What applies while the file does not say it.
    pub(super) default: Option<String>,
    /// Whether it is one of the few that most users set.
    pub(super) essential: bool,
    /// Whether the reader needs it.
    pub(super) required: bool,
    /// Whether it can be taken out.
    pub(super) removable: bool,
    /// Whether the file has it.
    pub(super) present: bool,
    /// Its value as text; empty for a credential.
    pub(super) value: String,
    ty: Option<Kind>,
    element: Option<Kind>,
}

/// One of the values of a setting of fixed choices, with what it means.
#[derive(Clone)]
pub(super) struct Choice {
    pub(super) value: String,
    pub(super) help: String,
}

fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        _ => String::new(),
    }
}

fn secret(name: &str) -> bool {
    if trust_runtime::security::is_secret_param_key(name) {
        return true;
    }
    let name = name.to_ascii_lowercase();
    [
        "password",
        "passwd",
        "token",
        "secret",
        "private_key",
        "api_key",
        "credential",
        "signing_key",
        "access_key",
        "connection_string",
    ]
    .iter()
    .any(|key| name.contains(key))
}

/// The credentials in `value`, by the names of their keys.
pub(super) fn credentials(value: &Value, named: bool, found: &mut Vec<String>) {
    match value {
        Value::String(text) if named => found.push(text.clone()),
        Value::Array(items) => items
            .iter()
            .for_each(|item| credentials(item, named, found)),
        Value::Object(table) => table.iter().for_each(|(key, item)| {
            credentials(item, named || secret(key), found);
        }),
        _ => {}
    }
}

fn empty(ty: Option<&Kind>) -> Value {
    match ty {
        Some(Kind::List(_)) => Value::Array(Vec::new()),
        Some(Kind::Section | Kind::Names(_)) => Value::Object(Default::default()),
        Some(Kind::Either(types)) if types.contains(&Kind::Section) => json!({}),
        Some(Kind::WholeNumber | Kind::Number) => Value::from(0),
        Some(Kind::Boolean) => Value::Bool(false),
        _ => Value::from(""),
    }
}

fn converted(ty: Option<&Kind>, input: &str) -> Result<Value, String> {
    match ty {
        Some(Kind::Boolean) => match input {
            "true" => Ok(true.into()),
            "false" => Ok(false.into()),
            _ => Err("Choose Yes or No.".into()),
        },
        Some(Kind::WholeNumber) => input
            .trim()
            .parse::<i64>()
            .map(Value::from)
            .map_err(|_| "Enter a whole number.".into()),
        Some(Kind::Number) => input
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(Value::from)
            .ok_or_else(|| "Enter a finite number.".into()),
        Some(Kind::Either(types)) => types
            .iter()
            .filter(|ty| **ty != Kind::Text)
            .chain(types.iter().filter(|ty| **ty == Kind::Text))
            .find_map(|ty| converted(Some(ty), input).ok())
            .ok_or_else(|| "Choose a supported value.".into()),
        Some(Kind::List(_) | Kind::Section | Kind::Names(_)) => {
            Err("Choose a setting in this group.".into())
        }
        _ => Ok(Value::from(input)),
    }
}

impl Field {
    pub(super) fn selects_driver(&self) -> bool {
        self.key == "io.driver"
            || (self.key.starts_with("io.drivers.")
                && (self.key.ends_with(".name") || self.key.ends_with(".driver")))
    }

    /// Readers may report a relative path such as input_points[0].address.
    /// A property name in the middle of a different path is not a match.
    pub(super) fn named_in(&self, message: &str) -> bool {
        words::naming(message, &self.key).is_some()
    }

    pub fn edit(&self, root: &mut Value, op: &str, input: &str) -> Result<(), String> {
        let path: Vec<String> =
            serde_json::from_str(&self.id).map_err(|_| "Select the setting again.")?;
        let (key, parents) = path.split_last().ok_or("Select a setting.")?;
        let mut parent = root;
        for name in parents {
            parent = member(parent, name)?;
        }
        match op {
            "remove" if self.removable => match parent {
                Value::Object(table) => {
                    table.remove(key);
                }
                Value::Array(items) => {
                    items.remove(index(items, key)?);
                }
                _ => return Err("Select the item again.".into()),
            },
            "add" if self.kind == "list" => {
                let item = member(parent, key)?;
                if item.is_null() {
                    *item = Value::Array(Vec::new());
                }
                item.as_array_mut()
                    .ok_or("Expected a list.")?
                    .push(empty(self.element.as_ref()));
            }
            "add" if self.kind == "map" => {
                let item = member(parent, key)?;
                if item.is_null() {
                    *item = Value::Object(Default::default());
                }
                let map = item.as_object_mut().ok_or("Expected named settings.")?;
                let name = input.trim();
                if name.is_empty() || map.contains_key(name) {
                    return Err("Enter a new, unique name.".into());
                }
                map.insert(name.into(), empty(self.element.as_ref()));
            }
            "set" if !matches!(self.kind, "entry" | "list" | "map") => {
                if !self.choices.is_empty()
                    && !self.choices.iter().any(|option| option.value == input)
                {
                    return Err("Choose one of the listed values.".into());
                }
                // An emptied field says that nothing is set. An entry of a list and a name that the
                // user gave stay until they are removed.
                if let (true, false, Value::Object(table)) = (
                    input.trim().is_empty() && self.named.is_empty(),
                    self.required,
                    &mut *parent,
                ) {
                    table.remove(key);
                    return Ok(());
                }
                *member(parent, key)? = converted(self.ty.as_ref(), input)?;
            }
            _ => return Err("This action isn't available for this setting.".into()),
        }
        Ok(())
    }
}

fn member<'a>(parent: &'a mut Value, key: &str) -> Result<&'a mut Value, String> {
    if let Value::Array(items) = parent {
        let n = index(items, key)?;
        return Ok(&mut items[n]);
    }
    if parent.is_null() {
        *parent = Value::Object(Default::default());
    }
    Ok(parent
        .as_object_mut()
        .ok_or("Expected a section.")?
        .entry(key)
        .or_insert(Value::Null))
}

fn index(items: &[Value], key: &str) -> Result<usize, String> {
    key.parse::<usize>()
        .ok()
        .filter(|n| *n < items.len())
        .ok_or_else(|| "Select the item again.".into())
}

pub(super) fn fields(schema: &Value, values: &Value) -> Vec<Field> {
    let mut out = Vec::new();
    walk(
        schema,
        schema,
        values,
        &mut Vec::new(),
        false,
        false,
        &mut out,
    );
    out
}

fn walk(
    root: &Value,
    property: &Value,
    current: &Value,
    path: &mut Vec<String>,
    required: bool,
    entry: bool,
    out: &mut Vec<Field>,
) {
    if path.len() > 32 {
        return;
    }
    let schema = describe::resolved(root, property);
    let name = path.last().map(String::as_str).unwrap_or_default();
    let mut ty = Kind::of(root, schema);
    let table = describe::table_of(root, schema);
    let properties = table.get("properties").and_then(Value::as_object);
    let list = schema.get("items").or_else(|| {
        schema
            .get("anyOf")?
            .as_array()?
            .iter()
            .find_map(|s| describe::resolved(root, s).get("items"))
    });
    let map = table
        .get("additionalProperties")
        .filter(|item| item.is_object());
    // Keep an existing shorthand path editable as text. New named entries
    // start with the full table so every member can be edited directly.
    let shorthand = current.is_string()
        && matches!(&ty, Some(Kind::Either(types)) if types.contains(&Kind::Text));
    let group = !shorthand
        && (properties.is_some()
            || current.is_object()
            || map.is_some()
            || ty == Some(Kind::Section));
    if ty.is_none() {
        ty = match current {
            Value::Bool(_) => Some(Kind::Boolean),
            Value::Number(n) if n.is_i64() => Some(Kind::WholeNumber),
            Value::Number(_) => Some(Kind::Number),
            _ => None,
        };
    }
    if !path.is_empty() && (entry || !group || map.is_some()) {
        let choices: Vec<Choice> = describe::choices(root, property)
            .into_iter()
            .map(|choice| Choice {
                value: choice.text.unwrap_or(choice.value),
                help: choice.meaning.unwrap_or_default(),
            })
            .collect();
        let is_secret = path.iter().any(|name| secret(name)) || name == "username";
        let kind = if list.is_some() || current.is_array() {
            "list"
        } else if map.is_some() {
            "map"
        } else if group {
            "entry"
        } else if is_secret {
            "secret"
        } else if ty == Some(Kind::Boolean) {
            "boolean"
        } else if !choices.is_empty() {
            "choice"
        } else if matches!(ty, Some(Kind::WholeNumber | Kind::Number)) {
            "number"
        } else {
            "text"
        };
        let present = !current.is_null();
        let driver = path.len() == 4 && path[0] == "io" && path[1] == "drivers";
        // A key that the user chose, such as a signal's name, is shown as it is written.
        let named = if entry && name.parse::<usize>().is_err() {
            name.to_owned()
        } else if driver && matches!(name, "driver" | "name") {
            "Driver".to_owned()
        } else if path.len() == 2 && path[0] == "size" {
            if name == "0" { "Width" } else { "Height" }.to_owned()
        } else {
            String::new()
        };
        let help = describe::description(property);
        let help = if help.is_empty() {
            describe::description(schema)
        } else {
            help
        };
        let placeholder = match (kind, name) {
            ("map", "equipment") => "Instance, such as Main.P101",
            ("map", "signals") => "Signal, such as RunCommand",
            ("map", "dependencies") => "Library name",
            ("map", _) => "Name",
            _ => "",
        }
        .to_owned();
        let default = if driver && name == "enabled" {
            Some("true".to_owned())
        } else {
            property
                .get("default")
                .or_else(|| schema.get("default"))
                .map(text)
                .filter(|value| !value.is_empty())
        };
        let essential = matches!(
            name,
            "name"
                | "address"
                | "enabled"
                | "cycle_interval_ms"
                | "endpoint"
                | "listen"
                | "host"
                | "port"
                | "driver"
                | "equipment"
                | "block"
                | "signals"
                | "settings"
                | "dependencies"
                | "drivers"
                | "connections"
                | "input_points"
                | "output_points"
                | "unit_id"
                | "start_page"
                | "theme"
                | "visibility"
                | "auth_token"
                | "ignored"
                | "protocols"
                | "size"
                | "timeout_ms"
                | "broker"
                | "path"
                | "type"
        );
        out.push(Field {
            id: Value::from(path.clone()).to_string(),
            path: path.clone(),
            key: path.join("."),
            named,
            kind,
            choices,
            help: help.to_owned(),
            placeholder,
            default,
            essential,
            required,
            removable: present && (entry || !required),
            present,
            value: if is_secret {
                String::new()
            } else {
                text(current)
            },
            ty,
            element: list.or(map).and_then(|s| Kind::of(root, s)),
        });
    }
    if let Some(items) = current.as_array() {
        for (i, item) in items.iter().enumerate() {
            path.push(i.to_string());
            walk(
                root,
                list.unwrap_or(&Value::Null),
                item,
                path,
                false,
                true,
                out,
            );
            path.pop();
        }
    } else if group {
        if let Some(props) = properties {
            for (key, child) in props {
                // IoSection accepts either spelling. Preserve both on an
                // already conflicting file so the user can repair it.
                if path.len() == 1 && path[0] == "io" && current.get(key).is_none() {
                    let single = current.get("driver").is_some() || current.get("params").is_some();
                    if (key == "drivers" && single)
                        || (matches!(key.as_str(), "driver" | "params")
                            && current.get("drivers").is_some())
                    {
                        continue;
                    }
                }
                // IoDriverSection accepts "driver" as an alias of "name".
                // A form with both creates a duplicate key on the next save.
                let driver_type = path.len() == 3
                    && path[0] == "io"
                    && path[1] == "drivers"
                    && matches!(key.as_str(), "driver" | "name");
                if driver_type && (key == "driver") != current.get("driver").is_some() {
                    continue;
                }
                path.push(key.clone());
                let value = current.get(key).unwrap_or(&Value::Null);
                let driver = if key == "params" && path.first().is_some_and(|s| s == "io") {
                    current
                        .get("name")
                        .or_else(|| current.get("driver"))
                        .and_then(Value::as_str)
                        .and_then(driver_schema)
                } else {
                    None
                };
                let required =
                    driver_type || (describe::is_required(table, key) && current.is_object());
                if let Some(driver) = driver {
                    walk(&driver, &driver, value, path, required, false, out);
                } else {
                    walk(root, child, value, path, required, false, out);
                }
                path.pop();
            }
        }
        if let Some(fields) = current.as_object() {
            for (key, value) in fields {
                if properties.is_some_and(|p| p.contains_key(key)) {
                    continue;
                }
                path.push(key.to_owned());
                walk(
                    root,
                    map.unwrap_or(&Value::Null),
                    value,
                    path,
                    false,
                    true,
                    out,
                );
                path.pop();
            }
        }
    }
}
