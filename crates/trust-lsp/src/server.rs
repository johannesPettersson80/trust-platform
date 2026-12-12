//! The language server: the LSP requests and notifications of [`StLanguageServer`].

use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::request::{
    GotoDeclarationParams, GotoDeclarationResponse, GotoImplementationParams,
    GotoImplementationResponse, GotoTypeDefinitionParams, GotoTypeDefinitionResponse,
};
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};
use tracing::info;

use crate::config_documents::{self, ConfigDocuments};
use crate::handlers;
use crate::handlers::HMI_BUILDER_COMMANDS;
use crate::handlers::PROJECT_COMMANDS;
use crate::handlers::RUN_TARGET_COMMANDS;
use crate::handlers::VISUAL_COMMANDS;
use crate::handlers::{DEVICES_COMMANDS, EXECUTE_COMMANDS, HMI_AGENT_RUN_JOURNEY_COMMAND};
use crate::state::ServerState;
use crate::telemetry::TelemetryEvent;

/// The main language server struct.
pub struct StLanguageServer {
    /// LSP client for sending notifications.
    client: Client,
    /// Server state.
    state: Arc<ServerState>,
    /// The open configuration documents, kept apart from the sources (specification 14 §6.6.12).
    config_documents: ConfigDocuments,
}

impl StLanguageServer {
    /// Creates a new language server instance.
    pub fn new(client: Client) -> Self {
        Self {
            client,
            state: Arc::new(ServerState::new()),
            config_documents: ConfigDocuments::default(),
        }
    }

    /// Publishes the diagnostics of the configuration document `uri` to a client that does not pull
    /// them, as for a source, while it is open, and none once it closes (specification 14
    /// §6.6.12): the project's settings file's configuration warnings, the runtime's refusal of a
    /// file that the runtime checks and the underlines of its names of variables. Nothing for any
    /// other configuration document.
    async fn publish_config_document(&self, uri: &Url) {
        if self.state.use_pull_diagnostics() {
            return;
        }
        if config_documents::is_checked_by_runtime(uri) {
            let diagnostics = self
                .checked_document_diagnostics(uri)
                .await
                .map(|(_, diagnostics)| diagnostics)
                .unwrap_or_default();
            self.client
                .publish_diagnostics(uri.clone(), diagnostics, None)
                .await;
            return;
        }
        if !config_documents::is_settings_file(uri) {
            return;
        }
        self.state.wait_for_index_first_pass().await;
        let diagnostics = self
            .config_documents
            .settings_file_text(uri)
            .map(|text| handlers::config_file_diagnostics(&self.state, uri, &text))
            .unwrap_or_default();
        self.client
            .publish_diagnostics(uri.clone(), diagnostics, None)
            .await;
    }

    /// The text of an open configuration document that the runtime checks and its diagnostics:
    /// the runtime's refusal of the text, and the underlines of its names of variables of the
    /// program, once the project's sources are read (specification 25 §12.3, §12.6). `None` for
    /// any other document.
    async fn checked_document_diagnostics(&self, uri: &Url) -> Option<(String, Vec<Diagnostic>)> {
        if self.config_documents.names_variables(uri) {
            self.state.wait_for_index_first_pass().await;
        }
        let (text, mut diagnostics) = self.config_documents.refusal_diagnostics(uri)?;
        let names = config_documents::program_names(uri, &text);
        diagnostics.extend(handlers::config_name_diagnostics(&self.state, uri, &names));
        Some((text, diagnostics))
    }

    /// Publishes the diagnostics of each open configuration document that names a variable of the
    /// program again to a client that does not pull them, after a change of the sources, which its
    /// underlines rest on as well as on its text (specification 25 §12.6).
    async fn publish_open_naming_documents(&self) {
        for uri in self.config_documents.open_naming_documents() {
            self.publish_config_document(&uri).await;
        }
    }

