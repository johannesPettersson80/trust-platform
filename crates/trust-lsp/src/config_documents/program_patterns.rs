//! The glob patterns over the names of the program's variables that `runtime.toml` holds
//! (specification 25 §12.6): each text of `[runtime.opcua] expose`, of `[runtime.ads_server]
//! expose` and `writable`, and of `[runtime.observability] include`, with what the ADS server's
//! and the historian's patterns rest on besides their text. Each text of these lists is a pattern
//! as the runtime decodes it. The editor places a pattern, to list its matches and to underline
//! it, only where the file writes it as a plain quoted text, as a name is (see
//! [`super::program_names`]), but reads every pattern where the lists are read together: a pattern
//! of the ADS server's `expose` written with an escape still publishes its globals to `writable`.

use std::ops::Range;

use smol_str::SmolStr;
use trust_runtime::ads::server::DEFAULT_ADS_SERVER_MAX_STRING_BYTES;
use trust_runtime::historian::RecordingMode;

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
    /// `[runtime.observability] include`: the values that the historian records in `allowlist`
    /// mode.
    HistorianInclude,
}

/// A pattern of a list of `runtime.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProgramPattern {
    /// The pattern, as the runtime reads it.
    pub(crate) text: String,
    /// Its bytes in the document, within its quotes, where the file writes it as a plain quoted
    /// text; `None` for a text with an escape or over several lines, whose bytes are not its text,
    /// which the editor neither lists nor underlines.
    pub(crate) bytes: Option<Range<usize>>,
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
    /// `[runtime.ads_server] max_string_bytes`, as the runtime reads it: 4,096 where the file does
    /// not set it; none where it is no whole number from 1, which the runtime refuses. The ADS
    /// server publishes no `STRING` declared longer.
    pub(crate) ads_max_string_bytes: Option<usize>,
    /// `[runtime.observability] mode`, as the runtime reads it: `all` where the file does not set
    /// it; none where its text names no mode, which the runtime refuses.
    pub(crate) historian_mode: Option<RecordingMode>,
}

impl ProgramPatterns {
    /// The texts of the ADS server's `expose`, as the runtime reads them, written plain or not:
    /// `writable` is read against the globals that they publish.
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

/// `runtime.toml`: the patterns of `[runtime.opcua] expose`, of `[runtime.ads_server] expose` and
/// `writable` and of `[runtime.observability] include`, the ADS server's `symbol_namespace` and
/// `max_string_bytes` and the historian's `mode`.
pub(super) fn runtime_toml(entries: &Entries) -> ProgramPatterns {
    const MAX_STRING_BYTES: [&str; 3] = ["runtime", "ads_server", "max_string_bytes"];
    let mut patterns = ProgramPatterns {
        historian_mode: Some(RecordingMode::All),
        ads_max_string_bytes: Some(DEFAULT_ADS_SERVER_MAX_STRING_BYTES),
        ..ProgramPatterns::default()
    };
    if let Some((_, number)) = entries
        .numbers
        .iter()
        .find(|(key, _)| key == &MAX_STRING_BYTES)
    {
        patterns.ads_max_string_bytes = number
            .filter(|bytes| *bytes >= 1)
            .and_then(|bytes| usize::try_from(bytes).ok());
    }
    for text in &entries.texts {
        let key: Vec<&str> = text.key.iter().map(String::as_str).collect();
        let list = match key.as_slice() {
            ["runtime", "opcua", "expose"] => PatternList::OpcUaExpose,
            ["runtime", "ads_server", "expose"] => PatternList::AdsExpose,
            ["runtime", "ads_server", "writable"] => PatternList::AdsWritable,
            ["runtime", "observability", "include"] => PatternList::HistorianInclude,
            ["runtime", "ads_server", "symbol_namespace"] if !text.element => {
                patterns.symbol_namespace = SmolStr::new(text.text.trim());
                continue;
            }
            // A text is no number of bytes.
            ["runtime", "ads_server", "max_string_bytes"] if !text.element => {
                patterns.ads_max_string_bytes = None;
                continue;
            }
            ["runtime", "observability", "mode"] if !text.element => {
                patterns.historian_mode = RecordingMode::named(&text.text);
                continue;
            }
            _ => continue,
        };
        // A pattern is a text that a list holds. Its bytes are its text only where it is written
        // plain, as a name is: an escape or a text over several lines makes them longer.
        if text.element {
            let plain = text.bytes.len() == text.text.len() + 2;
            patterns.patterns.push(ProgramPattern {
                text: text.text.clone(),
                bytes: plain.then(|| text.bytes.start + 1..text.bytes.end - 1),
                list,
            });
        }
    }
    patterns
}

#[cfg(test)]
#[path = "program_patterns_tests.rs"]
mod tests;
