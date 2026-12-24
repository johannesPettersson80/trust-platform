//! The name and the sentence of every setting (specification 25 §5.9), written by hand, in the order in
//! which the settings stand. The forms that add a device have words of their own, in the communication
//! catalog; a setting that such a form has keeps them, so that both say the same. Everything else is
//! here: a setting without a row, and a row without a setting, fail
//! `every_setting_has_a_name_and_a_sentence` of the language server.

mod chip;
mod connections;
mod project;
mod runtime;
mod servers;
mod simulation;

/// What the user reads of one setting.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// Its path below the table of its group. `*` stands for an entry of a list and for a name that
    /// the user chose.
    pub path: &'static str,
    /// Its name.
    pub label: &'static str,
    /// What it does, in one sentence.
    pub about: &'static str,
    /// Whether it stands under `More settings`.
    pub more: bool,
    /// Its fixed values: how the file writes one, its name, and what it does where the name does not say
    /// it. Values with one name are the same to the user, who is offered the first.
    pub choices: &'static [Choice],
    /// The setting beside it without which it means nothing, and the values with which it does. A `^`
    /// in front looks one table higher.
    pub when: Option<(&'static str, &'static [&'static str])>,
}

/// A fixed value: as the file writes it, its name, and what it does.
pub type Choice = (&'static str, &'static str, &'static str);

/// The settings of one table of a file, or of one kind of connection.
struct Group {
    /// The file, or the protocol of the connection.
    of: &'static str,
    /// The table, empty for the whole file or connection.
    table: &'static str,
    rows: &'static [Row],
}

const fn group(of: &'static str, table: &'static str, rows: &'static [Row]) -> Group {
    Group { of, table, rows }
}

/// A setting that stands in sight.
const fn row(path: &'static str, label: &'static str, about: &'static str) -> Row {
    Row {
        path,
        label,
        about,
        more: false,
        choices: &[],
        when: None,
    }
}

/// A setting under `More settings`.
const fn more(path: &'static str, label: &'static str, about: &'static str) -> Row {
    Row {
        more: true,
        ..row(path, label, about)
    }
}

impl Row {
    const fn choices(self, choices: &'static [Choice]) -> Self {
        Self { choices, ..self }
    }

    const fn when(self, setting: &'static str, values: &'static [&'static str]) -> Self {
        Self {
            when: Some((setting, values)),
            ..self
        }
    }
}

/// A switch that is on.
const ON: &[&str] = &["true"];

/// Every group, in the order of the sections.
fn groups() -> impl Iterator<Item = &'static Group> {
    runtime::GROUPS
        .iter()
        .chain(servers::GROUPS)
        .chain(simulation::GROUPS)
        .chain(project::GROUPS)
        .chain(connections::GROUPS)
        .chain(chip::GROUPS)
}

/// Whether `pattern` names the setting at `path`.
fn names(pattern: &str, path: &[&str]) -> bool {
    if pattern.is_empty() {
        return path.is_empty();
    }
    let mut parts = pattern.split('.');
    let fits = path
        .iter()
        .all(|key| parts.next().is_some_and(|part| part == "*" || part == *key));
    fits && parts.next().is_none()
}

/// The words of the setting at `path` of the file or the kind of connection `of`, and its place among
/// all of them. A driver also has the settings of every driver.
#[must_use]
pub fn find(of: &str, path: &[&str]) -> Option<(usize, &'static Row)> {
    own(of, path).or_else(|| own(connections::DRIVER, path).filter(|_| DRIVERS.contains(&of)))
}

/// The connections that a driver of the runtime makes.
const DRIVERS: [&str; 10] = [
    "analog",
    "can",
    "counter",
    "ethercat",
    "gpio",
    "loopback",
    "modbus_tcp",
    "mqtt",
    "pwm",
    "simulated",
];

fn own(of: &str, path: &[&str]) -> Option<(usize, &'static Row)> {
    let mut before = 0;
    for group in groups() {
        let own = path_below(group, of, path)
            .and_then(|path| group.rows.iter().position(|row| names(row.path, path)));
        if let Some(index) = own {
            return Some((before + index, &group.rows[index]));
        }
        before += group.rows.len();
    }
    None
}

/// `path` below the table of `group`; `None` for a setting of something else.
fn path_below<'a, 'b>(group: &Group, of: &str, path: &'a [&'b str]) -> Option<&'a [&'b str]> {
    if group.of != of {
        return None;
    }
    if group.table.is_empty() {
        return Some(path);
    }
    let table: Vec<&str> = group.table.split('.').collect();
    path.strip_prefix(table.as_slice())
}

/// Every row with the file or connection that it belongs to and its whole path, for the test that
/// compares them with what the readers take.
pub fn every() -> impl Iterator<Item = (&'static str, String, &'static Row)> {
    groups().flat_map(|group| {
        group.rows.iter().map(|row| {
            let path = match (group.table, row.path) {
                ("", path) => path.to_owned(),
                (table, "") => table.to_owned(),
                (table, path) => format!("{table}.{path}"),
            };
            (group.of, path, row)
        })
    })
}
