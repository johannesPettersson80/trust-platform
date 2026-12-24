//! The project's configuration documents, `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml`,
//! `opcua_client.toml` and the project's settings file, `trust-lsp.toml` by any of its names. The
//! server tells them by their file name and keeps them apart from the Structured Text sources: it
//! never reads them as Structured Text, and it answers hover and completion on them from the
//! settings' own descriptions (specification 14 §6.6.12). The settings file's links and
//! configuration warnings are read from its text that this store keeps, and so is the runtime's
//! refusal of an open `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` or
//! `opcua_client.toml`.

#[cfg(test)]
mod comments;
mod completion;
mod describe;
mod hover_text;
mod io_drivers;
mod key_path;
mod program_names;
mod program_patterns;
#[cfg(test)]
mod reference_tables;
mod refusal;
pub(crate) mod settings;
mod settings_file;

use std::sync::LazyLock;

use parking_lot::RwLock;
use rustc_hash::FxHashMap;
use serde_json::{json, Value};
use tower_lsp::lsp_types::{
    Command, CompletionItem, CompletionItemKind, CompletionTextEdit, Diagnostic,
    DidChangeTextDocumentParams, Documentation, Hover, HoverContents, InsertTextFormat,
    MarkupContent, MarkupKind, Position, Range, Registration, TextDocumentItem,
    TextDocumentSyncKind, TextEdit, Url,
};
use tracing::warn;
use trust_runtime::config::ConfigRefusal;

use crate::document_text::{DocumentPosition, LineIndex};
use completion::{Offer, OfferKind};
use key_path::{Entries, NamedKey};
pub(crate) use program_names::{NameRule, ProgramName};
pub(crate) use program_patterns::{PatternList, ProgramPattern, ProgramPatterns};

/// The characters whose typing asks for completion in a configuration document: a heading's `[`,
/// the `.` of a dotted name, an entry's `=`, a text's `"`, and an inline table's `{` and `,`.
const TRIGGER_CHARACTERS: [&str; 6] = ["[", ".", "=", "\"", "{", ","];

/// A configuration file that the server describes.
struct ConfigFile {
    /// The file names that tell the file. The first names the file's reference page.
    names: &'static [&'static str],
    /// The JSON Schema of the file's settings, from the program that reads the file.
    schema: LazyLock<Value>,
    /// The file's page of the configuration reference.
    reference: &'static str,
    /// What the file is, as the first line of an example's file says it after the file's name
    /// (specification 25 §12.5).
    #[cfg_attr(not(test), allow(dead_code))]
    summary: &'static str,
    /// For a table whose keys the file's schema leaves open, and which another setting of the
    /// document describes, or a key inside it: how many of the key's names reach that table, all
    /// of them for the table itself, and the table's schema. In `io.toml`, a driver's `params`,
    /// described by the driver that the entry names.
    settings_below: fn(&NamedKey, &Entries) -> Option<(usize, Value)>,
    /// The runtime's check of the file's text, where the runtime checks the file as
    /// `trust-runtime check` does.
    check: Option<RuntimeCheck>,
    /// The names of the program's variables that the file's settings hold (specification 25
    /// §12.6); `None` for a file whose settings name none.
    program_names: Option<fn(&Entries) -> Vec<ProgramName>>,
    /// The patterns over the names of the program's variables that the file's lists hold
    /// (specification 25 §12.6).
    program_patterns: fn(&Entries) -> ProgramPatterns,
}

/// The runtime's check of a configuration file's text: its first refusal of the text, and the code
/// of `trust-runtime check`'s issue for the file.
struct RuntimeCheck {
    code: &'static str,
    refusal: fn(&str) -> Option<ConfigRefusal>,
}

/// No key of the file is described by another setting of the document.
fn no_settings_below(_key: &NamedKey, _entries: &Entries) -> Option<(usize, Value)> {
    None
}

