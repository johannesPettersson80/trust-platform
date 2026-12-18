//! Diagnostics publishing helpers.

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use tower_lsp::jsonrpc::{Error as JsonRpcError, ErrorCode, Result as JsonRpcResult};
use tower_lsp::lsp_types::{
    CodeDescription, Diagnostic, DiagnosticRelatedInformation, DiagnosticServerCancellationData,
    DiagnosticSeverity, DocumentDiagnosticParams, DocumentDiagnosticReport,
    DocumentDiagnosticReportResult, FullDocumentDiagnosticReport, Location, NumberOrString, Range,
    RelatedFullDocumentDiagnosticReport, RelatedUnchangedDocumentDiagnosticReport,
    UnchangedDocumentDiagnosticReport, Url, WorkspaceDiagnosticParams, WorkspaceDiagnosticReport,
    WorkspaceDiagnosticReportResult, WorkspaceDocumentDiagnosticReport,
    WorkspaceFullDocumentDiagnosticReport, WorkspaceUnchangedDocumentDiagnosticReport,
};
use tower_lsp::Client;

use trust_hir::db::FileId;
use trust_hir::diagnostics::syntax_diagnostics;
use trust_hir::symbols::SymbolKind;
use trust_hir::DiagnosticSeverity as HirSeverity;
use trust_syntax::parser::parse;

use crate::config::{DiagnosticSettings, ProjectConfig, CONFIG_FILES};
use crate::external_diagnostics::collect_external_diagnostics;
use crate::library_graph::library_dependency_issues;
use crate::state::{path_to_uri, uri_to_path, ServerState};

use super::lsp_utils::{offset_to_position, position_to_offset};

pub(crate) async fn publish_diagnostics(
    client: &Client,
    state: &ServerState,
    uri: &Url,
    content: &str,
    file_id: FileId,
) {
    let request_ticket = state.begin_semantic_request();
    let Some(diagnostics) =
        publish_diagnostics_items_with_ticket(state, uri, content, file_id, request_ticket)
    else {
        return;
    };

    client
        .publish_diagnostics(uri.clone(), diagnostics, None)
        .await;
}

fn publish_diagnostics_items_with_ticket(
    state: &ServerState,
    uri: &Url,
    content: &str,
    file_id: FileId,
    request_ticket: u64,
) -> Option<Vec<Diagnostic>> {
    if state.semantic_request_cancelled(request_ticket) {
        return None;
    }

    let diagnostics =
        collect_diagnostics_with_ticket(state, uri, content, file_id, Some(request_ticket));
    if state.semantic_request_cancelled(request_ticket) {
        return None;
    }

    let content_hash = hash_content(content);
    let diagnostic_hash = hash_diagnostics(&diagnostics);
    state.store_diagnostics(uri.clone(), content_hash, diagnostic_hash, request_ticket)?;
    Some(diagnostics)
}

#[cfg(test)]
pub(crate) fn publish_diagnostics_items_with_ticket_for_tests(
    state: &ServerState,
    uri: &Url,
    content: &str,
    file_id: FileId,
    request_ticket: u64,
) -> Option<Vec<Diagnostic>> {
    publish_diagnostics_items_with_ticket(state, uri, content, file_id, request_ticket)
}

#[cfg(test)]
pub(crate) fn document_diagnostic(
    state: &ServerState,
    params: DocumentDiagnosticParams,
) -> DocumentDiagnosticReportResult {
    document_diagnostic_result(state, params).unwrap_or_else(|_| empty_document_diagnostic_report())
}

pub(crate) fn document_diagnostic_result(
    state: &ServerState,
    params: DocumentDiagnosticParams,
) -> JsonRpcResult<DocumentDiagnosticReportResult> {
    let request_ticket = state.begin_semantic_request();
    document_diagnostic_result_with_ticket(state, params, request_ticket)
}

