//! The patterns of `runtime.toml` over the names of the program's variables (specification 25
//! §12.6): hovering one lists the names that it matches, and one that matches none is underlined.
//! The names are those that the server whose list holds the pattern can publish, or that the
//! historian can record, which their own rules decide (specification 11) for each variable that
//! the compiled program will have, holding its starting value.

use smol_str::SmolStr;
use tower_lsp::lsp_types::{
    Diagnostic, DiagnosticSeverity, Hover, HoverContents, MarkupContent, MarkupKind,
    NumberOrString, Range, Url,
};
use trust_ide::variable_paths::{ProgramPaths, ProgramVariable};
use trust_runtime::ads::server::{globals_matching, publishable_globals, AdsServerRuntimeConfig};
use trust_runtime::historian::{included_names, RecordingMode};
use trust_runtime::native::declared_shape;
use trust_runtime::opcua::{names_matching, publishable_names};
use trust_runtime::starting_values::starting_value;
use trust_runtime::CompiledVariable;

use crate::config_documents::{self, PatternList, ProgramPattern, ProgramPatterns};
use crate::document_text::LineIndex;
use crate::state::ServerState;

/// The code of the underline of a pattern that matches no name.
const CODE: &str = "config.pattern";

/// The most names that a hover lists.
const LISTED: usize = 20;

/// What the hover of an `include` entry adds while the historian records in `all` mode.
const RECORDS_ALL: &str =
    "While `mode` is `all`, the historian records every variable: `include` chooses what it \
     records only in `allowlist` mode.";

/// What a pattern matches.
struct Matched {
    /// The names that it matches, in the order of their names.
    names: Vec<String>,
    /// How many names it could match.
    of: usize,
    /// Where it matches none, the first name, in the order of the names, that it matches where
    /// letter case is ignored.
    case_only: Option<String>,
}

/// The underlines of the patterns of `text`, the text of the configuration document `uri`, that
/// match no name.
pub(crate) fn config_pattern_diagnostics(
    state: &ServerState,
    uri: &Url,
    text: &str,
) -> Vec<Diagnostic> {
    let patterns = config_documents::program_patterns(uri, text);
    if patterns.patterns.is_empty() {
        return Vec::new();
    }
    let Some(matched) = matches(state, uri, &patterns) else {
        return Vec::new();
    };
    let lines = LineIndex::new(text);
    // An `include` entry chooses what the historian records only in `allowlist` mode.
    let chooses = |pattern: &ProgramPattern| {
        pattern.list != PatternList::HistorianInclude
            || patterns.historian_mode == Some(RecordingMode::Allowlist)
    };
    patterns
        .patterns
        .iter()
        .zip(matched)
        .filter(|(pattern, _)| chooses(pattern))
        .filter_map(|(pattern, matched)| {
            let bytes = pattern.bytes.as_ref()?;
            let matched = matched?;
            matched.names.is_empty().then(|| Diagnostic {
                range: config_documents::range_of(&lines, bytes),
                severity: Some(DiagnosticSeverity::WARNING),
                code: Some(NumberOrString::String(CODE.to_owned())),
                source: Some("truST".to_owned()),
                message: unmatched(pattern, &matched),
                ..Diagnostic::default()
            })
        })
        .collect()
}

/// The hover of the pattern number `at` of `patterns`, the patterns of the configuration document
/// `uri`, whose range there is `range`: the names that it matches, and for an `include` entry while
/// the historian records in `all` mode, that it chooses nothing then. `None` for a pattern whose
/// matches are not told.
pub(crate) fn config_pattern_hover(
    state: &ServerState,
    uri: &Url,
    patterns: &ProgramPatterns,
    at: usize,
    range: Range,
) -> Option<Hover> {
    let matched = matches(state, uri, patterns)?.into_iter().nth(at)??;
    let pattern = patterns.patterns.get(at)?;
    let mut value = listing(pattern, &matched);
    if pattern.list == PatternList::HistorianInclude
        && patterns.historian_mode == Some(RecordingMode::All)
    {
        value.push_str("\n\n");
        value.push_str(RECORDS_ALL);
    }
    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: Some(range),
    })
}

