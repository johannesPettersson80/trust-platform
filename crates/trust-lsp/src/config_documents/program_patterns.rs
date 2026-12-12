//! The glob patterns over the names of the program's variables that `runtime.toml` holds
//! (specification 25 §12.6): each text of `[runtime.opcua] expose` and of `[runtime.ads_server]
//! expose` and `writable`, with what the ADS server's patterns rest on besides their text. A
//! pattern is read only where the file writes it as a plain quoted text, as a name is (see
//! [`super::program_names`]).

use std::ops::Range;

use smol_str::SmolStr;

use super::key_path::Entries;

/// The list of `runtime.toml` that holds a pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatternList {
    /// `[runtime.opcua] expose`: the variables that the OPC UA server publishes.
    OpcUaExpose,
    /// `[runtime.ads_server] expose`: the globals that the ADS server publishes.
    AdsExpose,
    /// `[runtime.ads_server] writable`: the published globals that ADS clients may write.
    AdsWritable,
}

/// A pattern of a list of `runtime.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProgramPattern {
    /// The pattern.
    pub(crate) text: String,
    /// Its bytes in the document, within its quotes.
    pub(crate) bytes: Range<usize>,
    /// The list that holds it.
    pub(crate) list: PatternList,
}

/// The patterns of a document, and what the ADS server's rest on besides their text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProgramPatterns {
    /// Each pattern, in the order of the document.
    pub(crate) patterns: Vec<ProgramPattern>,
    /// `[runtime.ads_server] symbol_namespace`, as the runtime reads it, without the spaces around
    /// it: the ADS server publishes each global under it.
    pub(crate) symbol_namespace: SmolStr,
}

impl ProgramPatterns {
    /// The texts of the ADS server's `expose`, whose globals `writable` is read against.
    pub(crate) fn ads_expose(&self) -> Vec<SmolStr> {
        self.patterns
            .iter()
            .filter(|pattern| pattern.list == PatternList::AdsExpose)
            .map(|pattern| SmolStr::new(&pattern.text))
            .collect()
    }
}

/// A file that holds no pattern.
pub(super) fn none(_entries: &Entries) -> ProgramPatterns {
    ProgramPatterns::default()
}

/// `runtime.toml`: the patterns of `[runtime.opcua] expose` and of `[runtime.ads_server]
/// expose` and `writable`, and the ADS server's `symbol_namespace`.
pub(super) fn runtime_toml(entries: &Entries) -> ProgramPatterns {
    let mut patterns = ProgramPatterns::default();
    for text in &entries.texts {
        let key: Vec<&str> = text.key.iter().map(String::as_str).collect();
        let list = match key.as_slice() {
            ["runtime", "opcua", "expose"] => PatternList::OpcUaExpose,
            ["runtime", "ads_server", "expose"] => PatternList::AdsExpose,
            ["runtime", "ads_server", "writable"] => PatternList::AdsWritable,
            ["runtime", "ads_server", "symbol_namespace"] if !text.element => {
                patterns.symbol_namespace = SmolStr::new(text.text.trim());
                continue;
            }
            _ => continue,
        };
        // A pattern is a text that a list holds, written plain, as a name is.
        if text.element && text.bytes.len() == text.text.len() + 2 {
            patterns.patterns.push(ProgramPattern {
                text: text.text.clone(),
                bytes: text.bytes.start + 1..text.bytes.end - 1,
                list,
            });
        }
    }
    patterns
}

#[cfg(test)]
#[path = "program_patterns_tests.rs"]
mod tests;