fn document_diagnostic_result_with_ticket(
    state: &ServerState,
    params: DocumentDiagnosticParams,
    request_ticket: u64,
) -> JsonRpcResult<DocumentDiagnosticReportResult> {
    if state.semantic_request_cancelled(request_ticket) {
        return Err(server_cancelled_error());
    }

    let uri = params.text_document.uri;
    // A file outside every project folder is in the analysis only while it is open (specification
    // 14 §7.2.1). VS Code pulls a closing document's diagnostics once more, and the server may take
    // that pull after the close, so a pull never reads such a file back from disk.
    let doc = match state.get_document(&uri) {
        Some(doc) => Some(doc),
        None if state.project_folder_holds(&uri) => state.ensure_document(&uri),
        None => None,
    };
    let Some(doc) = doc else {
        return Ok(empty_document_diagnostic_report());
    };

    let diagnostics = collect_diagnostics_with_ticket(
        state,
        &uri,
        &doc.content,
        doc.file_id,
        Some(request_ticket),
    );
    document_report(
        state,
        uri,
        &doc.content,
        diagnostics,
        params.previous_result_id,
        request_ticket,
    )
}

/// The pull report of the project's open settings file `params` names (`trust-lsp.toml`), whose
/// text is `content`: its configuration warnings, as the editor shows them and `trust-lsp check`
/// reports them (specification 14 §6.6.12 and §7.7), with a result id as every document's.
pub(crate) fn settings_file_diagnostic_result(
    state: &ServerState,
    params: DocumentDiagnosticParams,
    content: &str,
) -> JsonRpcResult<DocumentDiagnosticReportResult> {
    let request_ticket = state.begin_semantic_request();
    let uri = params.text_document.uri;
    let diagnostics = config_file_diagnostics(state, &uri, content);
    document_report(
        state,
        uri,
        content,
        diagnostics,
        params.previous_result_id,
        request_ticket,
    )
}

/// The diagnostics report of an open configuration document whose text `content` the runtime
/// checks: `diagnostics`, the runtime's refusal of the text (specification 14 §6.6.12).
pub(crate) fn config_document_diagnostic_result(
    state: &ServerState,
    params: DocumentDiagnosticParams,
    content: &str,
    diagnostics: Vec<Diagnostic>,
) -> JsonRpcResult<DocumentDiagnosticReportResult> {
    let request_ticket = state.begin_semantic_request();
    document_report(
        state,
        params.text_document.uri,
        content,
        diagnostics,
        params.previous_result_id,
        request_ticket,
    )
}

/// The report of `diagnostics`, found in `uri`'s text `content`: unchanged when `previous` is the
/// result id they get, else in full with that id.
fn document_report(
    state: &ServerState,
    uri: Url,
    content: &str,
    diagnostics: Vec<Diagnostic>,
    previous: Option<String>,
    request_ticket: u64,
) -> JsonRpcResult<DocumentDiagnosticReportResult> {
    if state.semantic_request_cancelled(request_ticket) {
        return Err(server_cancelled_error());
    }

    let content_hash = hash_content(content);
    let diagnostic_hash = hash_diagnostics(&diagnostics);
    let result_id = state
        .store_diagnostics(uri, content_hash, diagnostic_hash, request_ticket)
        .ok_or_else(server_cancelled_error)?;

    if previous.is_some_and(|previous| previous == result_id) {
        return Ok(DocumentDiagnosticReportResult::Report(
            DocumentDiagnosticReport::Unchanged(RelatedUnchangedDocumentDiagnosticReport {
                related_documents: None,
                unchanged_document_diagnostic_report: UnchangedDocumentDiagnosticReport {
                    result_id,
                },
            }),
        ));
    }

    Ok(DocumentDiagnosticReportResult::Report(
        DocumentDiagnosticReport::Full(RelatedFullDocumentDiagnosticReport {
            related_documents: None,
            full_document_diagnostic_report: FullDocumentDiagnosticReport {
                result_id: Some(result_id),
                items: diagnostics,
            },
        }),
    ))
}