/// What each pattern of `patterns` matches, in their order, in the program that the server
/// analyses for the project of the document `uri`; `None` where it analyses none. A pattern's is
/// `None` where its matches are not told: a text that the file does not write plain, which the
/// editor does not place, an empty text, a text that is no glob pattern, which the runtime refuses
/// (§12.3), a text that holds a `%`, which only a directly represented variable's name does, a
/// pattern of `writable` where a pattern of `expose` is no glob pattern, a pattern of the ADS
/// server where the runtime refuses its `max_string_bytes`, and an `include` entry of a program
/// that holds too many values to list (see [`super::historian::historian_names`]).
fn matches(
    state: &ServerState,
    uri: &Url,
    patterns: &ProgramPatterns,
) -> Option<Vec<Option<Matched>>> {
    let file_id = super::project_file(state, uri)?;
    let include = patterns
        .patterns
        .iter()
        .any(|pattern| pattern.list == PatternList::HistorianInclude);
    let (variables, types, recordable) = state.with_database(|db| {
        let paths = ProgramPaths::new(db, file_id);
        let variables = paths.variables();
        let types = paths.declaration_types();
        let recordable = if include {
            super::historian::historian_names(&paths, &variables, &types)
        } else {
            None
        };
        (variables, types, recordable)
    });
    let compiled: Vec<CompiledVariable> = (0_u32..)
        .zip(&variables)
        .map(|(symbol, variable)| compiled(symbol, variable))
        .collect();
    let value_of = |symbol: u32| {
        let variable = variables.get(usize::try_from(symbol).ok()?)?;
        starting_value(&types, variable.type_id)
    };
    let opcua = publishable_names(&compiled, value_of);
    // The ADS server publishes a global by its declared type, and no `STRING` declared longer than
    // its `max_string_bytes` (specification 11); none is told where the runtime refuses that limit.
    let ads = patterns.ads_max_string_bytes.map(|max_string_bytes| {
        let config = AdsServerRuntimeConfig {
            symbol_namespace: patterns.symbol_namespace.clone(),
            max_string_bytes,
            ..AdsServerRuntimeConfig::default()
        };
        publishable_globals(&config, &compiled, |variable| {
            let variable = variables.get(usize::try_from(variable.symbol).ok()?)?;
            declared_shape(&types, variable.type_id)
        })
    });
    let exposed: Option<Vec<(String, SmolStr)>> = ads.as_ref().and_then(|ads| {
        globals_matching(&patterns.ads_expose(), "runtime.ads_server.expose", ads)
            .ok()
            .map(|found| found.into_iter().cloned().collect())
    });
    Some(
        patterns
            .patterns
            .iter()
            .map(|pattern| {
                if pattern.bytes.is_none() || pattern.text.is_empty() || pattern.text.contains('%')
                {
                    return None;
                }
                match pattern.list {
                    PatternList::OpcUaExpose => opcua_matches(&pattern.text, &opcua),
                    PatternList::AdsExpose => {
                        ads_matches(&pattern.text, "runtime.ads_server.expose", ads.as_ref()?)
                    }
                    PatternList::AdsWritable => ads_matches(
                        &pattern.text,
                        "runtime.ads_server.writable",
                        exposed.as_ref()?,
                    ),
                    PatternList::HistorianInclude => {
                        historian_matches(&pattern.text, recordable.as_ref()?)
                    }
                }
            })
            .collect(),
    )
}

/// The variable `variable` as the compiled program lists it, its value read by the symbol
/// `symbol`. The type's name and the retain mark, which neither the servers' choice nor the
/// historian's reads, are left empty.
pub(super) fn compiled(symbol: u32, variable: &ProgramVariable) -> CompiledVariable {
    CompiledVariable {
        symbol,
        name: variable.name.clone(),
        program: variable.program.clone(),
        member: variable.member.clone(),
        type_name: SmolStr::default(),
        retained: false,
        constant: variable.constant,
        instance: variable.instance,
        hidden: variable.hidden,
    }
}

/// What the OPC UA server's pattern `text` matches of `names`, the names that it can publish.
fn opcua_matches(text: &str, names: &[SmolStr]) -> Option<Matched> {
    let mut found: Vec<String> = names_matching(&SmolStr::new(text), names)
        .ok()?
        .iter()
        .map(ToString::to_string)
        .collect();
    found.sort();
    let case_only = if found.is_empty() {
        let mut sorted: Vec<&SmolStr> = names.iter().collect();
        sorted.sort();
        let lowered: Vec<SmolStr> = sorted
            .iter()
            .map(|name| SmolStr::new(name.to_lowercase()))
            .collect();
        let near = names_matching(&SmolStr::new(text.to_lowercase()), &lowered).ok()?;
        near.first()
            .and_then(|first| lowered.iter().position(|name| name == first))
            .map(|index| sorted[index].to_string())
    } else {
        None
    };
    Some(Matched {
        names: found,
        of: names.len(),
        case_only,
    })
}

