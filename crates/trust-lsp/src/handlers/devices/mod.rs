//! The Devices & Connections commands. The panel reaches its engine through
//! `trust-lsp.devicesView`, `trust-lsp.devicesAct`, `trust-lsp.devicesBrowse`,
//! `trust-lsp.devicesSearch` and `trust-lsp.devicesClose`, the settings of what it shows through
//! `trust-lsp.devicesSettings`, what a connection carries through `trust-lsp.devicesTraffic`, and the
//! window of a simulated plant through `trust-lsp.devicesPlant` (specification 25 §5.11).
//!
//! This module holds the command names, the decoding of each request, the blocking thread the work
//! runs on and the JSON reply. Every rule, label and decision is in `trust-devices`: the engine
//! answers, this module hands the answer on.

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower_lsp::lsp_types::{ExecuteCommandParams, Url};

use trust_devices::engine::{DevicesEngine, ReplyError, SearchCall, SCHEMA_VERSION};
use trust_devices::plants::PlantRequest;
use trust_devices::request::{ActRequest, BrowseRequest, ViewRequest};
use trust_devices::traffic::TrafficRequest;

use super::commands::hmi_bindings_value;
use crate::config_documents::settings::{self, SettingsRequest};
use crate::state::ServerState;

/// One view of the panel.
pub const DEVICES_VIEW_COMMAND: &str = "trust-lsp.devicesView";
/// One action that a view offered.
pub const DEVICES_ACT_COMMAND: &str = "trust-lsp.devicesAct";
/// The browse pane of a connection or a found device.
pub const DEVICES_BROWSE_COMMAND: &str = "trust-lsp.devicesBrowse";
/// The search for devices: starts, repeats, ends or closes it, or keeps a choice about it; what it finds is
/// on the shelf of the next view (specification 25 §2).
pub const DEVICES_SEARCH_COMMAND: &str = "trust-lsp.devicesSearch";
/// The end of a panel's session.
pub const DEVICES_CLOSE_COMMAND: &str = "trust-lsp.devicesClose";
/// The settings of an item: its values, a preview of the user's changes, or a save (specification 25
/// §5.9).
pub const DEVICES_SETTINGS_COMMAND: &str = "trust-lsp.devicesSettings";
/// What the connection of a socket block carries, or a capture of it (specification 49 §8 item 3).
pub const DEVICES_TRAFFIC_COMMAND: &str = "trust-lsp.devicesTraffic";
/// What the setup window of a simulated plant shows: its draft, a check of it, and the signals of the
/// program (specification 47 §6). A plant is saved by [`DEVICES_ACT_COMMAND`].
pub const DEVICES_PLANT_COMMAND: &str = "trust-lsp.devicesPlant";

/// The devices commands, in the order the server advertises them. The command names follow the
/// lesson of round 5b: one camel-case segment after `trust-lsp.`, so they never collide with an
/// extension command such as `trust-lsp.networkCanvas.open`.
pub const DEVICES_COMMANDS: [&str; 8] = [
    DEVICES_VIEW_COMMAND,
    DEVICES_ACT_COMMAND,
    DEVICES_BROWSE_COMMAND,
    DEVICES_SEARCH_COMMAND,
    DEVICES_CLOSE_COMMAND,
    DEVICES_SETTINGS_COMMAND,
    DEVICES_TRAFFIC_COMMAND,
    DEVICES_PLANT_COMMAND,
];

/// Runs one of the devices commands, or answers nothing when `params` names another command.
///
/// The work runs on a blocking thread, so the language server's async workers stay free while the
/// engine answers.
pub async fn execute(state: &ServerState, params: &ExecuteCommandParams) -> Option<Value> {
    if !DEVICES_COMMANDS.contains(&params.command.as_str()) {
        return None;
    }
    let devices = Arc::clone(&state.devices);
    let command = params.command.clone();
    let arguments = params.arguments.clone();
    let program = program_of(state, &command, &arguments);
    let reply =
        tokio::task::spawn_blocking(move || run(&devices, &command, &arguments, program.as_ref()))
            .await
            .unwrap_or_else(|_| {
                error_json(&ReplyError::new(
                    "devices_failed",
                    "The panel's work did not finish.",
                ))
            });
    Some(reply)
}

/// The variables of the program that a simulated plant belongs to, for a request that shows them:
/// this server compiles the program, the engine does not.
fn program_of(state: &ServerState, command: &str, arguments: &[Value]) -> Option<Value> {
    if command != DEVICES_PLANT_COMMAND {
        return None;
    }
    let request: PlantRequest = from_json(arguments.first()?).ok()?;
    if !request.operation.needs_program() {
        return None;
    }
    let project = Url::from_file_path(state.devices.plant_folder(&request)?).ok()?;
    hmi_bindings_value(state, vec![json!({ "root_uri": project })])
}