fn empty_document_diagnostic_report() -> DocumentDiagnosticReportResult {
    DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(
        RelatedFullDocumentDiagnosticReport {
            related_documents: None,
            full_document_diagnostic_report: FullDocumentDiagnosticReport {
                result_id: None,
                items: Vec::new(),
            },
        },
    ))
}

/// LSP 3.17's `ServerCancelled` error code, for which tower-lsp has no variant of its own.
const SERVER_CANCELLED: i64 = -32802;

/// The answer to a pull that a newer request or a change cancels (specification 14 §6.2.6):
/// `ServerCancelled` with `{ "retriggerRequest": true }`, so that the client asks again. Not
/// `ContentModified`, which VS Code's language client takes for an empty report of the pull, so
/// that a file's problems would vanish until its next change.
fn server_cancelled_error() -> JsonRpcError {
    JsonRpcError {
        code: ErrorCode::ServerError(SERVER_CANCELLED),
        message: "The server cancelled the request; ask again.".into(),
        data: serde_json::to_value(DiagnosticServerCancellationData {
            retrigger_request: true,
        })
        .ok(),
    }
}

#[cfg(test)]
pub(crate) fn document_diagnostic_result_with_ticket_for_tests(
    state: &ServerState,
    params: DocumentDiagnosticParams,
    request_ticket: u64,
) -> JsonRpcResult<DocumentDiagnosticReportResult> {
    document_diagnostic_result_with_ticket(state, params, request_ticket)
}

pub(crate) fn workspace_diagnostic(
    state: &ServerState,
    params: WorkspaceDiagnosticParams,
) -> JsonRpcResult<WorkspaceDiagnosticReportResult> {
    let request_ticket = state.begin_semantic_request();
    workspace_diagnostic_with_ticket(state, params, request_ticket)
}

/// The client's previous result ids of a workspace report (specification 14 §6.2). A client may
/// spell a file's URI otherwise than the server reported it: VS Code sends back `file:///c%3A/...`
/// for `file:///C:/...` and `%28` for a parenthesis. A URI that is not among the ids as the server
/// spells it is therefore looked up by its decoded path, in a map built at the first such lookup.
struct PreviousResultIds {
    by_uri: HashMap<Url, String>,
    by_path: Option<HashMap<PathBuf, String>>,
}

impl PreviousResultIds {
    fn new(by_uri: HashMap<Url, String>) -> Self {
        Self {
            by_uri,
            by_path: None,
        }
    }

    /// Whether the client's previous id for `uri`'s file is `result_id`.
    fn matches(&mut self, uri: &Url, result_id: &str) -> bool {
        if let Some(previous) = self.by_uri.get(uri) {
            return previous == result_id;
        }
        let Some(path) = uri_to_path(uri) else {
            return false;
        };
        let by_uri = &self.by_uri;
        self.by_path
            .get_or_insert_with(|| {
                by_uri
                    .iter()
                    .filter_map(|(uri, id)| Some((uri_to_path(uri)?, id.clone())))
                    .collect()
            })
            .get(&path)
            .is_some_and(|previous| previous == result_id)
    }

    /// The URIs that the client supplied ids for, as it spelled them.
    fn into_uris(self) -> impl Iterator<Item = Url> {
        self.by_uri.into_keys()
    }
}

