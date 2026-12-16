//! The hover text of a key in a configuration document: what the file's JSON Schema says about the
//! section or setting that the key names (specification 25 §12.2). Every hover has one layout: the
//! key's name, kind and whether the file must give it; its description; its values when it takes
//! one of fixed choices; the settings of a section, each with its kind and first sentence; and the
//! default on a line of its own.

use serde_json::Value;

use super::hover_text::{first_sentence, split_default};

/// The most `$ref` and optional-value steps followed from one schema to the one it stands for.
const MAX_STEPS: usize = 16;

/// The hover of the key `path` in a file whose settings `root` describes, as Markdown. `None` where
/// the file accepts no such key, also for a name that the user chooses whose value is not a table,
/// such as a binding's variable; a setting below such a name is named with it, and a name whose
/// value is a table, such as a task's in a heading, is described by the settings of its table.
pub(super) fn describe(root: &Value, path: &[String]) -> Option<String> {
    describe_below(root, path, "")
}

/// The full name of the key `path` in a file whose settings `root` describes, as its hover names
/// it, such as `io.drivers[].params`. `None` where the file accepts no such key.
pub(super) fn full_name(root: &Value, path: &[String]) -> Option<String> {
    walk(root, path, "").map(|(name, ..)| name)
}

/// The hover of the key `path` in a table that `root` describes and whose full name is `parent`,
/// such as a driver's setting in `io.drivers[].params`, which the driver describes; `parent` is
/// empty for the file itself.
pub(super) fn describe_below(root: &Value, path: &[String], parent: &str) -> Option<String> {
    let (name, property, required) = walk(root, path, parent)?;
    hover(root, &name, property, required, None)
}

/// The hover of the section `path` of a file whose settings `root` describes, whose own settings
/// `settings` describes in place of the file: a driver's `params` in `io.toml`, whose settings
/// the driver that its entry names describes.
pub(super) fn describe_with_settings(
    root: &Value,
    path: &[String],
    settings: &Value,
) -> Option<String> {
    let (name, property, required) = walk(root, path, "")?;
    hover(root, &name, property, required, Some(settings))
}

/// The hover of `property`, the schema of the key named `name`, in which `root` resolves the
/// definitions; `settings`, when given, describes the section's settings in place of `property`.
fn hover(
    root: &Value,
    name: &str,
    property: &Value,
    required: bool,
    settings: Option<&Value>,
) -> Option<String> {
    let kind = Kind::of(root, property)?;
    let mut hover = format!(
        "**`{name}`** · {} · {}",
        kind.singular(),
        if required { "required" } else { "optional" }
    );
    let (text, default) = split_default(description(property));
    if !text.is_empty() {
        hover.push_str("\n\n");
        hover.push_str(&text);
    }
    let (label, choices) = values_of(root, property);
    if !choices.is_empty() {
        hover.push_str(&format!("\n\n**{label}**"));
        for choice in &choices {
            hover.push_str(&format!("\n- **`{}`**", choice.value));
            if let Some(meaning) = &choice.meaning {
                hover.push_str(": ");
                hover.push_str(meaning);
            }
        }
    }
    let list = match settings {
        Some(settings) => settings_list("Settings", settings, table_of(settings, settings)),
        None => section_settings(root, property),
    };
    if let Some(list) = list {
        hover.push_str("\n\n");
        hover.push_str(&list);
    }
    if let Some(default) = default {
        hover.push_str("\n\n**Default:** ");
        hover.push_str(&default_text(&default, &choices));
    }
    Some(hover)
}

