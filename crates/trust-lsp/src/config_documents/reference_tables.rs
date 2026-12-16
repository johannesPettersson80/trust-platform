//! The settings tables of the reference pages of `runtime.toml` (specification 25 §12.7): below the
//! heading of each section of the file, a table of the section's settings written from the
//! descriptions that the hover shows, so that the page and the hover cannot disagree. A table
//! stands between two lines that the page does not show; the test of this module keeps the tables
//! and writes them.

use serde_json::Value;

use super::describe::{
    choices, default_text, description, either, has_type, is_required, one_line, resolved,
    table_of, Choice, Kind,
};
use super::hover_text::split_default;

/// What begins the line above a table, which names the sections that the table shows.
const START: &str = "<!-- settings:";
/// What ends the line above a table.
const START_END: &str = "-->";
/// The line below a table.
const END: &str = "<!-- /settings -->";
/// The header of every table.
const HEADER: &str = "| Setting | Kind | Default | Description |\n| --- | --- | --- | --- |\n";

/// Each section of the file that `root` describes, by its full name as its hover names it, with
/// the schema of its table, in the order of their names below each section: every table below the
/// file's own, and the entries of each list of tables, such as `resource.tasks[]`.
pub(super) fn sections(root: &Value) -> Vec<(String, &Value)> {
    let mut found = Vec::new();
    collect(root, table_of(root, root), "", &mut found);
    found
}

fn collect<'s>(
    root: &'s Value,
    table: &'s Value,
    name: &str,
    found: &mut Vec<(String, &'s Value)>,
) {
    let Some(properties) = table.get("properties").and_then(Value::as_object) else {
        return;
    };
    for (key, property) in properties {
        let full = if name.is_empty() {
            key.clone()
        } else {
            format!("{name}.{key}")
        };
        let schema = resolved(root, property);
        let (full, section) = if has_type(schema, "array") {
            let Some(items) = schema.get("items") else {
                continue;
            };
            (format!("{full}[]"), table_of(root, items))
        } else {
            (full, table_of(root, schema))
        };
        let has_settings = section
            .get("properties")
            .and_then(Value::as_object)
            .is_some_and(|settings| !settings.is_empty());
        if has_settings {
            found.push((full.clone(), section));
            collect(root, section, &full, found);
        }
    }
}

/// The table of the settings of the section that `section` describes, in which `root` resolves the
/// definitions: a row for each setting, in the order of their names, with its name, its kind, its
/// default or `required`, and its description followed by its values.
pub(super) fn table(root: &Value, section: &Value) -> String {
    let mut table = HEADER.to_owned();
    let settings = section.get("properties").and_then(Value::as_object);
    for (key, setting) in settings.into_iter().flatten() {
        let kind = Kind::of(root, setting).map_or_else(String::new, |kind| kind.singular());
        let (text, default) = split_default(description(setting));
        let choices = choices(root, setting);
        let default = if is_required(section, key) {
            "required".to_owned()
        } else {
            default.map_or_else(
                || "—".to_owned(),
                |default| without_closing_stop(one_line(&default_text(&default, &choices))),
            )
        };
        let mut about = one_line(&text);
        let values = values(&choices);
        if !values.is_empty() {
            if !about.is_empty() {
                about.push(' ');
            }
            about.push_str(&values);
        }
        table.push_str(&format!(
            "| `{key}` | {} | {} | {} |\n",
            cell(&kind),
            cell(&default),
            cell(&about)
        ));
    }
    table
}

/// The values of a setting of fixed choices, as a table's cell gives them after the description:
/// each with what it means and its other spellings, or, where the schema says none, the values
/// alone.
fn values(choices: &[Choice]) -> String {
    if choices.is_empty() {
        return String::new();
    }
    if choices.iter().all(|choice| choice.meaning.is_none()) {
        return format!("Values: {}.", either(choices));
    }
    let listed: Vec<String> = choices
        .iter()
        .map(|choice| match &choice.meaning {
            Some(meaning) => format!("**`{}`**: {}", choice.value, one_line(meaning)),
            None => format!("**`{}`**.", choice.value),
        })
        .collect();
    format!("Values: {}", listed.join(" "))
}

/// A default of one sentence without its closing full stop, as a table's cell gives a value.
fn without_closing_stop(default: String) -> String {
    match default.strip_suffix('.') {
        Some(sentence) if !sentence.contains(". ") => sentence.to_owned(),
        _ => default,
    }
}

/// `text` as a cell of a Markdown table holds it: a `|` escaped, so that it ends no cell.
fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// `page` with each of its tables written from the descriptions of `root`, and the sections that
/// its tables show, in their order.
///
/// # Errors
///
/// A line above a table that names no section of the file, or none at all; a table without the
/// line below it; sections that share a table but have different settings.
pub(super) fn with_tables(root: &Value, page: &str) -> Result<(String, Vec<String>), String> {
    let sections = sections(root);
    let mut written = String::with_capacity(page.len());
    let mut shown = Vec::new();
    let mut lines = page.split_inclusive('\n');
    while let Some(line) = lines.next() {
        written.push_str(line);
        let Some(names) = line
            .trim_end()
            .strip_prefix(START)
            .and_then(|rest| rest.strip_suffix(START_END))
        else {
            continue;
        };
        let names: Vec<&str> = names.split_whitespace().collect();
        let mut tables = Vec::new();
        for name in &names {
            let Some((_, section)) = sections.iter().find(|(known, _)| known == name) else {
                return Err(format!("`{name}` is no section of the file"));
            };
            tables.push(table(root, section));
            shown.push((*name).to_owned());
        }
        let Some(first) = tables.first() else {
            return Err(format!("`{}` names no section", line.trim_end()));
        };
        if let Some(index) = tables.iter().position(|other| other != first) {
            return Err(format!(
                "`{}` and `{}` have different settings, so each needs a table of its own",
                names[0], names[index]
            ));
        }
        if !lines.any(|line| line.trim_end() == END) {
            return Err(format!("the table of `{}` has no line `{END}`", names[0]));
        }
        written.push('\n');
        written.push_str(first);
        written.push('\n');
        written.push_str(END);
        written.push('\n');
    }
    Ok((written, shown))
}

#[cfg(test)]
#[path = "reference_tables_tests.rs"]
mod tests;