static FILES: [ConfigFile; 8] = [
    ConfigFile {
        names: &["runtime.toml"],
        schema: LazyLock::new(trust_runtime::config::runtime_toml_schema),
        reference:
            "https://johannespettersson80.github.io/trust-platform/reference/config/runtime-toml/",
        summary: "the runtime's settings",
        settings_below: no_settings_below,
        check: Some(RuntimeCheck {
            code: "config.runtime",
            refusal: trust_runtime::config::runtime_toml_refusal,
        }),
        program_names: Some(program_names::runtime_toml),
        program_patterns: program_patterns::runtime_toml,
    },
    ConfigFile {
        names: &["io.toml"],
        schema: LazyLock::new(trust_runtime::config::io_toml_schema),
        reference:
            "https://johannespettersson80.github.io/trust-platform/reference/config/io-toml/",
        summary: "the project's I/O drivers and the safe values of its outputs",
        settings_below: io_drivers::settings_below,
        check: Some(RuntimeCheck {
            code: "config.io",
            refusal: trust_runtime::config::io_toml_refusal,
        }),
        program_names: Some(program_names::io_toml),
        program_patterns: program_patterns::none,
    },
    ConfigFile {
        names: &["simulation.toml"],
        schema: LazyLock::new(trust_runtime::simulation::simulation_toml_schema),
        reference: concat!(
            "https://johannespettersson80.github.io/trust-platform/",
            "reference/config/simulation-toml/"
        ),
        summary: "the simulated plants, their wiring and timed faults",
        settings_below: no_settings_below,
        check: Some(RuntimeCheck {
            code: "config.simulation",
            refusal: trust_runtime::config::simulation_toml_refusal,
        }),
        program_names: Some(program_names::simulation_toml),
        program_patterns: program_patterns::none,
    },
    ConfigFile {
        names: &["ads.toml"],
        schema: LazyLock::new(trust_runtime::ads::ads_toml_schema),
        reference:
            "https://johannespettersson80.github.io/trust-platform/reference/config/ads-toml/",
        summary: "the Beckhoff ADS client's connections",
        settings_below: no_settings_below,
        check: Some(RuntimeCheck {
            code: "config.ads",
            refusal: trust_runtime::config::ads_toml_refusal,
        }),
        program_names: Some(program_names::ads_toml),
        program_patterns: program_patterns::none,
    },
    ConfigFile {
        names: &["opcua_client.toml"],
        schema: LazyLock::new(trust_runtime::opcua::opcua_client_toml_schema),
        reference: concat!(
            "https://johannespettersson80.github.io/trust-platform/",
            "reference/config/opcua-client-toml/"
        ),
        summary: "the OPC UA client's connections",
        settings_below: no_settings_below,
        check: Some(RuntimeCheck {
            code: "config.opcua_client",
            refusal: trust_runtime::config::opcua_client_toml_refusal,
        }),
        program_names: Some(program_names::opcua_client_toml),
        program_patterns: program_patterns::none,
    },
    ConfigFile {
        names: &["fleet.toml"],
        schema: LazyLock::new(trust_runtime::config::fleet_manifest::fleet_toml_schema),
        reference:
            "https://johannespettersson80.github.io/trust-platform/reference/config/fleet-toml/",
        summary: "the runtimes that this fleet root manages",
        settings_below: no_settings_below,
        check: None,
        program_names: None,
        program_patterns: program_patterns::none,
    },
    ConfigFile {
        names: &["trust.toml"],
        schema: LazyLock::new(trust_runtime::native::rust_pous::trust_toml_schema),
        reference:
            "https://johannespettersson80.github.io/trust-platform/reference/config/trust-toml/",
        summary: "the project's Rust settings",
        settings_below: no_settings_below,
        check: None,
        program_names: Some(program_names::trust_toml),
        program_patterns: program_patterns::none,
    },
    ConfigFile {
        names: crate::config::CONFIG_FILES,
        schema: LazyLock::new(settings_file::settings_file_schema),
        reference: concat!(
            "https://johannespettersson80.github.io/trust-platform/",
            "reference/config/trust-lsp-toml/"
        ),
        summary: "the project's libraries, dependencies and editor settings",
        settings_below: no_settings_below,
        check: None,
        program_names: None,
        program_patterns: program_patterns::none,
    },
];

/// The configuration file that `uri` names, by its file name, other than a file of the HMI with
/// such a name.
fn file_of(uri: &Url) -> Option<&'static ConfigFile> {
    named(uri).filter(|_| !is_hmi_file(uri))
}

