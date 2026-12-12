//! The server keeps a configuration document apart from the sources (specification 14 §6.6.12):
//! its notifications reach the configuration documents, hover describes it, and no Structured Text
//! feature reads it, also not from disk.

use std::fs;
use std::path::Path;

use tower_lsp::lsp_types::*;
use tower_lsp::LanguageServer;

use super::StLanguageServer;
use crate::test_support::test_client;

const RUNTIME_TOML: &str = "[runtime.mesh]\nconnect = [\"tcp/10.0.0.2:5200\"]\n";

const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";

const IO_TOML: &str = "[[io.drivers]]\nname = \"loopback\"\n";

fn server() -> StLanguageServer {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    server
}

/// A new folder holding `runtime.toml` and `src/Main.st`, and the URIs of both.
fn project() -> (Url, Url) {
    let folder = trust_test_support::unique_temp_path("config-documents");
    fs::create_dir_all(folder.join("src")).expect("the project folder");
    let write = |path: &Path, text: &str| {
        fs::write(path, text).expect("a project file");
        Url::from_file_path(path).expect("a file URI")
    };
    (
        write(&folder.join("runtime.toml"), RUNTIME_TOML),
        write(&folder.join("src").join("Main.st"), MAIN),
    )
}

fn opened(uri: &Url, language: &str, text: &str) -> DidOpenTextDocumentParams {
    DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: language.into(),
            version: 1,
            text: text.into(),
        },
    }
}

fn document(uri: &Url) -> TextDocumentIdentifier {
    TextDocumentIdentifier { uri: uri.clone() }
}

