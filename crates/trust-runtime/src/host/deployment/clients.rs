//! The clients of a project in a download, and what its program may reach (specification 34 §11.2,
//! "A computer takes the project's clients").
//!
//! The tool that sends a program reads them from the project folder ([`of_project`]). The computer
//! that takes the program adds their files to those of its deployment ([`add_to`]), so that one
//! commit writes them with the program and a rollback brings the earlier ones back.

use std::fs;
use std::path::Path;

use serde_json::{json, Value as Json};
pub use trust_runtime_services::loading::project_clients::{
    ProjectClient, ProjectClients, SocketLists,
};

use super::program_store::{
    scratch_path, stage_configuration, validate_bundle_relative_path, Payload, PayloadFile,
    StoreError,
};
use crate::config::{
    edit_runtime_toml_keys, IoConfig, RuntimeBundle, RuntimeConfig, RuntimeTomlKey,
    RuntimeTomlValue,
};
use crate::error::RuntimeError;
use crate::CompiledRuntime;

#[cfg(test)]
#[path = "clients_tests.rs"]
pub(super) mod tests;

const RUNTIME_TOML: &str = "runtime.toml";

/// Whether `config` turns `client` on, and the path of the client's file.
pub(super) fn section(config: &RuntimeConfig, client: ProjectClient) -> (bool, &Path) {
    match client {
        ProjectClient::S7 => (config.s7.enabled, &config.s7.config_path),
        ProjectClient::Enip => (config.enip.enabled, &config.enip.config_path),
        ProjectClient::Ads => (config.ads.enabled, &config.ads.config_path),
        ProjectClient::OpcUaClient => (
            config.opcua_client.enabled,
            &config.opcua_client.config_path,
        ),
    }
}

/// `config` with `client` as the only one of the four that it may turn on.
fn alone(config: &RuntimeConfig, client: ProjectClient) -> RuntimeConfig {
    let mut config = config.clone();
    let only = |on: &mut bool, of: ProjectClient| *on &= of == client;
    only(&mut config.s7.enabled, ProjectClient::S7);
    only(&mut config.enip.enabled, ProjectClient::Enip);
    only(&mut config.ads.enabled, ProjectClient::Ads);
    only(&mut config.opcua_client.enabled, ProjectClient::OpcUaClient);
    config
}

/// What a refusal calls `client`.
const fn title(client: ProjectClient) -> &'static str {
    match client {
        ProjectClient::S7 => "S7",
        ProjectClient::Enip => "EtherNet/IP",
        ProjectClient::Ads => "ADS",
        ProjectClient::OpcUaClient => "OPC UA",
    }
}

/// The clients that the project in `project` turns on, each with the text of its file, and the
/// lists of its `[runtime.sockets]`: all that a computer takes with the project's program.
///
/// # Errors
///
/// A `runtime.toml` that the runtime does not take, or the file of a client that is on and cannot
/// be read.
pub fn of_project(project: &Path) -> Result<ProjectClients, RuntimeError> {
    let path = project.join(RUNTIME_TOML);
    let text = fs::read_to_string(&path).map_err(|error| unreadable(&path, &error))?;
    let config = RuntimeConfig::from_text(&text)?;
    let mut files = Vec::new();
    for client in ProjectClient::ALL {
        if let (true, path) = section(&config, client) {
            let path = project.join(path);
            let text = fs::read_to_string(&path).map_err(|error| unreadable(&path, &error))?;
            files.push((client, text));
        }
    }
    Ok(ProjectClients {
        files: Some(files),
        sockets: Some(socket_lists(&text)),
    })
}

fn unreadable(path: &Path, error: &std::io::Error) -> RuntimeError {
    RuntimeError::InvalidConfig(format!("{}: {error}", path.display()).into())
}

/// The lists of `[runtime.sockets]` in `text`, a `runtime.toml` that the runtime takes, each entry
/// as it is written.
fn socket_lists(text: &str) -> SocketLists {
    let document = text.parse::<toml::Table>().unwrap_or_default();
    let sockets = document
        .get("runtime")
        .and_then(|runtime| runtime.get("sockets"));
    let list = |name: &str| -> Vec<Json> {
        let entries = sockets.and_then(|sockets| sockets.get(name)?.as_array());
        entries
            .into_iter()
            .flatten()
            .map(|entry| match entry.as_integer() {
                Some(port) => json!(port),
                None => json!(entry.as_str()),
            })
            .collect()
    };
    SocketLists {
        connect: list("connect"),
        listen: list("listen"),
    }
}

