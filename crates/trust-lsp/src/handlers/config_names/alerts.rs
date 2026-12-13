//! Whether the historian compares an alert's `variable` (specification 25 §12.6): an alert
//! compares the value of the sample whose name equals its `variable`, letter case counting, as a
//! number, and never fires for text or for a name that the historian does not record
//! (specification 11, "Runtime historian recording and export contract"). The names, and whether
//! an alert compares each one's value, are the historian's own (`historian`); in `allowlist` mode
//! the historian records those that an `include` entry records, by its own rule.

use std::collections::HashSet;

use tower_lsp::lsp_types::Url;
use trust_ide::variable_paths::ProgramPaths;
use trust_runtime::historian::{included_names, RecordingMode};

use crate::config_documents::{self, PatternList};

/// How the underline of an alert's `variable` that the historian does not compare ends.
pub(super) const NEVER_FIRES: &str = "The alert never fires.";

/// What the historian records of a program under the settings of a `runtime.toml`.
pub(super) struct Recorded {
    /// Each name that the historian can record, in the order that it records them, with whether
    /// an alert compares its value.
    values: Vec<(String, bool)>,
    /// Whether the historian records each name of `values` under the file's `mode` and `include`.
    recorded: Vec<bool>,
}

impl Recorded {
    /// What the historian records of the program of `paths` under the settings of `text`, the
    /// text of the document `uri`. `None` where the editor does not list it: where `mode` names no
    /// mode or an `include` entry is no glob pattern, both of which the runtime refuses, and in a
    /// program that holds too many values to list.
    pub(super) fn new(paths: &ProgramPaths<'_>, uri: &Url, text: &str) -> Option<Self> {
        let patterns = config_documents::program_patterns(uri, text);
        let mode = patterns.historian_mode?;
        let variables = paths.variables();
        let types = paths.declaration_types();
        let values = super::historian::historian_values(paths, &variables, &types)?;
        let recorded = match mode {
            RecordingMode::All => vec![true; values.len()],
            RecordingMode::Allowlist => {
                let names: Vec<String> = values.iter().map(|(name, _)| name.clone()).collect();
                let mut included = HashSet::new();
                for entry in patterns
                    .patterns
                    .iter()
                    .filter(|pattern| pattern.list == PatternList::HistorianInclude)
                {
                    included.extend(included_names(&entry.text, &names).ok()?);
                }
                names.iter().map(|name| included.contains(name)).collect()
            }
        };
        Some(Self { values, recorded })
    }

    /// Why the historian does not compare `text`, an alert's `variable` that names a value of the
    /// program, in the words of specification 25 §12.6; `None` where it compares it.
    pub(super) fn refusal(&self, text: &str) -> Option<String> {
        let mut named = self.values.iter().zip(&self.recorded);
        let lowered = text.to_ascii_lowercase();
        let message = if let Some(((_, number), recorded)) =
            named.clone().find(|((name, _), _)| name == text)
        {
            match (recorded, number) {
                (false, _) => format!("No `include` entry records `{text}`."),
                (true, false) => format!(
                    "The historian records `{text}` as text, which an alert does not compare."
                ),
                (true, true) => return None,
            }
        } else if let Some(((name, _), _)) = named
            .clone()
            .find(|((name, _), _)| name.eq_ignore_ascii_case(text))
        {
            format!("Letter case counts: the historian names it `{name}`.")
        } else if let Some(((name, _), _)) = named.find(|((name, _), _)| {
            name.to_ascii_lowercase()
                .strip_prefix(&lowered)
                .is_some_and(|rest| rest.starts_with(['.', '[']))
        }) {
            format!(
                "The historian names the values below `{text}` by their own names, such as \
                 `{name}`."
            )
        } else {
            format!("The historian does not record `{text}`.")
        };
        Some(format!("{message} {NEVER_FIRES}"))
    }
}