/// The first line of the hover at `line`, `character`.
async fn hover(server: &StLanguageServer, uri: &Url, line: u32, character: u32) -> Option<String> {
    let hover = server
        .hover(HoverParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: document(uri),
                position: Position::new(line, character),
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("a hover answer")?;
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    markup.value.lines().next().map(str::to_owned)
}

/// An open `runtime.toml` has a hover from its settings' descriptions, and the Structured Text
/// features answer nothing for it: it is not among the sources; it has no symbols, semantic
/// tokens, formatting, signature help, definition, references, rename, code actions, folding or
/// links; its completion offers the settings of its section, from the same descriptions, here the
/// mesh's in place of `connect`, each written as its name alone before the `=` that follows; its
/// diagnostics are the runtime's refusal of its text alone (specification 14 §6.6.12), here of a
/// file without the required `[runtime.control]`; and it is not read from disk as a source either.
/// Wrong behaviour caught: the file parsed as Structured Text, so that its keys show as syntax
/// errors and symbols, or Structured Text's keywords offered in it.
#[tokio::test]
async fn an_open_runtime_toml_is_described_and_no_source_feature_reads_it() {
    let server = server();
    let (runtime_toml, main) = project();
    server
        .did_open(opened(&runtime_toml, "toml", RUNTIME_TOML))
        .await;

    assert!(server.state.get_document(&runtime_toml).is_none());
    assert_eq!(
        hover(&server, &runtime_toml, 1, 0).await,
        Some("**`runtime.mesh.connect`** · list of texts · optional".into())
    );
    let symbols = server
        .document_symbol(DocumentSymbolParams {
            text_document: document(&runtime_toml),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a symbols answer");
    assert!(symbols.is_none());
    let tokens = server
        .semantic_tokens_full(SemanticTokensParams {
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            text_document: document(&runtime_toml),
        })
        .await
        .expect("a semantic tokens answer");
    assert!(tokens.is_none());
    let edits = server
        .formatting(DocumentFormattingParams {
            text_document: document(&runtime_toml),
            options: FormattingOptions {
                tab_size: 4,
                insert_spaces: true,
                ..FormattingOptions::default()
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("a formatting answer");
    assert!(edits.is_none());
    let at = || TextDocumentPositionParams {
        text_document: document(&runtime_toml),
        position: Position::new(1, 0),
    };
    let completion = server
        .completion(CompletionParams {
            text_document_position: at(),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        })
        .await
        .expect("a completion answer");
    let Some(CompletionResponse::Array(items)) = completion else {
        panic!("the mesh's settings, not {completion:?}");
    };
    let written: Vec<(&str, Option<String>)> = items
        .iter()
        .map(|item| {
            let edit = match &item.text_edit {
                Some(CompletionTextEdit::Edit(edit)) => Some(edit.new_text.clone()),
                _ => None,
            };
            (item.label.as_str(), edit)
        })
        .collect();
    let names = [
        "auth_token",
        "connect",
        "enabled",
        "listen",
        "plugin_versions",
        "publish",
        "role",
        "subscribe",
        "tls",
        "zenohd_version",
    ];
    assert_eq!(
        written,
        names
            .iter()
            .map(|name| (*name, Some((*name).to_owned())))
            .collect::<Vec<_>>()
    );
    let signature = server
        .signature_help(SignatureHelpParams {
            context: None,
            text_document_position_params: at(),
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("a signature help answer");
    assert!(signature.is_none());
    let definition = server
        .goto_definition(GotoDefinitionParams {
            text_document_position_params: at(),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a definition answer");
    assert!(definition.is_none());
    let references = server
        .references(ReferenceParams {
            text_document_position: at(),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: ReferenceContext {
                include_declaration: true,
            },
        })
        .await
        .expect("a references answer");
    assert!(references.is_none());
    let rename = server
        .rename(RenameParams {
            text_document_position: at(),
            new_name: "peers".into(),
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("a rename answer");
    assert!(rename.is_none());
    let actions = server
        .code_action(CodeActionParams {
            text_document: document(&runtime_toml),
            range: Range::new(Position::new(1, 0), Position::new(1, 7)),
            context: CodeActionContext::default(),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a code actions answer");
    assert!(actions.is_none());
    let folding = server
        .folding_range(FoldingRangeParams {
            text_document: document(&runtime_toml),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a folding answer");
    assert!(folding.is_none());
    let links = server
        .document_link(DocumentLinkParams {
            text_document: document(&runtime_toml),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a links answer");
    assert!(links.is_none());
    let report = server
        .diagnostic(DocumentDiagnosticParams {
            text_document: document(&runtime_toml),
            identifier: None,
            previous_result_id: None,
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a diagnostics answer");
    let DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(full)) = report
    else {
        panic!("a full diagnostics report");
    };
    let found: Vec<_> = full
        .full_document_diagnostic_report
        .items
        .iter()
        .map(|diagnostic| (diagnostic.code.clone(), diagnostic.message.as_str()))
        .collect();
    assert_eq!(
        found,
        [(
            Some(NumberOrString::String("config.runtime".into())),
            "missing field `control`"
        )]
    );

    assert!(server.state.ensure_document(&runtime_toml).is_none());
    assert!(server.state.get_document(&runtime_toml).is_none());
    assert!(server.state.ensure_document(&main).is_some());
}

/// The client's changes, saves and close of a `runtime.toml` reach its hover and nothing else: a
/// key typed after it opened is described, and after the close nothing is. Wrong behaviour caught:
/// a change applied to a source that does not exist, or a hover from the text as it opened.
#[tokio::test]
async fn changes_saves_and_close_of_a_runtime_toml_reach_its_hover() {
    let server = server();
    let (runtime_toml, _) = project();
    server
        .did_open(opened(&runtime_toml, "toml", RUNTIME_TOML))
        .await;
    server
        .did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: runtime_toml.clone(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: Some(Range::new(Position::new(1, 0), Position::new(1, 0))),
                range_length: None,
                text: "enabled = true\n".into(),
            }],
        })
        .await;
    assert_eq!(
        hover(&server, &runtime_toml, 1, 0).await,
        Some("**`runtime.mesh.enabled`** · `true` or `false` · optional".into())
    );
    server
        .did_save(DidSaveTextDocumentParams {
            text_document: document(&runtime_toml),
            text: None,
        })
        .await;
    assert!(server.state.get_document(&runtime_toml).is_none());
    server
        .did_close(DidCloseTextDocumentParams {
            text_document: document(&runtime_toml),
        })
        .await;
    assert_eq!(hover(&server, &runtime_toml, 1, 0).await, None);
}

/// An `io.toml` is a configuration document as `runtime.toml` is: a request that loads it from
/// disk does not make it a source, it does not open as one, and its hover describes it from
/// `io.toml`'s own settings. Wrong behaviour caught: `io.toml` parsed as Structured Text, so that
/// its keys show as syntax errors, or described from `runtime.toml`'s settings.
#[tokio::test]
async fn an_open_io_toml_is_described_and_is_no_source() {
    let server = server();
    let folder = trust_test_support::unique_temp_path("config-documents-io");
    fs::create_dir_all(&folder).expect("the project folder");
    let path = folder.join("io.toml");
    fs::write(&path, IO_TOML).expect("io.toml");
    let io_toml = Url::from_file_path(&path).expect("a file URI");

    assert!(server.state.ensure_document(&io_toml).is_none());
    server.did_open(opened(&io_toml, "toml", IO_TOML)).await;
    assert!(server.state.get_document(&io_toml).is_none());
    assert_eq!(
        hover(&server, &io_toml, 1, 0).await,
        Some("**`io.drivers[].name`** · text · required".into())
    );
}

/// A Structured Text source still opens as a source beside a configuration document. Wrong
/// behaviour caught: every document routed away from the analysis.
#[tokio::test]
async fn a_source_still_opens_as_a_source() {
    let server = server();
    let (runtime_toml, main) = project();
    server
        .did_open(opened(&runtime_toml, "toml", RUNTIME_TOML))
        .await;
    server
        .did_open(opened(&main, "structured-text", MAIN))
        .await;
    assert!(server.state.get_document(&main).is_some());
    assert!(server.state.get_document(&runtime_toml).is_none());
}