/// Adds what `brought` changes in the project folder `project` to `payload`, the files of the
/// deployment of `program`, and returns the clients that the computer has then.
///
/// - A client of `brought` is on in `runtime.toml` with the rest of its section as the computer has
///   it, and its file lies where that section says.
/// - A client that runs on the computer and is not among them loses its section and its file. One
///   that is off there stays as it is.
/// - `[runtime.sockets]` takes both lists as they are.
/// - What the folder already holds is not written, so a runtime that runs from the project's own
///   folder keeps that folder's files.
///
/// The clients' files are read with the runtime's own loaders and bound to `program`, as the next
/// start does it, before anything changes.
///
/// # Errors
///
/// A client's path that leads out of the project folder, or a client or a list that the runtime
/// does not take or that does not fit the program, with its name and the reason.
pub(crate) fn add_to(
    payload: &mut Payload,
    project: &Path,
    program: &[u8],
    brought: &ProjectClients,
) -> Result<Vec<ProjectClient>, StoreError> {
    if *brought == ProjectClients::default() {
        return Ok(Vec::new());
    }
    let Some(before) = runtime_toml(payload, project)? else {
        return Err(StoreError::Refused(format!(
            "the project folder {} holds no {RUNTIME_TOML}",
            project.display()
        )));
    };
    let held = RuntimeConfig::from_text(&before)?;
    let mut set = Vec::new();
    let mut remove = Vec::new();
    let mut taken = Vec::new();
    let mut files = Vec::new();
    for client in ProjectClient::ALL {
        let Some(brought) = &brought.files else { break };
        let given = brought.iter().find(|(given, _)| *given == client);
        let (on, path) = section(&held, client);
        if given.is_none() && !on {
            continue;
        }
        let field = format!("runtime.{}.config_path", client.name());
        validate_bundle_relative_path(path, &field)?;
        let path = path.to_string_lossy().into_owned();
        let Some((_, text)) = given else {
            remove.push(RuntimeTomlKey {
                section: "runtime".to_owned(),
                key: client.name().to_owned(),
            });
            payload.removed.push(path);
            continue;
        };
        taken.push(client);
        if !on {
            set.push(RuntimeTomlValue {
                section: format!("runtime.{}", client.name()),
                key: "enabled".to_owned(),
                value: json!(true),
            });
        }
        if fs::read(project.join(&path)).ok().as_deref() != Some(text.as_bytes()) {
            let bytes = text.clone().into_bytes();
            files.push(PayloadFile { path, bytes });
        }
    }
    if let Some(lists) = &brought.sockets {
        change_lists(&before, lists, &mut set, &mut remove);
    }
    if !(set.is_empty() && remove.is_empty()) {
        let after = edit_runtime_toml_keys(&before, &set, &remove)?;
        payload.files.retain(|file| file.path != RUNTIME_TOML);
        files.push(PayloadFile {
            path: RUNTIME_TOML.to_owned(),
            bytes: after.into_bytes(),
        });
    }
    // A client's file is written before the `runtime.toml` that names it.
    payload.files.splice(0..0, files);
    check(payload, project, program, brought)?;
    Ok(taken)
}

/// The `runtime.toml` that the project folder will have: the deployment's, else its own.
fn runtime_toml(payload: &Payload, project: &Path) -> Result<Option<String>, StoreError> {
    let brought = payload.files.iter().find(|file| file.path == RUNTIME_TOML);
    if let Some(file) = brought {
        return Ok(Some(String::from_utf8_lossy(&file.bytes).into_owned()));
    }
    let path = project.join(RUNTIME_TOML);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(StoreError::Runtime(unreadable(&path, &error))),
    }
}

/// The edit that gives `[runtime.sockets]` of `text` the lists of `wanted`. An empty list allows
/// nothing, as one that is left out, so its key goes, and the table with both.
fn change_lists(
    text: &str,
    wanted: &SocketLists,
    set: &mut Vec<RuntimeTomlValue>,
    remove: &mut Vec<RuntimeTomlKey>,
) {
    let held = socket_lists(text);
    if *wanted == held {
        return;
    }
    if *wanted == SocketLists::default() {
        remove.push(RuntimeTomlKey {
            section: "runtime".to_owned(),
            key: "sockets".to_owned(),
        });
        return;
    }
    let section = || "runtime.sockets".to_owned();
    for (key, held, wanted) in [
        ("connect", held.connect, &wanted.connect),
        ("listen", held.listen, &wanted.listen),
    ] {
        if held == *wanted {
            continue;
        }
        let key = key.to_owned();
        if wanted.is_empty() {
            remove.push(RuntimeTomlKey {
                section: section(),
                key,
            });
        } else {
            set.push(RuntimeTomlValue {
                section: section(),
                key,
                value: json!(wanted),
            });
        }
    }
}

/// Reads the clients of the project folder as the deployment leaves them with the runtime's own
/// loaders, in a scratch folder, and binds them to `program` as its next start does.
fn check(
    payload: &Payload,
    project: &Path,
    program: &[u8],
    brought: &ProjectClients,
) -> Result<(), StoreError> {
    let scratch = scratch_path(&std::env::temp_dir().join("trust-program-store"), "clients");
    let result = check_in(&scratch, payload, project, program, brought);
    let _ = fs::remove_dir_all(&scratch);
    result
}

fn check_in(
    scratch: &Path,
    payload: &Payload,
    project: &Path,
    program: &[u8],
    brought: &ProjectClients,
) -> Result<(), StoreError> {
    stage_configuration(scratch, project, payload)?;
    let config = RuntimeConfig::load(scratch.join(RUNTIME_TOML))?;
    let brought: Vec<_> = brought.files.iter().flatten().collect();
    if brought.is_empty() {
        return Ok(());
    }
    crate::native::admit_on_this_computer(program)
        .map_err(|error| StoreError::Refused(error.to_string()))?;
    let program = CompiledRuntime::load_deployed(
        program.to_vec(),
        config.resource_name.clone(),
        config.max_statements_per_scan,
    )?;
    for (client, text) in brought {
        let refused = |reason: String| {
            let title = title(*client);
            StoreError::Refused(format!("the {title} client of the project: {reason}"))
        };
        let (_, path) = section(&config, *client);
        let file = scratch.join(path);
        file.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&file, text))
            .map_err(|error| refused(format!("write {}: {error}", path.display())))?;
        let config = alone(&config, *client);
        RuntimeBundle::without_program(scratch, config, IoConfig::default())
            .and_then(|bundle| program.check_project_clients(&bundle))
            .map_err(|error| refused(reason(error)))?;
    }
    Ok(())
}

/// The reason of a configuration error, without the words that its `Display` adds.
fn reason(error: RuntimeError) -> String {
    match error {
        RuntimeError::InvalidConfig(message) => message.to_string(),
        other => other.to_string(),
    }
}