/// The configuration file whose name `uri` has, in any folder, also where it names a file of the
/// HMI.
fn named(uri: &Url) -> Option<&'static ConfigFile> {
    let name = uri.path_segments()?.next_back()?;
    FILES.iter().find(|file| file.names.contains(&name))
}

/// The folders of a project's or a library's HMI that hold its files (specification 39 §8.7,
/// §14.4 and §15.1).
const HMI_FOLDERS: [&str; 6] = ["pages", "popups", "pairs", "panels", "symbols", "texts"];

/// Whether `uri` names a file in a folder of the HMI, such as the page `hmi/pages/io.toml`, which
/// is no configuration file whatever its name (specification 14 §6.6.12).
fn is_hmi_file(uri: &Url) -> bool {
    uri.path_segments().is_some_and(is_hmi_path)
}

/// Whether the path whose parts are `segments` names a file in a folder of the HMI, as
/// `is_hmi_file` tells a document's.
pub(crate) fn is_hmi_path<'a>(mut segments: impl DoubleEndedIterator<Item = &'a str>) -> bool {
    let _file = segments.next_back();
    let folder = segments.next_back();
    folder.is_some_and(|folder| HMI_FOLDERS.contains(&folder))
        && segments.next_back() == Some("hmi")
}

/// Whether `uri` names the project's settings file, `trust-lsp.toml` by any of its names.
pub(crate) fn is_settings_file(uri: &Url) -> bool {
    !is_hmi_file(uri)
        && uri
            .path_segments()
            .and_then(|mut segments| segments.next_back())
            .is_some_and(|name| crate::config::CONFIG_FILES.contains(&name))
}

/// Whether `uri` names a configuration document whose text the runtime checks: `runtime.toml`,
/// `io.toml`, `simulation.toml`, `ads.toml` or `opcua_client.toml`.
pub(crate) fn is_checked_by_runtime(uri: &Url) -> bool {
    file_of(uri).is_some_and(|file| file.check.is_some())
}

/// The names of the configuration documents whose text the runtime checks, in that order:
/// `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` and `opcua_client.toml`.
pub(crate) fn checked_by_runtime_names() -> impl Iterator<Item = &'static str> {
    FILES
        .iter()
        .filter(|file| file.check.is_some())
        .flat_map(|file| file.names.iter().copied())
}

/// Whether `uri` names a configuration document whose settings name variables of the program,
/// whose names the server underlines (specification 25 §12.6): `runtime.toml`, `io.toml`,
/// `ads.toml`, `opcua_client.toml` or `simulation.toml`.
pub(crate) fn names_program(uri: &Url) -> bool {
    file_of(uri).is_some_and(|file| file.program_names.is_some())
}

/// Whether `uri` has the name of a configuration document, which the server never reads as
/// Structured Text: also a file of the HMI with such a name, which the client sends by its name and
/// which has nothing of the file's.
pub(crate) fn is_config_document(uri: &Url) -> bool {
    named(uri).is_some()
}

/// What the server asks the client for, at the start of the session, about the configuration
/// documents: their opening, their changes, sent as the sources' are, and their closing, and hover,
/// completion and Go to Definition on them, each for the files by name in any folder. It asks for
/// no other feature, so the client offers none of truST's others on these files.
pub(crate) fn registrations() -> Vec<Registration> {
    let selector: Vec<Value> = FILES
        .iter()
        .flat_map(|file| file.names)
        .map(|name| json!({ "scheme": "file", "pattern": format!("**/{name}") }))
        .collect();
    let register = |id: &str, method: &str, options: Value| Registration {
        id: format!("trustlsp-config-documents-{id}"),
        method: method.to_owned(),
        register_options: Some(options),
    };
    vec![
        register(
            "open",
            "textDocument/didOpen",
            json!({ "documentSelector": selector }),
        ),
        register(
            "change",
            "textDocument/didChange",
            json!({ "documentSelector": selector, "syncKind": TextDocumentSyncKind::INCREMENTAL }),
        ),
        register(
            "close",
            "textDocument/didClose",
            json!({ "documentSelector": selector }),
        ),
        register(
            "hover",
            "textDocument/hover",
            json!({ "documentSelector": selector }),
        ),
        register(
            "completion",
            "textDocument/completion",
            json!({ "documentSelector": selector, "triggerCharacters": TRIGGER_CHARACTERS }),
        ),
        register(
            "definition",
            "textDocument/definition",
            json!({ "documentSelector": selector }),
        ),
    ]
}