/// What the ADS server's pattern `text` of `field` matches of `globals`, each by the name that the
/// server publishes it under and by its own name.
fn ads_matches(text: &str, field: &str, globals: &[(String, SmolStr)]) -> Option<Matched> {
    let pattern = [SmolStr::new(text)];
    let found: Vec<String> = globals_matching(&pattern, field, globals)
        .ok()?
        .into_iter()
        .map(|(published, _)| published.clone())
        .collect();
    let case_only = if found.is_empty() {
        let lowered: Vec<(String, SmolStr)> = globals
            .iter()
            .map(|(published, name)| (published.to_lowercase(), SmolStr::new(name.to_lowercase())))
            .collect();
        let near = globals_matching(&[SmolStr::new(text.to_lowercase())], field, &lowered).ok()?;
        near.first()
            .and_then(|first| lowered.iter().position(|global| global == *first))
            .map(|index| globals[index].0.clone())
    } else {
        None
    };
    Some(Matched {
        names: found,
        of: globals.len(),
        case_only,
    })
}

/// What the historian's `include` entry `text` records of `names`, the names that it can record.
fn historian_matches(text: &str, names: &[String]) -> Option<Matched> {
    let mut found: Vec<String> = included_names(text, names)
        .ok()?
        .into_iter()
        .cloned()
        .collect();
    found.sort();
    let case_only = if found.is_empty() {
        let mut sorted: Vec<&String> = names.iter().collect();
        sorted.sort();
        let lowered: Vec<String> = sorted.iter().map(|name| name.to_lowercase()).collect();
        let near = included_names(&text.to_lowercase(), &lowered).ok()?;
        near.first()
            .and_then(|first| lowered.iter().position(|name| name == *first))
            .map(|index| sorted[index].clone())
    } else {
        None
    };
    Some(Matched {
        names: found,
        of: names.len(),
        case_only,
    })
}

/// The names that a pattern of `list` matches, as its hover and underline call them, by how many.
fn things(list: PatternList, count: usize) -> &'static str {
    match (list, count == 1) {
        (PatternList::OpcUaExpose, true) => "variable that the OPC UA server can publish",
        (PatternList::OpcUaExpose, false) => "variables that the OPC UA server can publish",
        (PatternList::AdsExpose, true) => "global that the ADS server can publish",
        (PatternList::AdsExpose, false) => "globals that the ADS server can publish",
        (PatternList::AdsWritable, true) => "global that `expose` publishes",
        (PatternList::AdsWritable, false) => "globals that `expose` publishes",
        (PatternList::HistorianInclude, true) => "variable that the historian can record",
        (PatternList::HistorianInclude, false) => "variables that the historian can record",
    }
}

/// The hover text of `pattern`, which matches `matched`: how many names it matches of how many,
/// then at most [`LISTED`] of them, one on each line, and how many more.
fn listing(pattern: &ProgramPattern, matched: &Matched) -> String {
    let mut text = format!(
        "**Matches {} of the {} {}**",
        matched.names.len(),
        matched.of,
        things(pattern.list, matched.of)
    );
    if !matched.names.is_empty() {
        text.push_str("\n\n");
        let lines: Vec<String> = matched
            .names
            .iter()
            .take(LISTED)
            .map(|name| format!("- `{name}`"))
            .collect();
        text.push_str(&lines.join("\n"));
    }
    let more = matched.names.len().saturating_sub(LISTED);
    if more > 0 {
        text.push_str(&format!("\n\nAnd {more} more."));
    }
    text
}

/// The underline's message for `pattern`, which matches no name.
fn unmatched(pattern: &ProgramPattern, matched: &Matched) -> String {
    let text = &pattern.text;
    let mut message = match pattern.list {
        PatternList::OpcUaExpose => format!(
            "No variable that the OPC UA server can publish matches `{text}`: the server \
             publishes nothing for it."
        ),
        PatternList::AdsExpose => format!(
            "No global that the ADS server can publish matches `{text}`: the server publishes \
             nothing for it."
        ),
        PatternList::AdsWritable => format!(
            "No global that `expose` publishes matches `{text}`: it makes nothing writable."
        ),
        PatternList::HistorianInclude => format!(
            "No variable that the historian can record matches `{text}`: the historian records \
             nothing for it."
        ),
    };
    if let Some(name) = &matched.case_only {
        message.push_str(&format!(
            " Letter case counts: `{name}` differs from it only in case."
        ));
    }
    message
}
