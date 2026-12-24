//! The declarations of the program's variables that follow the file of a client or `io.toml`
//! (specification 11, "Communication apply mutation and security"): each point of a client binds a global
//! variable, and a value of an I/O device can be one, so whoever changes such a file writes them in the
//! same change.

use std::path::Path;

use toml::Table;

use super::publish::Change;
use super::{path_policy, reach, CommApplyAction};
use crate::bundle_builder::{device_variables::FileChange, io_variables};
use crate::control::ads_handlers::ads_declarations;
use crate::enip::{enip_declarations, parse_enip_toml};
use crate::opcua::{client_declarations, parse_opcua_client_toml};
use crate::s7::{parse_s7_toml, s7_declarations};

/// The clients whose points bind variables of the program, each with the file that it reads where
/// `runtime.toml` names none.
pub(super) const CLIENTS: [(&str, &str); 4] = [
    ("ads", "ads.toml"),
    ("opcua_client", "opcua_client.toml"),
    ("s7", "s7.toml"),
    ("enip", "enip.toml"),
];

/// The files with declarations that change once the file of the client `protocol` holds `text`;
/// `None` for a client that is removed. A file with a mistake changes none.
pub(super) fn of_client(
    project_root: &Path,
    protocol: &str,
    text: Option<&str>,
) -> Vec<FileChange> {
    match (protocol, text) {
        ("ads", text) => ads_declarations(project_root, text),
        ("opcua_client", None) => client_declarations(project_root, None),
        ("opcua_client", Some(text)) => parse_opcua_client_toml(text).map_or_else(
            |_| Vec::new(),
            |client| client_declarations(project_root, Some(&client)),
        ),
        ("s7", None) => s7_declarations(project_root, None),
        ("s7", Some(text)) => parse_s7_toml(text).map_or_else(
            |_| Vec::new(),
            |client| s7_declarations(project_root, Some(&client)),
        ),
        ("enip", None) => enip_declarations(project_root, None),
        ("enip", Some(text)) => parse_enip_toml(text).map_or_else(
            |_| Vec::new(),
            |client| enip_declarations(project_root, Some(&client)),
        ),
        _ => Vec::new(),
    }
}

/// The files with declarations that change with a request about the whole client `protocol`, whose
/// file `path` takes `text`, or stays as it is without one.
pub(super) fn of_request(
    project_root: &Path,
    protocol: &str,
    action: CommApplyAction,
    path: &Path,
    text: Option<&str>,
) -> Vec<FileChange> {
    if action == CommApplyAction::Remove {
        return of_client(project_root, protocol, None);
    }
    let text = text
        .map(str::to_owned)
        .or_else(|| std::fs::read_to_string(path).ok());
    text.map_or_else(Vec::new, |text| {
        of_client(project_root, protocol, Some(&text))
    })
}

/// `files`, the configuration files that one change of the project at `project_root` writes, with
/// what follows `io.toml` and the file of a client among them: before them the declarations, in
/// `io.toml` the places of the values, and in `runtime.toml` the addresses that the client reaches. One
/// change is about one client.
#[must_use]
pub fn with_declarations(project_root: &Path, files: Vec<FileChange>) -> Vec<FileChange> {
    with_client(project_root, with_io_values(project_root, files))
}

/// `files` with what follows `io.toml` among them. A text with a name that the program cannot have stays
/// as it is: its writer refuses it before ([`io_variables::refusals`]).
fn with_io_values(project_root: &Path, mut files: Vec<FileChange>) -> Vec<FileChange> {
    let path = project_root.join("io.toml");
    let Some((_, new)) = files.iter_mut().find(|(file, _)| *file == path) else {
        return files;
    };
    let stored = std::fs::read_to_string(&path).ok();
    let text = new.as_deref().unwrap_or_default();
    let Ok(placed) = io_variables::place(project_root, stored.as_deref(), text) else {
        return files;
    };
    if new.is_some() {
        *new = Some(placed.text);
    }
    let mut declared = placed.declared;
    declared.append(&mut files);
    declared
}

/// `files` with what follows the file of a client among them.
fn with_client(project_root: &Path, mut files: Vec<FileChange>) -> Vec<FileChange> {
    let runtime_path = project_root.join("runtime.toml");
    let runtime = files
        .iter()
        .find(|(path, _)| *path == runtime_path)
        .and_then(|(_, text)| text.clone())
        .or_else(|| std::fs::read_to_string(&runtime_path).ok());
    let named = runtime.as_ref().and_then(|text| text.parse::<Table>().ok());
    let file_of = |protocol: &str, default: &str| {
        let named = named
            .as_ref()
            .and_then(|runtime| {
                runtime
                    .get("runtime")?
                    .get(protocol)?
                    .get("config_path")?
                    .as_str()
            })
            .unwrap_or(default);
        path_policy::project_sidecar_path(project_root, named).ok()
    };
    let client = CLIENTS.iter().find_map(|(protocol, default)| {
        let file = file_of(protocol, default)?;
        let (_, text) = files.iter().find(|(path, _)| *path == file)?;
        Some((*protocol, file, text.clone()))
    });
    let Some((protocol, file, text)) = client else {
        return files;
    };
    let stored = std::fs::read_to_string(&file).ok();
    let reached = runtime.and_then(|runtime| {
        reach::for_client(protocol, &runtime, stored.as_deref(), text.as_deref())
    });
    if let Some(reached) = reached {
        files.retain(|(path, _)| *path != runtime_path);
        files.push((runtime_path, Some(reached)));
    }
    let mut declared = of_client(project_root, protocol, text.as_deref());
    declared.append(&mut files);
    declared
}

/// `declared` as steps of a change that a request writes.
pub(super) fn steps(declared: &[FileChange]) -> Vec<Change<'_>> {
    declared
        .iter()
        .map(|(path, text)| match text {
            Some(text) => Change::Write { path, text },
            None => Change::Remove { path },
        })
        .collect()
}
