use tower_lsp::lsp_types::{SemanticToken, Url};

use super::ServerState;

#[derive(Debug, Clone)]
pub struct SemanticTokensCache {
    pub result_id: String,
    pub tokens: Vec<SemanticToken>,
}

#[derive(Debug, Clone)]
pub struct DiagnosticCache {
    pub result_id: String,
    pub content_hash: u64,
    pub diagnostic_hash: u64,
}

pub(super) fn semantic_tokens_cache(state: &ServerState, uri: &Url) -> Option<SemanticTokensCache> {
    state.semantic_tokens.read().get(uri).cloned()
}

pub(super) fn store_semantic_tokens(
    state: &ServerState,
    uri: Url,
    tokens: Vec<SemanticToken>,
    request_ticket: u64,
) -> Option<String> {
    let mut semantic_tokens = state.semantic_tokens.write();
    if state.semantic_request_cancelled(request_ticket) {
        return None;
    }
    let result_id = next_semantic_tokens_id(state);
    let cache = SemanticTokensCache {
        result_id: result_id.clone(),
        tokens,
    };
    semantic_tokens.insert(uri, cache);
    Some(result_id)
}

pub(super) fn store_diagnostics(
    state: &ServerState,
    uri: Url,
    content_hash: u64,
    diagnostic_hash: u64,
    request_ticket: u64,
) -> Option<String> {
    let mut cache = state.diagnostics.write();
    if state.semantic_request_cancelled(request_ticket) {
        return None;
    }
    if let Some(existing) = cache.get(&uri)
        && existing.content_hash == content_hash
        && existing.diagnostic_hash == diagnostic_hash
    {
        return Some(existing.result_id.clone());
    }
    let result_id = next_diagnostic_id(state);
    cache.insert(
        uri,
        DiagnosticCache {
            result_id: result_id.clone(),
            content_hash,
            diagnostic_hash,
        },
    );
    Some(result_id)
}

fn next_semantic_tokens_id(state: &ServerState) -> String {
    state
        .semantic_tokens_id
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .to_string()
}

fn next_diagnostic_id(state: &ServerState) -> String {
    format!(
        "diag-{}",
        state
            .diagnostic_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}