/// The hover of the key `key` of a document of `file` whose entries are `entries`: the description
/// of the heading or setting that it names, ending with a link to the file's reference page. `None`
/// where the file's schema describes no such key.
fn key_hover(file: &ConfigFile, key: &NamedKey, entries: &Entries) -> Option<String> {
    let description = match (file.settings_below)(key, entries) {
        // A section whose settings another setting of the document describes, such as a driver's
        // `params` in `io.toml`, lists the settings that the driver gives.
        Some((parent, schema)) if parent == key.path.len() => {
            describe::describe_with_settings(&file.schema, &key.path, &schema)?
        }
        Some((parent, schema)) => {
            let name = describe::full_name(&file.schema, &key.path[..parent])?;
            describe::describe_below(&schema, &key.path[parent..], &name)?
        }
        None => describe::describe(&file.schema, &key.path)?,
    };
    Some(format!(
        "{description}\n\n[{} reference]({})",
        file.names[0], file.reference
    ))
}

/// The names of the files that are configuration documents, as they lie in a project's folder.
pub(crate) fn file_names() -> impl Iterator<Item = &'static str> {
    FILES.iter().flat_map(|file| file.names.iter().copied())
}

/// Every name of a variable of the program in `text`, the text of the configuration document
/// `uri`, with its range (specification 25 §12.6). Empty for any other document.
pub(crate) fn program_names(uri: &Url, text: &str) -> Vec<(ProgramName, Range)> {
    let Some(file) = file_of(uri) else {
        return Vec::new();
    };
    let Some(names) = file.program_names else {
        return Vec::new();
    };
    let lines = LineIndex::new(text);
    let (_, entries) = key_path::read(text, usize::MAX);
    names(&entries)
        .into_iter()
        .map(|name| {
            let range = range_of(&lines, &name.bytes);
            (name, range)
        })
        .collect()
}

/// The patterns over the names of the program's variables in `text`, the text of the
/// configuration document `uri` (specification 25 §12.6). Empty for any other document.
pub(crate) fn program_patterns(uri: &Url, text: &str) -> ProgramPatterns {
    let Some(file) = file_of(uri) else {
        return ProgramPatterns::default();
    };
    let (_, entries) = key_path::read(text, usize::MAX);
    (file.program_patterns)(&entries)
}

/// Whether `text`, the text of the configuration document `uri`, names a variable of the program
/// or holds a pattern over their names (specification 25 §12.6).
fn rests_on_program(uri: &Url, text: &str) -> bool {
    !program_names(uri, text).is_empty() || !program_patterns(uri, text).patterns.is_empty()
}

/// The range of the bytes `bytes` of the document that `lines` indexes.
pub(crate) fn range_of(lines: &LineIndex<'_>, bytes: &std::ops::Range<usize>) -> Range {
    let (start_line, start_character) = lines.offset_to_line_col(bytes.start);
    let (end_line, end_character) = lines.offset_to_line_col(bytes.end);
    Range::new(
        Position::new(start_line, start_character),
        Position::new(end_line, end_character),
    )
}

/// The completion item of `offer`, the `index`-th of its list, which replaces `range`.
fn completion_item(offer: Offer, index: usize, range: Range) -> CompletionItem {
    CompletionItem {
        label: offer.label,
        kind: Some(match offer.kind {
            OfferKind::Setting => CompletionItemKind::PROPERTY,
            OfferKind::Section => CompletionItemKind::MODULE,
            OfferKind::Choice => CompletionItemKind::ENUM_MEMBER,
            OfferKind::Value => CompletionItemKind::VALUE,
        }),
        detail: offer.detail,
        documentation: offer.documentation.map(|value| {
            Documentation::MarkupContent(MarkupContent {
                kind: MarkupKind::Markdown,
                value,
            })
        }),
        preselect: offer.preselect.then_some(true),
        sort_text: Some(format!("{index:04}")),
        insert_text_format: Some(if offer.snippet {
            InsertTextFormat::SNIPPET
        } else {
            InsertTextFormat::PLAIN_TEXT
        }),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(range, offer.text))),
        command: offer.again.then(|| Command {
            title: "Suggest".to_owned(),
            command: "editor.action.triggerSuggest".to_owned(),
            arguments: None,
        }),
        ..CompletionItem::default()
    }
}