/// The JSON reply of one devices command. `program` holds the variables of the
/// program for the commands that show them.
fn run(
    devices: &DevicesEngine,
    command: &str,
    arguments: &[Value],
    program: Option<&Value>,
) -> Value {
    match decode(command, arguments) {
        Ok(call) => call.answer(devices, program),
        Err(error) => error_json(&error),
    }
}

/// One decoded devices command.
enum Command {
    /// `trust-lsp.devicesView`.
    View(Box<ViewRequest>),
    /// `trust-lsp.devicesAct`.
    Act(Box<ActRequest>),
    /// `trust-lsp.devicesBrowse`.
    Browse(Box<BrowseRequest>),
    /// `trust-lsp.devicesSearch`.
    Search(Box<SearchCall>),
    /// `trust-lsp.devicesClose`, whose only argument is the session.
    Close(String),
    /// `trust-lsp.devicesSettings`.
    Settings(Box<SettingsRequest>),
    /// `trust-lsp.devicesTraffic`.
    Traffic(Box<TrafficRequest>),
    /// `trust-lsp.devicesPlant`.
    Plant(Box<PlantRequest>),
}

impl Command {
    /// Performs the command on the engine and answers its JSON.
    fn answer(self, devices: &DevicesEngine, program: Option<&Value>) -> Value {
        match self {
            Self::View(request) => reply_json(devices.view(*request)),
            Self::Act(request) => reply_json(devices.act(&request)),
            Self::Browse(request) => reply_json(devices.browse(&request)),
            Self::Search(call) => reply_json(devices.search(&call)),
            Self::Close(session) => reply_json(devices.close(&session)),
            Self::Settings(request) => settings::answer(devices, &request),
            Self::Traffic(request) => match devices.traffic(&request) {
                Ok(reply) => reply_json(reply),
                Err(error) => error_json(&error),
            },
            Self::Plant(request) => devices
                .plant(&request, program)
                .unwrap_or_else(|error| error_json(&error)),
        }
    }
}

/// The one argument of `trust-lsp.devicesClose`.
#[derive(Debug, Deserialize)]
struct CloseCall {
    /// The panel's session.
    session: String,
}

/// The one argument object of `command`, decoded into its request.
fn decode(command: &str, arguments: &[Value]) -> Result<Command, ReplyError> {
    let [argument] = arguments else {
        return Err(ReplyError::new(
            "invalid_arguments",
            format!("{command} expects one argument object."),
        ));
    };
    match command {
        DEVICES_VIEW_COMMAND => from_json(argument).map(|request| Command::View(Box::new(request))),
        DEVICES_ACT_COMMAND => from_json(argument).map(|request| Command::Act(Box::new(request))),
        DEVICES_BROWSE_COMMAND => {
            from_json(argument).map(|request| Command::Browse(Box::new(request)))
        }
        DEVICES_SEARCH_COMMAND => from_json(argument).map(|call| Command::Search(Box::new(call))),
        DEVICES_CLOSE_COMMAND => {
            from_json::<CloseCall>(argument).map(|call| Command::Close(call.session))
        }
        DEVICES_SETTINGS_COMMAND => {
            from_json(argument).map(|request| Command::Settings(Box::new(request)))
        }
        DEVICES_TRAFFIC_COMMAND => {
            from_json(argument).map(|request| Command::Traffic(Box::new(request)))
        }
        DEVICES_PLANT_COMMAND => {
            from_json(argument).map(|request| Command::Plant(Box::new(request)))
        }
        other => Err(ReplyError::new(
            "unknown_command",
            format!("{other} is not a Devices & Connections command."),
        )),
    }
}

/// A request decoded from one argument object.
fn from_json<T: DeserializeOwned>(value: &Value) -> Result<T, ReplyError> {
    serde_json::from_value(value.clone())
        .map_err(|error| ReplyError::new("invalid_arguments", error.to_string()))
}

/// The JSON of a reply. These plain data types always serialize; the fallback keeps a failure from
/// becoming a missing answer.
fn reply_json<T: Serialize>(reply: T) -> Value {
    serde_json::to_value(reply).unwrap_or_else(|error| {
        error_json(&ReplyError::new("devices_reply_failed", error.to_string()))
    })
}

/// The error reply, which the panel keeps its last view for and shows in the
/// banner place.
fn error_json(error: &ReplyError) -> Value {
    json!({ "schema_version": SCHEMA_VERSION, "error": error })
}

#[cfg(test)]
mod tests;
