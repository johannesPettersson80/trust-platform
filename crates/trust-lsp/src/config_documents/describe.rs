//! The hover text of a key in a configuration document: what the file's JSON Schema says about the
//! section or setting that the key names (specification 25 §12.2).

use serde_json::Value;

/// The most `$ref` and optional-value steps followed from one schema to the one it stands for.
const MAX_STEPS: usize = 16;

/// The hover of the key `path` in a file whose settings `root` describes, as Markdown: the key's
/// full name, the kind of value it takes, whether the file must give it, and its description.
/// `None` where the file accepts no such key, also for a name that the user chooses, such as a
/// topic in a table of names; a setting below such a name is named with it.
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
    let kind = Kind::of(root, property)?;
    let mut hover = format!(
        "**`{name}`** · {} · {}",
        kind.singular(),
        if required { "required" } else { "optional" }
    );
    if let Some(description) = property.get("description").and_then(Value::as_str) {
        hover.push_str("\n\n");
        hover.push_str(description);
    }
    Some(hover)
}

/// The full name of the key `path` below `parent` in the table that `root` describes, the schema
/// of the setting that it names, and whether its table must give it.
fn walk<'s>(root: &'s Value, path: &[String], parent: &str) -> Option<(String, &'s Value, bool)> {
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
            None => return None,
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
fn is_required(section: &Value, part: &str) -> bool {
    section
        .get("required")
        .and_then(Value::as_array)
        .is_some_and(|names| names.iter().any(|name| name.as_str() == Some(part)))
}

/// The table that `schema` stands for, as `resolved` reads it; for a value that is a table or of
/// another kind, such as a package in `[dependencies]` of `trust-lsp.toml`, a table or the text of
/// a folder, the table.
fn table_of<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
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
enum Kind {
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
    fn of(root: &Value, schema: &Value) -> Option<Self> {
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

    fn singular(&self) -> String {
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
fn resolved<'s>(root: &'s Value, mut schema: &'s Value) -> &'s Value {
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
fn has_type(schema: &Value, name: &str) -> bool {
    match schema.get("type") {
        Some(Value::String(only)) => only == name,
        Some(Value::Array(types)) => types.iter().any(|kind| kind.as_str() == Some(name)),
        _ => false,
    }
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
