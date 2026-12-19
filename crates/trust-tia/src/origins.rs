//! Final-byte source locations for a generated document (specification 53 §6).

use std::ops::Range;

use serde::Serialize;

use crate::body::Span;

#[derive(Debug, Serialize)]
pub struct Origin {
    pub generated: Range<usize>,
    pub file: String,
    pub source: Span,
}

#[derive(Debug, Serialize)]
pub struct Document {
    pub path: String,
    pub object: String,
    pub text: String,
    pub origins: Vec<Origin>,
}

impl Document {
    pub(crate) fn new(folder: &str, name: &str, extension: &str) -> Self {
        Self {
            path: format!("{folder}/{name}.{extension}"),
            object: name.into(),
            text: "\u{feff}// truST offline draft - unverified in TIA\r\n".into(),
            origins: Vec::new(),
        }
    }

    pub(crate) fn mark(&mut self, start: usize, file: &str, span: Span) {
        self.origins.push(Origin {
            generated: start..self.text.len(),
            file: file.into(),
            source: span,
        });
    }

    pub(crate) fn token(&mut self, text: &str, file: &str, span: Span) {
        let start = self.text.len();
        self.text.push_str(text);
        self.mark(start, file, span);
    }

    /// Resolve a byte within this exact document. A missing range leaves
    /// only the object identity. A mid-codepoint offset is never rounded.
    #[must_use]
    pub fn origin_at(&self, byte: usize) -> Option<&Origin> {
        if !self.text.is_char_boundary(byte) {
            return None;
        }
        let matches = self.origins.iter().filter(|o| o.generated.contains(&byte));
        let best = matches.clone().min_by_key(|o| o.generated.len())?;
        if matches
            .filter(|o| o.generated.len() == best.generated.len())
            .count()
            == 1
        {
            Some(best)
        } else {
            None
        }
    }

    /// One-based line and zero-based UTF-16 column, excluding BOM and line
    /// endings. Callers must establish the producer's coordinate system.
    #[must_use]
    pub fn byte_at_utf16(&self, line: usize, column: usize) -> Option<usize> {
        let text = self.text.strip_prefix('\u{feff}').unwrap_or(&self.text);
        let mut start = self.text.len() - text.len();
        let mut lines = text.split_inclusive('\n');
        for _ in 0..line.checked_sub(1)? {
            start += lines.next()?.len();
        }
        let content = lines.next()?.trim_end_matches(['\r', '\n']);
        let mut units = 0;
        for (byte, ch) in content.char_indices() {
            if units == column {
                return Some(start + byte);
            }
            units += ch.len_utf16();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_map_survives_bom_crlf() {
        let mut doc = Document::new("scl", "Pump", "scl");
        doc.text.push_str("// Å🌱\r\n");
        let outer = doc.text.len();
        doc.text.push_str("Å🌱 ");
        doc.token("#Motor", "src/Control.st", Span { start: 51, end: 57 });
        doc.mark(outer, "src/Control.st", Span { start: 44, end: 57 });
        // The emoji occupies two UTF-16 units and four UTF-8 bytes.
        assert_eq!(doc.byte_at_utf16(1, 0), Some(3));
        assert_eq!(doc.byte_at_utf16(3, 2), None);
        let byte = doc.byte_at_utf16(3, 4).unwrap();
        assert_eq!(byte, outer + 7);
        assert_eq!(doc.origin_at(byte).unwrap().source.start, 51);
        assert_eq!(doc.origin_at(outer).unwrap().source.start, 44);
        assert!(doc.origin_at(outer + 1).is_none());
        assert!(doc.origin_at(0).is_none());
        assert!(doc.origin_at(byte + 6).is_none());
        assert_eq!(doc.byte_at_utf16(3, 10), None);
        assert_eq!(doc.byte_at_utf16(0, 0), None);
    }
}