/// The text of each configuration document that the client has open.
#[derive(Default)]
pub(crate) struct ConfigDocuments {
    texts: RwLock<FxHashMap<Url, String>>,
}

impl ConfigDocuments {
    /// Keeps the text of a configuration document that opens. `false` for any other document,
    /// which this store leaves to the Structured Text sources.
    pub(crate) fn open(&self, document: &TextDocumentItem) -> bool {
        if !is_config_document(&document.uri) {
            return false;
        }
        self.texts
            .write()
            .insert(document.uri.clone(), document.text.clone());
        true
    }

    /// Applies the client's changes to a configuration document. `false` for any other document.
    pub(crate) fn change(&self, params: &DidChangeTextDocumentParams) -> bool {
        let uri = &params.text_document.uri;
        if !is_config_document(uri) {
            return false;
        }
        let mut texts = self.texts.write();
        if let Some(text) = texts.get_mut(uri) {
            match crate::handlers::apply_content_changes(text, &params.content_changes) {
                Ok(updated) => *text = updated,
                Err(error) => {
                    // A change that does not fit the kept text leaves no text to describe until
                    // the document opens again.
                    warn!("Failed to apply changes to {uri}: {error}");
                    texts.remove(uri);
                }
            }
        }
        true
    }

    /// The text of an open settings file, which its links and configuration warnings are read
    /// from. `None` for any other document, and for a settings file that is not open.
    pub(crate) fn settings_file_text(&self, uri: &Url) -> Option<String> {
        if !is_settings_file(uri) {
            return None;
        }
        self.texts.read().get(uri).cloned()
    }

    /// Whether the open configuration document `uri` names a variable of the program or holds a
    /// pattern over their names (specification 25 §12.6). `false` for a document that is not open.
    pub(crate) fn names_variables(&self, uri: &Url) -> bool {
        self.texts
            .read()
            .get(uri)
            .is_some_and(|text| rests_on_program(uri, text))
    }

    /// The open configuration documents that name a variable of the program or hold a pattern over
    /// their names, whose underlines rest on the program's sources as well as on their text
    /// (specification 25 §12.6).
    pub(crate) fn open_naming_documents(&self) -> Vec<Url> {
        self.texts
            .read()
            .iter()
            .filter(|(uri, text)| rests_on_program(uri, text))
            .map(|(uri, _)| uri.clone())
            .collect()
    }

    /// Each open configuration document with its text, as the editor holds it.
    pub(crate) fn open_texts(&self) -> Vec<(Url, String)> {
        self.texts
            .read()
            .iter()
            .map(|(uri, text)| (uri.clone(), text.clone()))
            .collect()
    }

    /// The open settings files, whose configuration warnings rest on the files on disk and the
    /// editor's settings as well as on their text.
    pub(crate) fn open_settings_files(&self) -> Vec<Url> {
        self.texts
            .read()
            .keys()
            .filter(|uri| is_settings_file(uri))
            .cloned()
            .collect()
    }

    /// The text of an open configuration document that the runtime checks, and the diagnostics of
    /// the runtime's refusal of it: none where the runtime takes the text. `None` for any other
    /// document, and for one that is not open (specification 14 §6.6.12).
    pub(crate) fn refusal_diagnostics(&self, uri: &Url) -> Option<(String, Vec<Diagnostic>)> {
        let file = file_of(uri)?;
        let check = file.check.as_ref()?;
        let text = self.texts.read().get(uri)?.clone();
        let diagnostics = (check.refusal)(&text)
            .map(|refused| refusal::diagnostic(&text, &file.schema, check.code, &refused))
            .into_iter()
            .collect();
        Some((text, diagnostics))
    }

