//! Structured Text file names (specification 19 §3). Project membership belongs to each reader.

use std::path::Path;

/// Whether the final extension identifies a Structured Text source, regardless of ASCII case.
/// Does not access the filesystem or select a language profile.
#[must_use]
pub fn is_structured_text(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("st") || ext.eq_ignore_ascii_case("pou"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_kinds_follow_the_specification() {
        for name in [
            "Main.st",
            "MAIN.ST",
            "main.St",
            "a.b.pou",
            "lib/Pump.PoU",
            "a.POU",
        ] {
            assert!(is_structured_text(Path::new(name)), "{name}");
        }
        // A substring or an earlier path component must never select a backup or generated SCL.
        for name in [
            "",
            "st",
            ".st",
            "x.st.bak",
            "main.pou/file",
            "file.SCL",
            "a.stx",
        ] {
            assert!(!is_structured_text(Path::new(name)), "{name}");
        }
    }
}
