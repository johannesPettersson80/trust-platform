//! LSP request handlers.
//!
//! This module wires handler submodules together.

mod commands;
mod config;
mod config_names;
mod config_publish;
mod context;
mod devices;
mod diagnostics;
mod features;
mod formatting;
mod lsp_utils;
mod progress;
mod refresh;
mod runtime_values;
mod sync;
mod workspace;

pub(crate) use commands::credentials;
pub(crate) use commands::hmi_plant_project::PlantDesign;
#[cfg(test)]
pub(crate) use commands::namespace_move_workspace_edit;
pub use commands::HMI_BUILDER_COMMANDS;
pub use commands::PROJECT_COMMANDS;
#[cfg(test)]
pub(crate) use commands::PROJECT_INFO_COMMAND;
pub use commands::RUN_TARGET_COMMANDS;
pub use commands::VISUAL_COMMANDS;
pub use commands::{
    execute_command, execute_read_command, EXECUTE_COMMANDS, HMI_AGENT_RUN_JOURNEY_COMMAND,
};
pub(crate) use config_names::{
    config_name_definition, config_name_diagnostics, config_name_hover, config_name_references,
    config_name_renames, config_pattern_diagnostics, config_pattern_hover,
};
pub(crate) use config_publish::{
    checked_document_diagnostics, publish_config_document, publish_open_naming_documents,
    publish_open_settings_files,
};
pub use devices::DEVICES_COMMANDS;
#[cfg(test)]
pub(crate) use diagnostics::document_diagnostic;
pub(crate) use diagnostics::{
    collect_diagnostics_with_ticket, config_document_diagnostic_result, config_file_diagnostics,
    document_diagnostic_result, settings_file_diagnostic_result, workspace_diagnostic,
};
#[cfg(test)]
pub(crate) use features::completion_with_ticket_for_tests;
#[cfg(test)]
pub(crate) use features::references;
pub(crate) use features::settings_file_links;
pub use features::{
    code_action, code_lens, completion, completion_resolve, document_highlight, document_link,
    document_symbol, folding_range, goto_declaration, goto_definition, goto_implementation,
    goto_type_definition, hover, incoming_calls, inlay_hint, inline_value, linked_editing_range,
    outgoing_calls, prepare_call_hierarchy, prepare_rename, prepare_type_hierarchy,
    references_with_progress, rename, selection_range, semantic_tokens_full,
    semantic_tokens_full_delta, semantic_tokens_range, signature_help, type_hierarchy_subtypes,
    type_hierarchy_supertypes, workspace_symbol_with_progress,
};
pub use formatting::{formatting, on_type_formatting, range_formatting};
pub use refresh::{refresh_diagnostics, refresh_semantic_tokens};
pub(crate) use sync::apply_content_changes;
pub use sync::{did_change, did_close, did_open, did_save};
pub use workspace::{
    did_change_configuration, did_change_watched_files, did_change_workspace_folders,
    did_rename_files, form_unseen_project, index_workspace_background_with_refresh,
    register_config_documents, register_file_watchers, register_type_hierarchy, will_rename_files,
};

// also used by `trust-lsp check` (crate::check)
pub use workspace::index_workspace;

#[cfg(test)]
mod tests;