    /// The text of the open configuration document `uri` of a file whose settings name variables
    /// of the program (specification 25 §12.6), as the editor holds it. `None` for a document that
    /// is not open, and for any other file.
    pub(crate) fn naming_text(&self, uri: &Url) -> Option<String> {
        if !names_program(uri) {
            return None;
        }
        self.texts.read().get(uri).cloned()
    }

    /// Forgets a configuration document that closes. `false` for any other document.
    pub(crate) fn close(&self, uri: &Url) -> bool {
        if !is_config_document(uri) {
            return false;
        }
        self.texts.write().remove(uri);
        true
    }

    /// The hover at `position` of an open configuration document: the description of the heading
    /// or key there, ending with a link to the file's reference page. `None` elsewhere.
    pub(crate) fn hover(&self, uri: &Url, position: Position) -> Option<Hover> {
        let file = file_of(uri)?;
        let texts = self.texts.read();
        let text = texts.get(uri)?;
        let lines = LineIndex::new(text);
        let offset = lines.position_to_offset(DocumentPosition {
            line: position.line,
            character: position.character,
        })?;
        let (key, entries) = key_path::read(text, offset);
        let key = key?;
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: key_hover(file, &key, &entries)?,
            }),
            range: Some(range_of(&lines, &(key.start..key.end))),
        })
    }

    /// The name of a variable of the program at `position` of an open configuration document, and
    /// the range of the name (specification 25 §12.6). `None` elsewhere.
    pub(crate) fn program_name_at(
        &self,
        uri: &Url,
        position: Position,
    ) -> Option<(ProgramName, Range)> {
        let file = file_of(uri)?;
        let texts = self.texts.read();
        let text = texts.get(uri)?;
        let lines = LineIndex::new(text);
        let offset = lines.position_to_offset(DocumentPosition {
            line: position.line,
            character: position.character,
        })?;
        let (_, entries) = key_path::read(text, offset);
        let name = (file.program_names?)(&entries)
            .into_iter()
            .find(|name| name.bytes.start <= offset && offset <= name.bytes.end)?;
        let range = range_of(&lines, &name.bytes);
        Some((name, range))
    }

    /// The patterns of the open configuration document `uri`, the number of the one at `position`
    /// and its range (specification 25 §12.6). `None` where no pattern is at `position`.
    pub(crate) fn program_pattern_at(
        &self,
        uri: &Url,
        position: Position,
    ) -> Option<(ProgramPatterns, usize, Range)> {
        let file = file_of(uri)?;
        let texts = self.texts.read();
        let text = texts.get(uri)?;
        let lines = LineIndex::new(text);
        let offset = lines.position_to_offset(DocumentPosition {
            line: position.line,
            character: position.character,
        })?;
        let (_, entries) = key_path::read(text, usize::MAX);
        let patterns = (file.program_patterns)(&entries);
        let at = patterns.patterns.iter().position(|pattern| {
            pattern
                .bytes
                .as_ref()
                .is_some_and(|bytes| bytes.start <= offset && offset <= bytes.end)
        })?;
        let range = range_of(&lines, patterns.patterns[at].bytes.as_ref()?);
        Some((patterns, at, range))
    }

    /// The completion at `position` of an open configuration document: the sections, keys or
    /// values that the place there takes (specification 14 §6.6.12). `None` where it takes none.
    pub(crate) fn completion(&self, uri: &Url, position: Position) -> Option<Vec<CompletionItem>> {
        let file = file_of(uri)?;
        let texts = self.texts.read();
        let text = texts.get(uri)?;
        let lines = LineIndex::new(text);
        let offset = lines.position_to_offset(DocumentPosition {
            line: position.line,
            character: position.character,
        })?;
        let (bytes, offers) = completion::offers(file, text, offset)?;
        let range = range_of(&lines, &bytes);
        Some(
            offers
                .into_iter()
                .enumerate()
                .map(|(index, offer)| completion_item(offer, index, range))
                .collect(),
        )
    }
}

#[cfg(test)]
#[path = "config_documents/config_documents_tests.rs"]
mod tests;
