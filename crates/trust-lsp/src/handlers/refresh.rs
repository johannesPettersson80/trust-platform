//! Workspace refresh helpers for pull diagnostics and semantic tokens.

use tower_lsp::lsp_types::request::{SemanticTokensRefresh, WorkspaceDiagnosticRefresh};
use tower_lsp::Client;

use super::diagnostics::publish_diagnostics;
use crate::state::ServerState;

pub async fn refresh_diagnostics(client: &Client, state: &ServerState) {
    if state.use_pull_diagnostics() {
        let _ = client.send_request::<WorkspaceDiagnosticRefresh>(()).await;
        return;
    }

    for doc in state.documents() {
        if doc.is_open {
            publish_diagnostics(client, state, &doc.uri, &doc.content, doc.file_id).await;
        }
    }
}

/// Publishes again, when a background pass of the workspace's indexing has read the sources again,
/// what rests on the program: the open sources' diagnostics, the underlines of the open
/// configuration documents' names of variables (specification 14 §6.6.12) and the semantic tokens.
pub async fn refresh_after_index_pass(client: &Client, state: &ServerState) {
    refresh_diagnostics(client, state).await;
    super::publish_open_naming_documents(client, state).await;
    refresh_semantic_tokens(client, state).await;
}

pub async fn refresh_semantic_tokens(client: &Client, state: &ServerState) {
    if !state.semantic_tokens_refresh_supported() {
        return;
    }
    let _ = client.send_request::<SemanticTokensRefresh>(()).await;
}
