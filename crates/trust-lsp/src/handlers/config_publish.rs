//! The diagnostics of the open configuration documents (specification 14 §6.6.12): published to a
//! client that does not pull them, as for a source, and given to one that pulls them.

use tower_lsp::lsp_types::{Diagnostic, Url};
use tower_lsp::Client;

use crate::config_documents;
use crate::state::ServerState;

/// Publishes the diagnostics of the configuration document `uri` to a client that does not pull
/// them, as for a source, while it is open, and none once it closes: the project's settings file's
/// configuration warnings, the runtime's refusal of a file that the runtime checks and the
/// underlines of the names of variables of a file whose settings name them and of its patterns
/// over their names. Nothing for any other configuration document.
pub(crate) async fn publish_config_document(client: &Client, state: &ServerState, uri: &Url) {
    if state.use_pull_diagnostics() {
        return;
    }
    if config_documents::is_checked_by_runtime(uri) || config_documents::names_program(uri) {
        let diagnostics = checked_document_diagnostics(state, uri)
            .await
            .map(|(_, diagnostics)| diagnostics)
            .unwrap_or_default();
        client
            .publish_diagnostics(uri.clone(), diagnostics, None)
            .await;
        return;
    }
    if !config_documents::is_settings_file(uri) {
        return;
    }
    state.wait_for_index_first_pass().await;
    let diagnostics = state
        .config_documents
        .settings_file_text(uri)
        .map(|text| super::config_file_diagnostics(state, uri, &text))
        .unwrap_or_default();
    client
        .publish_diagnostics(uri.clone(), diagnostics, None)
        .await;
}

/// The text of an open configuration document that the runtime checks, or whose settings name
/// variables of the program, and its diagnostics: the runtime's refusal of the text where the
/// runtime checks it, and the underlines of its names of variables of the program and of its
/// patterns over their names that match none, once the project's sources are read (specification
/// 25 §12.3, §12.6). `None` for any other document.
pub(crate) async fn checked_document_diagnostics(
    state: &ServerState,
    uri: &Url,
) -> Option<(String, Vec<Diagnostic>)> {
    if state.config_documents.names_variables(uri) {
        state.wait_for_index_first_pass().await;
    }
    let (text, mut diagnostics) = match state.config_documents.refusal_diagnostics(uri) {
        Some(refused) => refused,
        None => (state.config_documents.naming_text(uri)?, Vec::new()),
    };
    let names = config_documents::program_names(uri, &text);
    diagnostics.extend(super::config_name_diagnostics(state, uri, &text, &names));
    diagnostics.extend(super::config_pattern_diagnostics(state, uri, &text));
    Some((text, diagnostics))
}

/// Publishes the diagnostics of each open configuration document that names a variable of the
/// program, or holds a pattern over their names, again to a client that does not pull them, after
/// a change of the program, which its underlines rest on as well as on its text (specification 25
/// §12.6).
pub(crate) async fn publish_open_naming_documents(client: &Client, state: &ServerState) {
    for uri in state.config_documents.open_naming_documents() {
        publish_config_document(client, state, &uri).await;
    }
}

/// Publishes the diagnostics of each open settings file again to a client that does not pull them,
/// after a change of the files on disk or of the editor's settings, which its warnings rest on as
/// well as on its text.
pub(crate) async fn publish_open_settings_files(client: &Client, state: &ServerState) {
    for uri in state.config_documents.open_settings_files() {
        publish_config_document(client, state, &uri).await;
    }
}