    /// Publishes the diagnostics of each open settings file again to a client that does not pull
    /// them, after a change of the files on disk or of the editor's settings, which its warnings
    /// rest on as well as on its text.
    async fn publish_open_settings_files(&self) {
        for uri in self.config_documents.open_settings_files() {
            self.publish_config_document(&uri).await;
        }
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for StLanguageServer {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        info!("ST Language Server initializing");

        let progress_supported = params
            .capabilities
            .window
            .as_ref()
            .and_then(|window| window.work_done_progress)
            .unwrap_or(false);
        self.state.set_work_done_progress(progress_supported);
        let diagnostic_refresh_supported = params
            .capabilities
            .workspace
            .as_ref()
            .and_then(|workspace| workspace.diagnostic.as_ref())
            .and_then(|diagnostic| diagnostic.refresh_support)
            .unwrap_or(false);
        let diagnostic_pull_supported = params
            .capabilities
            .workspace
            .as_ref()
            .and_then(|workspace| workspace.diagnostic.as_ref())
            .is_some();
        let use_pull_diagnostics = diagnostic_pull_supported && diagnostic_refresh_supported;
        self.state
            .set_diagnostic_refresh_supported(diagnostic_refresh_supported);
        self.state
            .set_diagnostic_pull_supported(use_pull_diagnostics);
        let semantic_tokens_refresh_supported = params
            .capabilities
            .workspace
            .as_ref()
            .and_then(|workspace| workspace.semantic_tokens.as_ref())
            .and_then(|semantic_tokens| semantic_tokens.refresh_support)
            .unwrap_or(false);
        self.state
            .set_semantic_tokens_refresh_supported(semantic_tokens_refresh_supported);

        let mut workspace_folders = Vec::new();
        if let Some(folders) = params.workspace_folders {
            workspace_folders.extend(folders.into_iter().map(|folder| folder.uri));
        } else if let Some(root_uri) = params.root_uri {
            workspace_folders.push(root_uri);
        }

        if !workspace_folders.is_empty() {
            info!("Workspace folders: {:?}", workspace_folders);
            self.state.set_workspace_folders(workspace_folders);
        }

        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                position_encoding: Some(PositionEncodingKind::UTF16),
                // Text document sync - incremental updates
                text_document_sync: Some(TextDocumentSyncCapability::Options(
                    TextDocumentSyncOptions {
                        open_close: Some(true),
                        change: Some(TextDocumentSyncKind::INCREMENTAL),
                        save: Some(TextDocumentSyncSaveOptions::SaveOptions(SaveOptions {
                            include_text: Some(true),
                        })),
                        ..Default::default()
                    },
                )),

                // Hover support
                hover_provider: Some(HoverProviderCapability::Simple(true)),

                // Completion support
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some(vec![
                        ".".to_string(),
                        ":".to_string(),
                        "#".to_string(),
                    ]),
                    resolve_provider: Some(true),
                    ..Default::default()
                }),

                execute_command_provider: Some(ExecuteCommandOptions {
                    commands: EXECUTE_COMMANDS
                        .iter()
                        .copied()
                        .chain(DEVICES_COMMANDS)
                        .chain(VISUAL_COMMANDS)
                        .chain(PROJECT_COMMANDS)
                        .chain(RUN_TARGET_COMMANDS)
                        .chain(HMI_BUILDER_COMMANDS)
                        .map(str::to_owned)
                        .collect(),
                    ..Default::default()
                }),

                // Signature help
                signature_help_provider: Some(SignatureHelpOptions {
                    trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
                    retrigger_characters: Some(vec![",".to_string()]),
                    ..Default::default()
                }),

                // Go to definition
                definition_provider: Some(OneOf::Left(true)),

                // Go to declaration
                declaration_provider: Some(DeclarationCapability::Simple(true)),

                // Go to type definition
                type_definition_provider: Some(TypeDefinitionProviderCapability::Simple(true)),

                // Go to implementation
                implementation_provider: Some(ImplementationProviderCapability::Simple(true)),

                // Find references
                references_provider: Some(OneOf::Left(true)),

                // Document highlight
                document_highlight_provider: Some(OneOf::Left(true)),

                // Document symbols (outline)
                document_symbol_provider: Some(OneOf::Left(true)),

                // Workspace symbols
                workspace_symbol_provider: Some(OneOf::Left(true)),

                // Code actions
                code_action_provider: Some(CodeActionProviderCapability::Simple(true)),