/// The description that `schema` gives, or nothing.
pub(super) fn description(schema: &Value) -> &str {
    schema
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// A value of a setting of fixed choices and what it means.
pub(super) struct Choice {
    /// The value as TOML writes it: a text in quotes, a number or `true` or `false` as it is.
    pub(super) value: String,
    /// For a text, the text itself, as a description names it in a code span.
    pub(super) text: Option<String>,
    /// What the value means, when the schema says it.
    pub(super) meaning: Option<String>,
}

impl Choice {
    fn new(value: &Value, meaning: Option<&str>) -> Option<Self> {
        let (written, text) = match value {
            Value::String(text) => (serde_json::to_string(text).ok()?, Some(text.clone())),
            Value::Number(number) => (number.to_string(), None),
            Value::Bool(flag) => (flag.to_string(), None),
            _ => return None,
        };
        Some(Self {
            value: written,
            text,
            meaning: meaning.map(str::to_owned),
        })
    }
}

/// The values that the hover of `property` lists, under their heading: its own, or else the values
/// of each entry of a table of names, such as a diagnostic's severity in
/// `[diagnostics.severity_overrides]` of `trust-lsp.toml`.
fn values_of(root: &Value, property: &Value) -> (&'static str, Vec<Choice>) {
    let own = choices(root, property);
    if !own.is_empty() {
        return ("Values", own);
    }
    let entry = resolved(root, property)
        .get("additionalProperties")
        .filter(|values| values.is_object());
    match entry {
        Some(entry) => ("Values of each entry", choices(root, entry)),
        None => ("Values", Vec::new()),
    }
}

/// The values of a setting of fixed choices, each with what it means: the `const` of each branch
/// of its `oneOf` or `anyOf`, besides the null of an optional setting, when every branch has one;
/// or else its `enum`. Nothing for a setting that takes other values too.
pub(super) fn choices(root: &Value, property: &Value) -> Vec<Choice> {
    for schema in [property, resolved(root, property)] {
        for keyword in ["oneOf", "anyOf"] {
            let Some(branches) = schema.get(keyword).and_then(Value::as_array) else {
                continue;
            };
            let found: Option<Vec<Choice>> = branches
                .iter()
                .map(|branch| resolved(root, branch))
                .filter(|branch| branch.get("const").is_some() || !has_type(branch, "null"))
                .map(|branch| {
                    Choice::new(
                        branch.get("const")?,
                        branch.get("description").and_then(Value::as_str),
                    )
                })
                .collect();
            if let Some(found) = found.filter(|found| !found.is_empty()) {
                return found;
            }
        }
        if let Some(values) = schema.get("enum").and_then(Value::as_array) {
            return values
                .iter()
                .filter_map(|value| Choice::new(value, None))
                .collect();
        }
    }
    Vec::new()
}

/// The values of `choices` as a reader says them: `"a"`, `"b"` or `"c"`.
pub(super) fn either(choices: &[Choice]) -> String {
    let values: Vec<String> = choices
        .iter()
        .map(|choice| format!("`{}`", choice.value))
        .collect();
    match values.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => values.concat(),
    }
}

/// The default as the hover shows it. A default that is one value in a code span is that value as
/// TOML writes it, in quotes for one of the setting's texts; any other default is shown as its
/// description says it.
pub(super) fn default_text(default: &str, choices: &[Choice]) -> String {
    let value = default
        .strip_suffix('.')
        .unwrap_or(default)
        .strip_prefix('`')
        .and_then(|rest| rest.strip_suffix('`'))
        .filter(|value| !value.contains('`'));
    match value {
        Some(value) => match choices
            .iter()
            .find(|choice| choice.text.as_deref() == Some(value))
        {
            Some(choice) => format!("`{}`", choice.value),
            None => format!("`{value}`"),
        },
        None => default.to_owned(),
    }
}

/// The list of the settings of the section that `property` describes: its own settings, or for a
/// list of sections or a table of names, the settings of each entry. `None` for a key that is not
/// a section, and for a section whose settings the file leaves open.
fn section_settings(root: &Value, property: &Value) -> Option<String> {
    let schema = resolved(root, property);
    let entry = if has_type(schema, "array") {
        schema.get("items")
    } else if table_of(root, schema).get("properties").is_none() {
        schema
            .get("additionalProperties")
            .filter(|values| values.is_object())
    } else {
        None
    };
    match entry {
        Some(entry) => settings_list("Settings of each entry", root, table_of(root, entry)),
        None => settings_list("Settings", root, table_of(root, schema)),
    }
}

/// The list headed `label` of the settings of the table that `table` describes, in which `root`
/// resolves the definitions: each setting's name, its kind, whether the table must give it, its
/// values or the first sentence of its description, and its default. `None` for a table without
/// settings.
fn settings_list(label: &str, root: &Value, table: &Value) -> Option<String> {
    let properties = table
        .get("properties")?
        .as_object()
        .filter(|properties| !properties.is_empty())?;
    let mut list = format!("**{label}**");
    for (key, setting) in properties {
        list.push_str(&format!("\n- **`{key}`**"));
        if let Some(kind) = Kind::of(root, setting) {
            list.push_str(" · ");
            list.push_str(&kind.singular());
        }
        if is_required(table, key) {
            list.push_str(" · required");
        }
        let (text, default) = split_default(description(setting));
        let choices = choices(root, setting);
        let summary = if choices.is_empty() {
            first_sentence(&text).to_owned()
        } else {
            format!("{}.", either(&choices))
        };
        if !summary.is_empty() {
            list.push_str(": ");
            list.push_str(&one_line(&summary));
        }
        if let Some(default) = default {
            let shown = one_line(&default_text(&default, &choices));
            list.push_str(" Default: ");
            list.push_str(&shown);
            if !shown.ends_with('.') {
                list.push('.');
            }
        }
    }
    Some(list)
}

