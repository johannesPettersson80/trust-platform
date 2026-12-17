//! The HMI agent's authoring engine in Rust (specification 43, §3 and §6; checklist H4).
//!
//! The HMI agent's authoring engine in Rust (specification 43, §3 to §6; checklist H4).
//!
//! The composition (`patterns`, `layout`, `compose`, `pattern_references`, `intent`), the page edits
//! (`edits`, `geometric_edits`, `pipe_edits`, `review`), the builder's editing rules they use
//! (`attachments`, `object_rules`, `pipe_rules`, `align`, `clipboard`), the quality checks (`adaptive`,
//! `ports`, `routes`, `geometry_quality`, `routing_quality`), the draft store (`documents`,
//! `draft_records`, `drafts`, `review_record`), the request boundary (`boundary`), the tool input schemas
//! (`schema`), the command argument (`argument`), the existing HMI commands it calls (`native`), the
//! context, library and inspection answers (`queries`, `query_metadata`), and the operations of the
//! authoring commands (`service`, `review_apply`).
//!
//! A page is laid out for a viewport as the display lays it out (specification 39, §4 item 5):
//! `adaptive` for a tablet or a desktop window and `adaptive_phone` for a phone display, with what
//! they share (`adaptive_shared`), the labels of controls (`control_labels`), the touch areas
//! (`touch`) and the width of text (`text_measure`, over the font's table in `font_metrics`).
//!
//! The named simulator sessions and their journeys (AT-08) run here too: the session commands
//! (`simulator_commands`), the sessions (`simulator_sessions`), the draft a journey exercises
//! (`simulator_draft`), the journey (`simulator_journey`) and its transport
//! (`simulator_connection`, `simulator_http`, `simulator_stream`). Whether a journey's
//! target is a local simulator is decided by `trust-lsp.hmiAgent.checkTarget` (`target`).
//!
//! The extension keeps what presents and wires: the rendering and synthetic preview (AT-07, AT-08),
//! the named simulator login with its session cookie, and the editor transaction (AT-09). The
//! editor's quality warnings are decided by `trust-lsp.hmiQuality` (`hmi_quality`); the extension
//! adds only the texts its drawing cuts.

use std::sync::Arc;

use serde_json::Value;

use crate::state::ServerState;

mod argument;
mod native;
mod queries;
mod query_metadata;
mod review_apply;
mod schema;
mod service;
mod target;

mod simulator_commands;
mod simulator_connection;
mod simulator_draft;
#[cfg(test)]
mod simulator_fake;
mod simulator_http;
mod simulator_journey;
#[cfg(test)]
mod simulator_project;
mod simulator_sessions;
mod simulator_stream;

/// Whether `name` is an HMI agent command: an authoring command, the simulator target check or a
/// simulator session or journey command.
#[must_use]
pub(super) fn is_command(name: &str) -> bool {
    service::is_command(name)
        || name == target::CHECK_TARGET
        || simulator_commands::is_command(name)
}

/// Starts a simulator journey for the language client, which gets the journey's answer as
/// `trust-lsp/simulatorJourneyEnded` when it ends (`trust-lsp.hmiAgent.runSimulatorJourney`).
#[must_use]
pub(super) fn start_journey(
    client: &tower_lsp::Client,
    state: &Arc<ServerState>,
    arguments: Vec<Value>,
) -> Value {
    simulator_commands::start_for_client(client, Arc::clone(state), arguments)
}

/// Runs the HMI agent command `name` on its argument, or `None` when it is not one.
#[must_use]
pub(super) fn execute(state: &ServerState, name: &str, arguments: Vec<Value>) -> Option<Value> {
    if name == target::CHECK_TARGET {
        return Some(target::check_target(&arguments));
    }
    if simulator_commands::is_command(name) {
        return Some(simulator_commands::execute(name, arguments));
    }
    service::execute(state, name, arguments)
}

mod error;
mod geometry;

mod align;
mod attachments;
mod clipboard;
mod object_rules;
mod pipe_rules;

mod adaptive;
mod adaptive_phone;
mod adaptive_shared;
mod control_labels;
mod font_metrics;
mod geometry_quality;
mod ports;
mod routes;
mod routing_quality;
mod text_measure;
mod touch;

mod documents;
mod draft_records;
mod drafts;
mod review_record;

mod compose;
mod edits;
mod geometric_edits;
mod intent;
mod layout;
mod pattern_references;
mod patterns;
mod pipe_edits;
mod review;

mod boundary;