                // Pull diagnostics (only when refresh is supported)
                diagnostic_provider: use_pull_diagnostics.then_some(
                    DiagnosticServerCapabilities::Options(DiagnosticOptions {
                        identifier: Some("truST".to_string()),
                        inter_file_dependencies: true,
                        workspace_diagnostics: true,
                        work_done_progress_options: Default::default(),
                    }),
                ),

                // Code lens
                code_lens_provider: Some(CodeLensOptions {
                    resolve_provider: Some(false),
                }),

                // Call hierarchy
                call_hierarchy_provider: Some(CallHierarchyServerCapability::Simple(true)),

                // Rename
                rename_provider: Some(OneOf::Right(RenameOptions {
                    prepare_provider: Some(true),
                    work_done_progress_options: Default::default(),
                })),

                // Semantic tokens
                semantic_tokens_provider: Some(
                    SemanticTokensServerCapabilities::SemanticTokensOptions(
                        SemanticTokensOptions {
                            legend: SemanticTokensLegend {
                                token_types: vec![
                                    SemanticTokenType::KEYWORD,
                                    SemanticTokenType::TYPE,
                                    SemanticTokenType::VARIABLE,
                                    SemanticTokenType::PROPERTY,
                                    SemanticTokenType::METHOD,
                                    SemanticTokenType::FUNCTION,
                                    SemanticTokenType::PARAMETER,
                                    SemanticTokenType::NUMBER,
                                    SemanticTokenType::STRING,
                                    SemanticTokenType::COMMENT,
                                    SemanticTokenType::OPERATOR,
                                    SemanticTokenType::ENUM_MEMBER,
                                    SemanticTokenType::NAMESPACE,
                                ],
                                token_modifiers: vec![
                                    SemanticTokenModifier::DECLARATION,
                                    SemanticTokenModifier::DEFINITION,
                                    SemanticTokenModifier::READONLY,
                                    SemanticTokenModifier::STATIC,
                                    SemanticTokenModifier::MODIFICATION,
                                ],
                            },
                            full: Some(SemanticTokensFullOptions::Delta { delta: Some(true) }),
                            range: Some(true),
                            ..Default::default()
                        },
                    ),
                ),

                // Document formatting
                document_formatting_provider: Some(OneOf::Left(true)),

                // Range formatting
                document_range_formatting_provider: Some(OneOf::Left(true)),

                // On-type formatting
                document_on_type_formatting_provider: Some(DocumentOnTypeFormattingOptions {
                    first_trigger_character: ";".to_string(),
                    more_trigger_character: Some(vec!["\n".to_string()]),
                }),

