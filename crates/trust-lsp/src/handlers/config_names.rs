//! Hover and Go to Definition on a name of a variable of the program in a configuration file
//! (specification 25 §12.6). The name resolves, as its setting names a variable, in the program
//! that the server analyses for the file's project, and the answers are the variable's own: the
//! hover of its declaration, over the name in the file, and the place of its declaration.

use tower_lsp::lsp_types::{
    Hover, HoverParams, Location, Range, TextDocumentIdentifier, TextDocumentPositionParams, Url,
    WorkDoneProgressParams,
};
use trust_hir::db::FileId;
use trust_ide::variable_paths::{Named, PathPart, PathStep, ProgramPaths};
use trust_runtime::hmi::member_paths::{MemberPath, PathSegment};

use super::lsp_utils::offset_to_position;
use crate::config_documents::{NameRule, ProgramName};
use crate::state::{uri_to_path, ServerState};

/// The hover of the name `name` of the configuration document `uri`, whose range there is
/// `range`: the hover of the declaration of the variable that it names. `None` where it names
/// none.
pub(crate) fn config_name_hover(
    state: &ServerState,
    uri: &Url,
    name: &ProgramName,
    range: Range,
) -> Option<Hover> {
    let declared = config_name_definition(state, uri, name)?;
    let mut hover = super::hover(
        state,
        HoverParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: declared.uri },
                position: declared.range.start,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
        },
    )?;
    hover.range = Some(range);
    Some(hover)
}

/// The place of the declaration of the variable that the name `name` of the configuration
/// document `uri` names: of the member that it names, and of the array of an element. `None` where
/// it names none.
pub(crate) fn config_name_definition(
    state: &ServerState,
    uri: &Url,
    name: &ProgramName,
) -> Option<Location> {
    let file_id = project_file(state, uri)?;
    let parts = state.with_database(|db| resolve(&ProgramPaths::new(db, file_id), name))?;
    let declared = parts.last()?.declaration.clone();
    let document = state.document_for_file_id(declared.file_id)?;
    Some(Location {
        uri: document.uri,
        range: Range {
            start: offset_to_position(&document.content, declared.range.start().into()),
            end: offset_to_position(&document.content, declared.range.end().into()),
        },
    })
}

/// What each step of `name` names, where it names what its setting names; `None` elsewhere.
fn resolve(paths: &ProgramPaths<'_>, name: &ProgramName) -> Option<Vec<PathPart>> {
    let text = match name.rule {
        NameRule::PrefixedGlobal => {
            trust_runtime::opcua::opcua_client_global_storage_name(&name.text)
        }
        _ => name.text.as_str(),
    };
    // `peer:path` names another runtime's variable.
    let path = MemberPath::parse(text)
        .ok()
        .filter(|path| !path.root.contains(':'))?;
    let steps: Vec<PathStep<'_>> = std::iter::once(PathStep::Name(path.root.as_str()))
        .chain(path.segments.iter().map(|segment| match segment {
            PathSegment::Field(name) => PathStep::Name(name.as_str()),
            PathSegment::Index(indices) => PathStep::Index(indices),
        }))
        .collect();
    let parts = match name.rule {
        NameRule::Path | NameRule::Variable => {
            paths.resolve(&steps).or_else(|| alone(paths, &steps))?
        }
        _ => paths.resolve(&steps)?,
    };
    fits(name.rule, &parts).then_some(parts)
}

/// What `steps` name where their first name names no global, program instance or namespace: a
/// variable's name alone names the variable of that name of the one program instance that
/// declares one, as the runtime reads it (specification 10 §11.1.2).
fn alone(paths: &ProgramPaths<'_>, steps: &[PathStep<'_>]) -> Option<Vec<PathPart>> {
    let first = *steps.first()?;
    if paths.resolve(&[first]).is_some() {
        return None;
    }
    let instances = paths.program_instances();
    let mut declaring = instances.iter().filter(|instance| {
        paths
            .resolve(&[PathStep::Name(instance.as_str()), first])
            .is_some()
    });
    let instance = declaring.next()?;
    if declaring.next().is_some() {
        return None;
    }
    let mut named = vec![PathStep::Name(instance.as_str())];
    named.extend_from_slice(steps);
    paths.resolve(&named)
}

/// Whether `parts` name what a setting of `rule` names (specification 25 §12.6).
fn fits(rule: NameRule, parts: &[PathPart]) -> bool {
    let named: Vec<Named> = parts.iter().map(|part| part.named).collect();
    match rule {
        NameRule::Global | NameRule::PrefixedGlobal => matches!(
            named.split_last(),
            Some((Named::Global, namespaces)) if namespaces.iter().all(|it| *it == Named::Namespace)
        ),
        NameRule::InstanceVariable => named == [Named::Instance, Named::ProgramVariable],
        NameRule::Path => named.last() != Some(&Named::Namespace),
        NameRule::Variable => {
            named.last() != Some(&Named::Namespace) && !named.contains(&Named::Element)
        }
    }
}

/// A source of the project of the configuration document `uri`, whose program its names name: of
/// the project whose settings govern the document, or else of the nearest folder above the
/// document that holds a source that the server reads.
fn project_file(state: &ServerState, uri: &Url) -> Option<FileId> {
    if let Some(config) = state.workspace_config_for_uri(uri)
        && let Some(file_id) = state
            .file_ids_for_config(&config)
            .into_iter()
            .min_by_key(|id| id.0)
    {
        return Some(file_id);
    }
    let path = uri_to_path(uri)?;
    let documents = state.documents();
    path.ancestors().skip(1).find_map(|folder| {
        documents
            .iter()
            .filter(|document| {
                uri_to_path(&document.uri).is_some_and(|source| source.starts_with(folder))
            })
            .map(|document| document.file_id)
            .min_by_key(|id| id.0)
    })
}