fn workspace_diagnostic_with_ticket(
    state: &ServerState,
    params: WorkspaceDiagnosticParams,
    request_ticket: u64,
) -> JsonRpcResult<WorkspaceDiagnosticReportResult> {
    if state.semantic_request_cancelled(request_ticket) {
        return Err(server_cancelled_error());
    }

    let mut previous = PreviousResultIds::new(
        params
            .previous_result_ids
            .into_iter()
            .map(|entry| (entry.uri, entry.value))
            .collect(),
    );

    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for doc in state.documents() {
        if state.semantic_request_cancelled(request_ticket) {
            return Err(server_cancelled_error());
        }
        seen.insert(doc.uri.clone());
        let diagnostics = collect_diagnostics_with_ticket(
            state,
            &doc.uri,
            &doc.content,
            doc.file_id,
            Some(request_ticket),
        );
        if state.semantic_request_cancelled(request_ticket) {
            return Err(server_cancelled_error());
        }
        let content_hash = hash_content(&doc.content);
        let diagnostic_hash = hash_diagnostics(&diagnostics);
        let result_id = state
            .store_diagnostics(
                doc.uri.clone(),
                content_hash,
                diagnostic_hash,
                request_ticket,
            )
            .ok_or_else(server_cancelled_error)?;

        if previous.matches(&doc.uri, &result_id) {
            items.push(WorkspaceDocumentDiagnosticReport::Unchanged(
                WorkspaceUnchangedDocumentDiagnosticReport {
                    uri: doc.uri.clone(),
                    version: doc.is_open.then_some(doc.version as i64),
                    unchanged_document_diagnostic_report: UnchangedDocumentDiagnosticReport {
                        result_id,
                    },
                },
            ));
        } else {
            items.push(WorkspaceDocumentDiagnosticReport::Full(
                WorkspaceFullDocumentDiagnosticReport {
                    uri: doc.uri.clone(),
                    version: doc.is_open.then_some(doc.version as i64),
                    full_document_diagnostic_report: FullDocumentDiagnosticReport {
                        result_id: Some(result_id),
                        items: diagnostics,
                    },
                },
            ));
        }
    }

    for (root, config) in state.workspace_configs() {
        if state.semantic_request_cancelled(request_ticket) {
            return Err(server_cancelled_error());
        }
        let Some(config_path) = config.config_path.clone() else {
            continue;
        };
        let Some(uri) = path_to_uri(&config_path) else {
            continue;
        };
        if !seen.insert(uri.clone()) {
            continue;
        }
        let (content, diagnostics) = match std::fs::read_to_string(&config_path) {
            Ok(content) => {
                let diagnostics = collect_config_diagnostics(state, &uri, &content, Some(&root));
                (content, diagnostics)
            }
            Err(error) => (
                String::new(),
                vec![Diagnostic {
                    range: Range::default(),
                    severity: Some(DiagnosticSeverity::WARNING),
                    code: Some(NumberOrString::String("C001".to_string())),
                    source: Some("truST".to_string()),
                    message: format!("failed to read configuration: {error}"),
                    ..Default::default()
                }],
            ),
        };
        if state.semantic_request_cancelled(request_ticket) {
            return Err(server_cancelled_error());
        }
        let content_hash = hash_content(&content);
        let diagnostic_hash = hash_diagnostics(&diagnostics);
        let result_id = state
            .store_diagnostics(uri.clone(), content_hash, diagnostic_hash, request_ticket)
            .ok_or_else(server_cancelled_error)?;
        if previous.matches(&uri, &result_id) {
            items.push(WorkspaceDocumentDiagnosticReport::Unchanged(
                WorkspaceUnchangedDocumentDiagnosticReport {
                    uri: uri.clone(),
                    version: None,
                    unchanged_document_diagnostic_report: UnchangedDocumentDiagnosticReport {
                        result_id,
                    },
                },
            ));
        } else {
            items.push(WorkspaceDocumentDiagnosticReport::Full(
                WorkspaceFullDocumentDiagnosticReport {
                    uri: uri.clone(),
                    version: None,
                    full_document_diagnostic_report: FullDocumentDiagnosticReport {
                        result_id: Some(result_id),
                        items: diagnostics,
                    },
                },
            ));
        }
    }

    // Files that the client still holds a result for and that the analysis no longer covers
    // (specification 14 §6.2): an empty report clears a file's diagnostics, and without a result id
    // the client stops sending one for it, so the next report names it no more.
    let unreported = previous
        .into_uris()
        .filter(|uri| !seen.contains(uri))
        .collect();
    for uri in state.uncovered_files(unreported) {
        seen.insert(uri.clone());
        items.push(empty_workspace_report(uri, None));
    }

    // Files that left the analysis since the last report (§6.2). VS Code forgets a document's
    // result id when it closes, so a file that leaves at its close, or while open, gets no id back.
    // Each gets an empty report with a result id, which the client stores even when it skips the
    // report for a document it still pulls; it sends the id back, and the rule above names the
    // file once more without one.
    let left = state.left_analysis();
    let unnamed = left
        .iter()
        .filter(|uri| !seen.contains(*uri))
        .cloned()
        .collect();
    for uri in state.uncovered_files(unnamed) {
        items.push(empty_workspace_report(
            uri,
            Some(LEFT_ANALYSIS_RESULT_ID.to_string()),
        ));
    }

    if state.semantic_request_cancelled(request_ticket) {
        return Err(server_cancelled_error());
    }
    // Only a delivered report names them; a cancelled one leaves them for the next.
    state.forget_left_analysis(&left);
    Ok(WorkspaceDiagnosticReportResult::Report(
        WorkspaceDiagnosticReport { items },
    ))
}