                // Folding ranges
                folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true)),

                // Selection ranges
                selection_range_provider: Some(SelectionRangeProviderCapability::Simple(true)),

                // Linked editing ranges
                linked_editing_range_provider: Some(LinkedEditingRangeServerCapabilities::Simple(
                    true,
                )),

                // Document links
                document_link_provider: Some(DocumentLinkOptions {
                    resolve_provider: Some(false),
                    work_done_progress_options: Default::default(),
                }),

                // Inlay hints
                inlay_hint_provider: Some(OneOf::Right(InlayHintServerCapabilities::Options(
                    InlayHintOptions {
                        resolve_provider: Some(false),
                        work_done_progress_options: Default::default(),
                    },
                ))),

                inline_value_provider: Some(OneOf::Right(InlineValueServerCapabilities::Options(
                    InlineValueOptions {
                        work_done_progress_options: Default::default(),
                    },
                ))),

                // Workspace file operations
                // The client tells the server which workspace folders it adds and removes
                // (specification 14 §7.6).
                workspace: Some(WorkspaceServerCapabilities {
                    workspace_folders: Some(WorkspaceFoldersServerCapabilities {
                        supported: Some(true),
                        change_notifications: Some(OneOf::Left(true)),
                    }),
                    file_operations: Some(WorkspaceFileOperationsServerCapabilities {
                        will_rename: Some(FileOperationRegistrationOptions {
                            filters: vec![
                                FileOperationFilter {
                                    scheme: Some("file".to_string()),
                                    pattern: FileOperationPattern {
                                        glob: "**/*.st".to_string(),
                                        matches: Some(FileOperationPatternKind::File),
                                        options: Some(FileOperationPatternOptions {
                                            ignore_case: Some(true),
                                        }),
                                    },
                                },
                                FileOperationFilter {
                                    scheme: Some("file".to_string()),
                                    pattern: FileOperationPattern {
                                        glob: "**/*.pou".to_string(),
                                        matches: Some(FileOperationPatternKind::File),
                                        options: Some(FileOperationPatternOptions {
                                            ignore_case: Some(true),
                                        }),
                                    },
                                },
                            ],
                        }),
                        did_rename: Some(FileOperationRegistrationOptions {
                            filters: vec![
                                FileOperationFilter {
                                    scheme: Some("file".to_string()),
                                    pattern: FileOperationPattern {
                                        glob: "**/*.st".to_string(),
                                        matches: Some(FileOperationPatternKind::File),
                                        options: Some(FileOperationPatternOptions {
                                            ignore_case: Some(true),
                                        }),
                                    },
                                },
                                FileOperationFilter {
                                    scheme: Some("file".to_string()),
                                    pattern: FileOperationPattern {
                                        glob: "**/*.pou".to_string(),
                                        matches: Some(FileOperationPatternKind::File),
                                        options: Some(FileOperationPatternOptions {
                                            ignore_case: Some(true),
                                        }),
                                    },
                                },
                            ],
                        }),
                        ..Default::default()
                    }),
                }),

                // Type hierarchy (keep experimental for clients that still read it), and the
                // credentials that cross the channel (specification 25 §6.4).
                experimental: Some(json!({
                    "typeHierarchyProvider": true,
                    "credentials": handlers::credentials::announcement(),
                })),

                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "trust-lsp".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _params: InitializedParams) {
        info!("ST Language Server initialized");
        self.client
            .log_message(MessageType::INFO, "ST Language Server initialized!")
            .await;
        handlers::register_file_watchers(&self.client).await;
        handlers::register_type_hierarchy(&self.client).await;
        handlers::register_config_documents(&self.client).await;
        handlers::index_workspace_background_with_refresh(
            self.client.clone(),
            Arc::clone(&self.state),
        );
    }

    async fn shutdown(&self) -> Result<()> {
        info!("ST Language Server shutting down");
        self.state.flush_telemetry();
        crate::lifecycle::record_shutdown();
        Ok(())
    }

    async fn did_change_configuration(&self, params: DidChangeConfigurationParams) {
        handlers::did_change_configuration(&self.state, params);
        handlers::refresh_diagnostics(&self.client, &self.state).await;
        handlers::refresh_semantic_tokens(&self.client, &self.state).await;
        self.publish_open_settings_files().await;
        self.publish_open_naming_documents().await;
    }

    // =========================================================================
    // Document Synchronization
    // =========================================================================

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        if self.config_documents.open(&params.text_document) {
            self.publish_config_document(&params.text_document.uri)
                .await;
            return;
        }
        let uri = params.text_document.uri.clone();
        handlers::did_open(&self.client, &self.state, params).await;
        self.publish_open_naming_documents().await;
        // A project folder whose config file the file watcher missed forms when one of its
        // documents opens (specification 14 §7.6).
        handlers::form_unseen_project(self.client.clone(), Arc::clone(&self.state), uri);
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        if self.config_documents.change(&params) {
            self.publish_config_document(&params.text_document.uri)
                .await;
            return;
        }
        handlers::did_change(&self.client, &self.state, params).await;
        self.publish_open_naming_documents().await;
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        if config_documents::is_config_document(&params.text_document.uri) {
            return;
        }
        handlers::did_save(&self.client, &self.state, params).await;
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        if self.config_documents.close(&params.text_document.uri) {
            self.publish_config_document(&params.text_document.uri)
                .await;
            return;
        }
        handlers::did_close(&self.client, &self.state, params).await;
        self.publish_open_naming_documents().await;
    }

    async fn did_change_workspace_folders(&self, params: DidChangeWorkspaceFoldersParams) {
        handlers::did_change_workspace_folders(&self.client, &self.state, params).await;
        self.publish_open_naming_documents().await;
    }

    async fn did_change_watched_files(&self, params: DidChangeWatchedFilesParams) {
        handlers::did_change_watched_files(&self.client, &self.state, params).await;
        self.publish_open_settings_files().await;
        self.publish_open_naming_documents().await;
    }

    async fn did_rename_files(&self, params: RenameFilesParams) {
        handlers::did_rename_files(&self.client, &self.state, params).await;
    }

    async fn diagnostic(
        &self,
        params: DocumentDiagnosticParams,
    ) -> Result<DocumentDiagnosticReportResult> {
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        // Without this wait, a pull-mode client polling immediately after did_open
        // would receive diagnostics computed before the workspace index has loaded
        // sibling files (e.g. Types.st), surfacing as false-positive `cannot resolve
        // type` errors.
        self.state.wait_for_index_first_pass().await;
        let result = if let Some(text) = self.config_documents.settings_file_text(&uri) {
            handlers::settings_file_diagnostic_result(&self.state, params, &text)?
        } else if let Some((text, diagnostics)) = self.checked_document_diagnostics(&uri).await {
            handlers::config_document_diagnostic_result(&self.state, params, &text, diagnostics)?
        } else {
            handlers::document_diagnostic_result(&self.state, params)?
        };
        self.state
            .record_telemetry(TelemetryEvent::Diagnostic, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn workspace_diagnostic(
        &self,
        params: WorkspaceDiagnosticParams,
    ) -> Result<WorkspaceDiagnosticReportResult> {
        let start = Instant::now();
        self.state.wait_for_index_first_pass().await;
        let result = self
            .state
            .run_background(async { handlers::workspace_diagnostic(&self.state, params) })
            .await?;
        self.state
            .record_telemetry(TelemetryEvent::WorkspaceDiagnostic, start.elapsed(), None);
        Ok(result)
    }

    async fn will_rename_files(&self, params: RenameFilesParams) -> Result<Option<WorkspaceEdit>> {
        Ok(handlers::will_rename_files(&self.state, params))
    }

    // =========================================================================
    // Language Features
    // =========================================================================

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .clone();
        if config_documents::is_config_document(&uri) {
            let position = params.text_document_position_params.position;
            // A variable's name shows its declaration's hover (specification 25 §12.6).
            if let Some((name, range)) = self.config_documents.program_name_at(&uri, position) {
                self.state.wait_for_index_first_pass().await;
                if let Some(hover) = handlers::config_name_hover(&self.state, &uri, &name, range) {
                    return Ok(Some(hover));
                }
            }
            return Ok(self.config_documents.hover(&uri, position));
        }
        self.state.wait_for_index_first_pass().await;
        let start = Instant::now();
        let result = handlers::hover(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::Hover, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let uri = params.text_document_position.text_document.uri.clone();
        if config_documents::is_config_document(&uri) {
            let position = params.text_document_position.position;
            return Ok(self
                .config_documents
                .completion(&uri, position)
                .map(CompletionResponse::Array));
        }
        self.state.wait_for_index_first_pass().await;
        let start = Instant::now();
        let result = handlers::completion(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::Completion, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn completion_resolve(&self, item: CompletionItem) -> Result<CompletionItem> {
        Ok(handlers::completion_resolve(&self.state, item))
    }

    async fn signature_help(&self, params: SignatureHelpParams) -> Result<Option<SignatureHelp>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .clone();
        let start = Instant::now();
        let result = handlers::signature_help(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::SignatureHelp, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .clone();
        if config_documents::is_config_document(&uri) {
            // A variable's name goes to its declaration (specification 25 §12.6).
            let position = params.text_document_position_params.position;
            return Ok(self
                .config_documents
                .program_name_at(&uri, position)
                .and_then(|(name, _)| handlers::config_name_definition(&self.state, &uri, &name))
                .map(GotoDefinitionResponse::Scalar));
        }
        let start = Instant::now();
        let result = handlers::goto_definition(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::Definition, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn goto_declaration(
        &self,
        params: GotoDeclarationParams,
    ) -> Result<Option<GotoDeclarationResponse>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .clone();
        let start = Instant::now();
        let result = handlers::goto_declaration(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::Declaration, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn goto_type_definition(
        &self,
        params: GotoTypeDefinitionParams,
    ) -> Result<Option<GotoTypeDefinitionResponse>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .clone();
        let start = Instant::now();
        let result = handlers::goto_type_definition(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::TypeDefinition, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn goto_implementation(
        &self,
        params: GotoImplementationParams,
    ) -> Result<Option<GotoImplementationResponse>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .clone();
        let start = Instant::now();
        let result = handlers::goto_implementation(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::Implementation, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params.text_document_position.text_document.uri.clone();
        let start = Instant::now();
        let result = self
            .state
            .run_background(handlers::references_with_progress(
                &self.client,
                &self.state,
                params,
            ))
            .await;
        self.state
            .record_telemetry(TelemetryEvent::References, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn document_highlight(
        &self,
        params: DocumentHighlightParams,
    ) -> Result<Option<Vec<DocumentHighlight>>> {
        Ok(handlers::document_highlight(&self.state, params))
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::document_symbol(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::DocumentSymbol, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn symbol(
        &self,
        params: WorkspaceSymbolParams,
    ) -> Result<Option<Vec<SymbolInformation>>> {
        self.state.wait_for_index_first_pass().await;
        let start = Instant::now();
        let result = self
            .state
            .run_background(handlers::workspace_symbol_with_progress(
                &self.client,
                &self.state,
                params,
            ))
            .await;
        self.state
            .record_telemetry(TelemetryEvent::WorkspaceSymbol, start.elapsed(), None);
        Ok(result)
    }

    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::code_action(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::CodeAction, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn execute_command(&self, params: ExecuteCommandParams) -> Result<Option<Value>> {
        // The namespace move applies its edit through the client, the Devices & Connections
        // commands hand their work to their own blocking thread (design §1.5), and a simulator
        // journey runs on a thread of its own and tells the client its end (specification 43, AT-08).
        if params.command == "trust-lsp.moveNamespace"
            || params.command == HMI_AGENT_RUN_JOURNEY_COMMAND
            || DEVICES_COMMANDS.contains(&params.command.as_str())
        {
            return Ok(handlers::execute_command(&self.client, &self.state, params).await);
        }
        let state = Arc::clone(&self.state);
        tokio::task::spawn_blocking(move || {
            let _trace = trust_hir::timing::CompilerStage::new("lsp.command", 1);
            if trust_hir::timing::enabled() {
                tracing::info!(target: "trust::compiler_timing", event = "request", command = %params.command);
            }
            handlers::execute_read_command(&state, params)
        })
            .await
            .map_err(|error| tower_lsp::jsonrpc::Error {
                code: tower_lsp::jsonrpc::ErrorCode::InternalError,
                message: format!("Command worker failed: {error}").into(),
                data: None,
            })
    }

    async fn code_lens(&self, params: CodeLensParams) -> Result<Option<Vec<CodeLens>>> {
        Ok(handlers::code_lens(&self.state, params))
    }

    async fn prepare_call_hierarchy(
        &self,
        params: CallHierarchyPrepareParams,
    ) -> Result<Option<Vec<CallHierarchyItem>>> {
        self.state.wait_for_index_first_pass().await;
        Ok(handlers::prepare_call_hierarchy(&self.state, params))
    }

    async fn incoming_calls(
        &self,
        params: CallHierarchyIncomingCallsParams,
    ) -> Result<Option<Vec<CallHierarchyIncomingCall>>> {
        self.state.wait_for_index_first_pass().await;
        Ok(handlers::incoming_calls(&self.state, params))
    }

    async fn outgoing_calls(
        &self,
        params: CallHierarchyOutgoingCallsParams,
    ) -> Result<Option<Vec<CallHierarchyOutgoingCall>>> {
        self.state.wait_for_index_first_pass().await;
        Ok(handlers::outgoing_calls(&self.state, params))
    }

    async fn prepare_type_hierarchy(
        &self,
        params: TypeHierarchyPrepareParams,
    ) -> Result<Option<Vec<TypeHierarchyItem>>> {
        self.state.wait_for_index_first_pass().await;
        Ok(handlers::prepare_type_hierarchy(&self.state, params))
    }

    async fn supertypes(
        &self,
        params: TypeHierarchySupertypesParams,
    ) -> Result<Option<Vec<TypeHierarchyItem>>> {
        self.state.wait_for_index_first_pass().await;
        Ok(handlers::type_hierarchy_supertypes(&self.state, params))
    }

    async fn subtypes(
        &self,
        params: TypeHierarchySubtypesParams,
    ) -> Result<Option<Vec<TypeHierarchyItem>>> {
        self.state.wait_for_index_first_pass().await;
        Ok(handlers::type_hierarchy_subtypes(&self.state, params))
    }

    async fn rename(&self, params: RenameParams) -> Result<Option<WorkspaceEdit>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params.text_document_position.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::rename(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::Rename, start.elapsed(), Some(&uri));
        result
    }

    async fn prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> Result<Option<PrepareRenameResponse>> {
        self.state.wait_for_index_first_pass().await;
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::prepare_rename(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::PrepareRename, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::semantic_tokens_full(&self.state, params);
        self.state.record_telemetry(
            TelemetryEvent::SemanticTokensFull,
            start.elapsed(),
            Some(&uri),
        );
        Ok(result)
    }

    async fn semantic_tokens_full_delta(
        &self,
        params: SemanticTokensDeltaParams,
    ) -> Result<Option<SemanticTokensFullDeltaResult>> {
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::semantic_tokens_full_delta(&self.state, params);
        self.state.record_telemetry(
            TelemetryEvent::SemanticTokensDelta,
            start.elapsed(),
            Some(&uri),
        );
        Ok(result)
    }

    async fn semantic_tokens_range(
        &self,
        params: SemanticTokensRangeParams,
    ) -> Result<Option<SemanticTokensRangeResult>> {
        Ok(handlers::semantic_tokens_range(&self.state, params))
    }

    async fn folding_range(&self, params: FoldingRangeParams) -> Result<Option<Vec<FoldingRange>>> {
        Ok(handlers::folding_range(&self.state, params))
    }

    async fn selection_range(
        &self,
        params: SelectionRangeParams,
    ) -> Result<Option<Vec<SelectionRange>>> {
        Ok(handlers::selection_range(&self.state, params))
    }

    async fn linked_editing_range(
        &self,
        params: LinkedEditingRangeParams,
    ) -> Result<Option<LinkedEditingRanges>> {
        Ok(handlers::linked_editing_range(&self.state, params))
    }

    async fn document_link(&self, params: DocumentLinkParams) -> Result<Option<Vec<DocumentLink>>> {
        let uri = &params.text_document.uri;
        if let Some(text) = self.config_documents.settings_file_text(uri) {
            return Ok(Some(handlers::settings_file_links(&self.state, uri, &text)));
        }
        Ok(handlers::document_link(&self.state, params))
    }

    async fn inlay_hint(&self, params: InlayHintParams) -> Result<Option<Vec<InlayHint>>> {
        Ok(handlers::inlay_hint(&self.state, params))
    }

    async fn inline_value(&self, params: InlineValueParams) -> Result<Option<Vec<InlineValue>>> {
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::inline_value(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::InlineValue, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn range_formatting(
        &self,
        params: DocumentRangeFormattingParams,
    ) -> Result<Option<Vec<TextEdit>>> {
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::range_formatting(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::RangeFormatting, start.elapsed(), Some(&uri));
        Ok(result)
    }

    async fn on_type_formatting(
        &self,
        params: DocumentOnTypeFormattingParams,
    ) -> Result<Option<Vec<TextEdit>>> {
        Ok(handlers::on_type_formatting(&self.state, params))
    }

    async fn formatting(&self, params: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
        let uri = params.text_document.uri.clone();
        let start = Instant::now();
        let result = handlers::formatting(&self.state, params);
        self.state
            .record_telemetry(TelemetryEvent::Formatting, start.elapsed(), Some(&uri));
        Ok(result)
    }
}

#[cfg(test)]
#[path = "server_config_documents_tests.rs"]
mod config_documents_tests;
#[cfg(test)]
#[path = "server_config_names_tests.rs"]
mod config_names_tests;
#[cfg(test)]
#[path = "server_config_refusal_tests.rs"]
mod config_refusal_tests;
#[cfg(test)]
#[path = "server_settings_file_tests.rs"]
mod settings_file_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_client;

    #[tokio::test]
    async fn initialize_advertises_utf16_position_encoding() {
        let server = StLanguageServer::new(test_client());
        let result = server
            .initialize(InitializeParams::default())
            .await
            .expect("initialize");
        assert_eq!(
            result.capabilities.position_encoding,
            Some(PositionEncodingKind::UTF16)
        );
    }
}
