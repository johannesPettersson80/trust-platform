//! The names of variables of the program in the configuration files follow a rename in the
//! program's sources, part by part, and Find All References lists their parts (specification 25
//! §12.6). A part counts where Go to Definition follows its name and the part names what Go to
//! Definition finds from the place in the source where the rename or the search starts; the name
//! is read against the program as it is before the rename.

use std::ops::Range;
use std::path::PathBuf;

use text_size::TextSize;
use tower_lsp::lsp_types::{Location, TextEdit, Url};
use trust_hir::db::FileId;
use trust_ide::variable_paths::{PathStep, ProgramPaths};
use trust_ide::DefinitionResult;

use crate::config_documents::{self, ProgramName};
use crate::document_text::LineIndex;
use crate::handlers::commands::hmi_rename::named_parts;
use crate::state::{path_to_uri, runtime_project_folder, uri_to_path, ServerState};

/// The edits of the configuration files that rename to `new_name` each part of a name that names
/// what the source `uri`, analysed as `file_id`, names at `offset`. None for a namespace's move to
/// another namespace, a new name with a dot.
pub(crate) fn config_name_renames(
    state: &ServerState,
    uri: &Url,
    file_id: FileId,
    offset: TextSize,
    new_name: &str,
) -> Vec<(Url, TextEdit)> {
    if new_name.contains('.') {
        return Vec::new();
    }
    config_name_references(state, uri, file_id, offset)
        .into_iter()
        .map(|found| {
            let edit = TextEdit {
                range: found.range,
                new_text: new_name.to_owned(),
            };
            (found.uri, edit)
        })
        .collect()
}

/// The place in the configuration files of each part of a name that names what the source `uri`,
/// analysed as `file_id`, names at `offset`.
pub(crate) fn config_name_references(
    state: &ServerState,
    uri: &Url,
    file_id: FileId,
    offset: TextSize,
) -> Vec<Location> {
    let Some(target) = state.with_database(|db| trust_ide::goto_definition(db, file_id, offset))
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (document, text) in documents(state, uri) {
        let names = config_documents::program_names(&document, &text);
        if names.is_empty() {
            continue;
        }
        let Some(project) = super::project_file(state, &document) else {
            continue;
        };
        let parts: Vec<Range<usize>> = state.with_database(|db| {
            let paths = ProgramPaths::new(db, project);
            names
                .iter()
                .flat_map(|(name, _)| parts_naming(&paths, name, &target))
                .collect()
        });
        let lines = LineIndex::new(&text);
        found.extend(parts.iter().map(|bytes| Location {
            uri: document.clone(),
            range: config_documents::range_of(&lines, bytes),
        }));
    }
    found
}

/// The bytes in its document of each part of `name` that names what is declared at `target`,
/// where Go to Definition follows the name: none where it does not.
fn parts_naming(
    paths: &ProgramPaths<'_>,
    name: &ProgramName,
    target: &DefinitionResult,
) -> Vec<Range<usize>> {
    let (Some(path), Some(parts)) = (super::path_of(name), super::renamed_parts(paths, name))
    else {
        return Vec::new();
    };
    let steps = super::steps_of(&path);
    // A variable's name alone names its program instance's variable: the instance's part comes
    // first, which the text does not write.
    let Some(named) = parts.get(parts.len().saturating_sub(steps.len())..) else {
        return Vec::new();
    };
    // The text of the path, after an OPC UA client point's `global.`, and its first byte.
    let text = super::text_of_name(name);
    let start = name.bytes.end - text.len();
    steps
        .iter()
        .zip(named)
        // An element's indices are no name, and its part is declared where its array is.
        .filter(|(step, _)| matches!(step, PathStep::Name(_)))
        .zip(named_parts(text))
        .filter(|((_, part), _)| same_place(&part.declaration, target))
        .map(|(_, bytes)| start + bytes.start..start + bytes.end)
        .collect()
}

/// Whether two declarations are the same one.
fn same_place(declared: &DefinitionResult, other: &DefinitionResult) -> bool {
    declared.file_id == other.file_id && declared.range == other.range
}

/// The configuration files to look in, each with its text as the editor holds it where it is open:
/// those that lie in the runtime project that holds the source `uri`, the nearest folder above it
/// that holds `runtime.toml` or whose `bundle` folder holds one, and in each workspace folder's
/// runtime project.
fn documents(state: &ServerState, uri: &Url) -> Vec<(Url, String)> {
    let holding =
        uri_to_path(uri).and_then(|path| path.ancestors().skip(1).find_map(runtime_project_folder));
    let workspace = state
        .workspace_configs()
        .into_iter()
        .filter_map(|(_, config)| runtime_project_folder(&config.root));
    let mut folders: Vec<PathBuf> = holding.into_iter().chain(workspace).collect();
    folders.sort();
    folders.dedup();
    let open: Vec<(Option<PathBuf>, Url, String)> = state
        .config_documents
        .open_texts()
        .into_iter()
        .map(|(uri, text)| (uri_to_path(&uri), uri, text))
        .collect();
    folders
        .iter()
        .flat_map(|folder| config_documents::file_names().map(|name| folder.join(name)))
        .filter_map(|path| {
            if let Some((_, uri, text)) = open
                .iter()
                .find(|(open, ..)| open.as_deref() == Some(path.as_path()))
            {
                return Some((uri.clone(), text.clone()));
            }
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path_to_uri(&path)?, text))
        })
        .collect()
}