/// `text` on one line, as an entry of a list shows it: its lines joined with a space.
pub(super) fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The full name of the key `path` below `parent` in the table that `root` describes, the schema
/// of the setting that it names, and whether its table must give it.
pub(super) fn walk<'s>(
    root: &'s Value,
    path: &[String],
    parent: &str,
) -> Option<(String, &'s Value, bool)> {
    let mut name = parent.to_owned();
    let mut found = None;
    let mut table = root;
    for (index, part) in path.iter().enumerate() {
        let mut section = table_of(root, table);
        // The entries of a list of sections, `[[resource.tasks]]` or an array of inline tables,
        // are named below the list, as the runtime's own messages name them.
        if found.is_some() && has_type(section, "array") {
            section = table_of(root, section.get("items")?);
            name.push_str("[]");
        }
        let (property, required) = match section.get("properties").and_then(|keys| keys.get(part)) {
            Some(property) => (property, is_required(section, part)),
            // A name that the user chooses, such as a package's in `[dependencies]` of
            // `trust-lsp.toml`, has no description itself, but the settings below it have.
            None if index + 1 < path.len() => (
                section
                    .get("additionalProperties")
                    .filter(|values| values.is_object())?,
                false,
            ),
            // The name itself, such as a task's in `[tasks.Fast]`, is described by the settings of
            // its table, and a name whose value is one of fixed choices, such as a diagnostic's
            // code in `[diagnostics.severity_overrides]`, by its values; a name whose value is
            // neither, such as a binding's variable, has no description.
            None => {
                let values = section
                    .get("additionalProperties")
                    .filter(|values| values.is_object())?;
                if table_of(root, values).get("properties").is_none()
                    && choices(root, values).is_empty()
                {
                    return None;
                }
                (values, false)
            }
        };
        if !name.is_empty() {
            name.push('.');
        }
        name.push_str(part);
        found = Some((property, required));
        table = property;
    }
    let (property, required) = found?;
    Some((name, property, required))
}

/// Whether the table that `section` describes must give the key `part`.
pub(super) fn is_required(section: &Value, part: &str) -> bool {
    section
        .get("required")
        .and_then(Value::as_array)
        .is_some_and(|names| names.iter().any(|name| name.as_str() == Some(part)))
}

/// The table that `schema` stands for, as `resolved` reads it; for a value that is a table or of
/// another kind, such as a package in `[dependencies]` of `trust-lsp.toml`, a table or the text of
/// a folder, the table.
pub(super) fn table_of<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
    let schema = resolved(root, schema);
    if schema.get("properties").is_some() {
        return schema;
    }
    schema
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|branches| {
            branches
                .iter()
                .map(|branch| resolved(root, branch))
                .find(|branch| branch.get("properties").is_some())
        })
        .unwrap_or(schema)
}

/// The kind of value that a setting takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    WholeNumber,
    Number,
    Boolean,
    Section,
    List(Box<Kind>),
    /// A table whose keys the user names, such as the mesh's `subscribe`, with values of a kind.
    Names(Box<Kind>),
    /// A value of one of several kinds, such as the seed of `simulation.toml`, a whole number or
    /// the text `"random"`.
    Either(Vec<Kind>),
}

impl Kind {
    pub(super) fn of(root: &Value, schema: &Value) -> Option<Self> {
        let schema = resolved(root, schema);
        let kind = if has_type(schema, "string") {
            Self::Text
        } else if has_type(schema, "integer") {
            Self::WholeNumber
        } else if has_type(schema, "number") {
            Self::Number
        } else if has_type(schema, "boolean") {
            Self::Boolean
        } else if has_type(schema, "array") {
            Self::List(Box::new(Self::of(root, schema.get("items")?)?))
        } else if schema.get("properties").is_some() {
            Self::Section
        } else if let Some(values) = schema
            .get("additionalProperties")
            .filter(|values| values.is_object())
        {
            Self::Names(Box::new(Self::of(root, values)?))
        } else if has_type(schema, "object") {
            // A table whose keys the file's schema leaves open, such as a driver's `params` in
            // `io.toml`, whose settings depend on the driver.
            Self::Section
        } else if let Some(kind) = Self::of_choices(root, schema) {
            kind
        } else {
            // `resolved` stops at a choice of more than one kind besides the null of an optional
            // setting.
            let branches = schema.get("anyOf").and_then(Value::as_array)?;
            let kinds = branches
                .iter()
                .filter(|branch| !has_type(branch, "null"))
                .map(|branch| Self::of(root, branch))
                .collect::<Option<Vec<_>>>()?;
            if kinds.is_empty() {
                return None;
            }
            Self::Either(kinds)
        };
        Some(kind)
    }