/// The result id of a file's empty report as it leaves the analysis. The server's own result ids
/// are `diag-<n>`, so it never matches one.
const LEFT_ANALYSIS_RESULT_ID: &str = "left-analysis";

/// A full workspace report for `uri` with no diagnostics.
fn empty_workspace_report(
    uri: Url,
    result_id: Option<String>,
) -> WorkspaceDocumentDiagnosticReport {
    WorkspaceDocumentDiagnosticReport::Full(WorkspaceFullDocumentDiagnosticReport {
        uri,
        version: None,
        full_document_diagnostic_report: FullDocumentDiagnosticReport {
            result_id,
            items: Vec::new(),
        },
    })
}

#[cfg(test)]
pub(crate) fn workspace_diagnostic_result_with_ticket_for_tests(
    state: &ServerState,
    params: WorkspaceDiagnosticParams,
    request_ticket: u64,
) -> JsonRpcResult<WorkspaceDiagnosticReportResult> {
    workspace_diagnostic_with_ticket(state, params, request_ticket)
}

pub(crate) fn collect_diagnostics_with_ticket(
    state: &ServerState,
    uri: &Url,
    content: &str,
    file_id: FileId,
    request_ticket: Option<u64>,
) -> Vec<Diagnostic> {
    let is_cancelled =
        request_ticket.is_some_and(|ticket| state.semantic_request_cancelled(ticket));
    if is_cancelled {
        return Vec::new();
    }

    if is_config_uri(uri) {
        return config_file_diagnostics(state, uri, content);
    }

    // HMI Builder page files are TOML, not Structured Text (specification 39, §15).
    if is_hmi_toml_uri(uri) {
        return Vec::new();
    }

    let parsed = parse(content);
    // The parse errors as every check reports them (trust_hir::diagnostics::syntax_diagnostics).
    let mut diagnostics: Vec<Diagnostic> = syntax_diagnostics(content, parsed.errors())
        .into_iter()
        .map(|diagnostic| Diagnostic {
            range: Range {
                start: offset_to_position(content, diagnostic.range.start().into()),
                end: offset_to_position(content, diagnostic.range.end().into()),
            },
            severity: Some(DiagnosticSeverity::ERROR),
            code: Some(NumberOrString::String(diagnostic.code.code().to_string())),
            source: Some("truST".to_string()),
            message: diagnostic.message,
            ..Default::default()
        })
        .collect();

    let semantic = state.with_database(|db| {
        if request_ticket.is_some_and(|ticket| state.semantic_request_cancelled(ticket)) {
            Vec::new()
        } else {
            trust_ide::diagnostics::collect_diagnostics(db, file_id)
        }
    });

    if request_ticket.is_some_and(|ticket| state.semantic_request_cancelled(ticket)) {
        return diagnostics;
    }

    for diag in semantic {
        let range = Range {
            start: offset_to_position(content, diag.range.start().into()),
            end: offset_to_position(content, diag.range.end().into()),
        };
        let severity = match diag.severity {
            HirSeverity::Error => DiagnosticSeverity::ERROR,
            HirSeverity::Warning => DiagnosticSeverity::WARNING,
            HirSeverity::Info => DiagnosticSeverity::INFORMATION,
            HirSeverity::Hint => DiagnosticSeverity::HINT,
        };
        let related_information = if diag.related.is_empty() {
            None
        } else {
            Some(
                diag.related
                    .into_iter()
                    .map(|rel| DiagnosticRelatedInformation {
                        location: Location {
                            uri: uri.clone(),
                            range: Range {
                                start: offset_to_position(content, rel.range.start().into()),
                                end: offset_to_position(content, rel.range.end().into()),
                            },
                        },
                        message: rel.message,
                    })
                    .collect(),
            )
        };

        diagnostics.push(Diagnostic {
            range,
            severity: Some(severity),
            code: Some(NumberOrString::String(diag.code.code().to_string())),
            source: Some("truST".to_string()),
            message: diag.message,
            related_information,
            ..Default::default()
        });
    }

    let scope = state.diagnostic_scope_for_uri(uri);
    let config = scope.as_ref().map(|scope| &scope.config);
    if let Some(config) = config {
        diagnostics.extend(collect_external_diagnostics(config, uri));
    }
    // A block that lacks a member its pair's faceplate needs (specification 39, §8.6).
    diagnostics.extend(hmi_pair_diagnostics(state, uri, content, file_id));
    // A socket block's literal address that `runtime.toml` does not allow (specification 49 §8
    // item 5).
    diagnostics.extend(socket_literal_diagnostics(state, uri, content, file_id));

    let learner_context = build_learner_context(state, file_id);
    let library_surface = scope.as_ref().is_some_and(|scope| scope.library_surface);
    apply_diagnostic_filters(config, library_surface, &mut diagnostics);
    apply_diagnostic_overrides(config, &mut diagnostics);
    attach_explainers(
        state,
        uri,
        content,
        Some(&learner_context),
        &mut diagnostics,
    );
    diagnostics
}

/// The diagnostics of a configuration file (`trust-lsp.toml`), as the editor shows them and
/// `trust-lsp check` reports them (specification 14 §7.7): the configuration's issues, filtered,
/// overridden and explained like every other diagnostic.
pub(crate) fn config_file_diagnostics(
    state: &ServerState,
    uri: &Url,
    content: &str,
) -> Vec<Diagnostic> {
    let mut diagnostics = collect_config_diagnostics(state, uri, content, None);
    let config = state.workspace_config_for_uri(uri);
    apply_diagnostic_filters(config.as_ref(), false, &mut diagnostics);
    apply_diagnostic_overrides(config.as_ref(), &mut diagnostics);
    attach_explainers(state, uri, content, None, &mut diagnostics);
    diagnostics
}

#[cfg(test)]
pub(crate) fn collect_diagnostics_with_ticket_for_tests(
    state: &ServerState,
    uri: &Url,
    content: &str,
    file_id: FileId,
    request_ticket: u64,
) -> Vec<Diagnostic> {
    collect_diagnostics_with_ticket(state, uri, content, file_id, Some(request_ticket))
}

include!("diagnostics/collection_and_filters.rs");
include!("diagnostics/mapping_and_explainers.rs");
include!("diagnostics/config_and_tests.rs");
include!("diagnostics/hmi_pairs.rs");
include!("diagnostics/socket_literals.rs");