    /// The kind of the values of a setting of fixed choices whose schema gives no type of its own,
    /// such as an enumeration's: the kind that all of its values share.
    fn of_choices(root: &Value, schema: &Value) -> Option<Self> {
        let choices = choices(root, schema);
        let first = choices.first()?;
        let kind = if first.text.is_some() {
            Self::Text
        } else if matches!(first.value.as_str(), "true" | "false") {
            Self::Boolean
        } else if first.value.parse::<i64>().is_ok() {
            Self::WholeNumber
        } else {
            Self::Number
        };
        choices
            .iter()
            .all(|choice| choice.text.is_some() == (kind == Self::Text))
            .then_some(kind)
    }

    pub(super) fn singular(&self) -> String {
        match self {
            Self::Text => "text".into(),
            Self::WholeNumber => "whole number".into(),
            Self::Number => "number".into(),
            Self::Boolean => "`true` or `false`".into(),
            Self::Section => "section".into(),
            Self::List(item) => format!("list of {}", item.plural()),
            Self::Names(value) => format!("table of names and {}", value.plural()),
            Self::Either(kinds) => kinds
                .iter()
                .map(Self::singular)
                .collect::<Vec<_>>()
                .join(" or "),
        }
    }

    fn plural(&self) -> String {
        match self {
            Self::Text => "texts".into(),
            Self::WholeNumber => "whole numbers".into(),
            Self::Number => "numbers".into(),
            Self::Boolean => "`true` or `false` values".into(),
            Self::Section => "sections".into(),
            Self::List(item) => format!("lists of {}", item.plural()),
            Self::Names(value) => format!("tables of names and {}", value.plural()),
            Self::Either(kinds) => kinds
                .iter()
                .map(Self::plural)
                .collect::<Vec<_>>()
                .join(" or "),
        }
    }
}

/// The schema that `schema` stands for: the definition that its `$ref` names, or the one branch of
/// its `anyOf` that is not null, which is how an optional setting reads.
pub(super) fn resolved<'s>(root: &'s Value, mut schema: &'s Value) -> &'s Value {
    for _ in 0..MAX_STEPS {
        let next = if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            reference
                .strip_prefix("#/$defs/")
                .and_then(|name| root.get("$defs")?.get(name))
        } else if let Some(branches) = schema.get("anyOf").and_then(Value::as_array) {
            let mut others = branches.iter().filter(|branch| !has_type(branch, "null"));
            match (others.next(), others.next()) {
                (Some(only), None) => Some(only),
                _ => None,
            }
        } else {
            None
        };
        match next {
            Some(next) => schema = next,
            None => break,
        }
    }
    schema
}

/// Whether `schema` allows values of the JSON type `name`, alone or beside others, such as the
/// `null` of an optional setting.
pub(super) fn has_type(schema: &Value, name: &str) -> bool {
    match schema.get("type") {
        Some(Value::String(only)) => only == name,
        Some(Value::Array(types)) => types.iter().any(|kind| kind.as_str() == Some(name)),
        _ => false,
    }
}

/// `hover` as its reader sees it, for the tests of the hovers: each paragraph with its line breaks
/// read as spaces, as Markdown shows them, but each entry of a list, and the list's heading, on a
/// line of its own, as Markdown shows a list.
#[cfg(test)]
fn as_read(hover: &str) -> Vec<String> {
    hover
        .split("\n\n")
        .flat_map(|paragraph| {
            if paragraph.contains("\n- ") {
                paragraph.lines().map(str::to_owned).collect()
            } else {
                vec![paragraph.split('\n').collect::<Vec<_>>().join(" ")]
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "describe_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "describe_io_tests.rs"]
mod io_tests;

#[cfg(test)]
#[path = "describe_simulation_tests.rs"]
mod simulation_tests;

#[cfg(test)]
#[path = "describe_ads_tests.rs"]
mod ads_tests;

#[cfg(test)]
#[path = "describe_opcua_client_tests.rs"]
mod opcua_client_tests;

#[cfg(test)]
#[path = "describe_trust_lsp_tests.rs"]
mod trust_lsp_tests;

#[cfg(test)]
#[path = "describe_layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "describe_values_tests.rs"]
mod values_tests;
