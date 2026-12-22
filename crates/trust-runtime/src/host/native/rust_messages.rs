//! The compiler's messages of a build with Rust crates (specification 48 RU-44): the build's cargo
//! writes each of the compiler's diagnostics as a JSON message (`--message-format json`), which gives
//! the build its report, in cargo's order, and the errors and warnings of the project's crate and the
//! errors of its libraries', each where it is in the crate's files. Cargo also names each crate that it
//! compiled and the library that the compiler wrote for it.
//!
//! The build gives the compiler a name for each crate's folder (`--remap-path-prefix`), `project` for
//! the project's, so a message names a file of that crate `project/src/lib.rs`; the report and the
//! diagnostics name it as the project does, `rust/src/lib.rs`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::cargo_build::LinkedCrate;

/// How grave a diagnostic of the project's crate is: an error fails the build, a warning does not
/// (RU-44).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RustSeverity {
    /// A compiler error.
    Error,
    /// A compiler warning, which fails the build only when the crate denies it.
    Warning,
}

impl RustSeverity {
    /// Its name in a report: `error` or `warning`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

/// A compiler error or warning of the project's crate, or an error of a library's, at its place in the
/// crate's files (specification 48 RU-44).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustDiagnostic {
    /// Whether it is an error or a warning.
    pub severity: RustSeverity,
    /// The compiler's code: an error's (`E0308`) or a lint's (`unused_variables`); none for a
    /// diagnostic without one.
    pub code: Option<String>,
    /// The compiler's message, with the library's name when it is an error of a library's crate.
    pub message: String,
    /// The crate's file, relative to the project, with `/` (`rust/src/lib.rs`); the whole path of a
    /// library's outside the project.
    pub file: String,
    /// The line of its first character, 1-based.
    pub line: u32,
    /// The column of its first character, 1-based, in UTF-16 code units.
    pub column: u32,
    /// The line of its last character, 1-based.
    pub end_line: u32,
    /// The column after its last character, 1-based, in UTF-16 code units.
    pub end_column: u32,
    /// The compiler's text of it, as the report shows it.
    pub rendered: String,
}

/// What the build takes from its cargo's messages.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Messages {
    /// The compiler's text of every message, in cargo's order: the report, with the remarks that
    /// the stack bound reads (`-C remark=prolog-epilog`).
    pub(super) text: String,
    /// The errors and warnings of the project's crate, and the errors of its libraries', that have a
    /// place in the crate's files.
    pub(super) diagnostics: Vec<RustDiagnostic>,
    /// The crates that the compiler compiled for this build or an earlier one of the same sources.
    pub(super) compiled: Vec<CompiledCrate>,
}

/// A crate that the compiler compiled.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct CompiledCrate {
    /// Its package, by the id that cargo's metadata gives it.
    pub(super) package: String,
    /// The library that the compiler wrote for it, to link with or to check with; none for a program.
    pub(super) library: Option<PathBuf>,
}

/// One line of cargo's JSON messages, of which the build reads the compiler's and those of the crates
/// that it compiled.
#[derive(Deserialize)]
struct Line {
    reason: String,
    /// The manifest of the crate that the compiler compiled.
    manifest_path: Option<PathBuf>,
    message: Option<Diagnostic>,
    package_id: Option<String>,
    filenames: Option<Vec<PathBuf>>,
}

/// A diagnostic of the compiler, as it writes it in JSON.
#[derive(Deserialize)]
struct Diagnostic {
    message: String,
    code: Option<Code>,
    level: String,
    spans: Vec<Span>,
    rendered: Option<String>,
}

/// A diagnostic's code.
#[derive(Deserialize)]
struct Code {
    code: String,
}

/// Where a diagnostic lies: 1-based lines and columns, a column counted in characters, the end
/// column after the last character.
#[derive(Deserialize)]
struct Span {
    file_name: String,
    line_start: u32,
    line_end: u32,
    column_start: u32,
    column_end: u32,
    is_primary: bool,
    text: Vec<SpanLine>,
}

/// The text of a line a span covers.
#[derive(Deserialize)]
struct SpanLine {
    text: String,
}

/// The messages of cargo's JSON output `stdout` of a build with `crates`, whose files are named as the
/// project names them; a library's warnings are left out, as a dependency's are (RU-44).
pub(super) fn read(stdout: &[u8], crates: &[LinkedCrate]) -> Messages {
    let mut messages = Messages::default();
    for line in String::from_utf8_lossy(stdout).lines() {
        let Ok(line) = serde_json::from_str::<Line>(line) else {
            continue;
        };
        if line.reason == "compiler-artifact" {
            messages.compiled.extend(compiled(line));
            continue;
        }
        let Some(mut diagnostic) = line.message.filter(|_| line.reason == "compiler-message")
        else {
            continue;
        };
        let library = line
            .manifest_path
            .and_then(|manifest| library(&manifest, crates));
        let severity = severity(&diagnostic.level);
        if library.is_some() && severity == Some(RustSeverity::Warning) {
            continue;
        }
        let mut rendered = in_the_project(
            diagnostic
                .rendered
                .as_deref()
                .unwrap_or(&diagnostic.message),
            crates,
        );
        if let (Some(library), Some(RustSeverity::Error)) = (library, severity) {
            rendered.truncate(rendered.trim_end().len());
            rendered.push_str(&format!("\n  = note: in the library {library}\n\n"));
            diagnostic.message = format!("{} (the library {library})", diagnostic.message);
        }
        messages.text.push_str(&rendered);
        if !rendered.ends_with('\n') {
            messages.text.push('\n');
        }
        if let Some(found) = of_a_crate(&diagnostic, severity, &rendered, crates) {
            messages.diagnostics.push(found);
        }
    }
    messages
}

/// The crate that cargo's message `line` says is compiled.
fn compiled(line: Line) -> Option<CompiledCrate> {
    let mut files = line.filenames.unwrap_or_default().into_iter();
    let library = files.find(|file| {
        let ending = file.extension();
        ending.is_some_and(|ending| ending == "rlib" || ending == "rmeta")
    });
    Some(CompiledCrate {
        package: line.package_id?,
        library,
    })
}

/// The library whose crate, or a crate in its folder, has the manifest `manifest`; none for the
/// project's. A library may lie in the project's folder.
fn library<'c>(manifest: &Path, crates: &'c [LinkedCrate]) -> Option<&'c str> {
    let holds = crates
        .iter()
        .filter(|krate| manifest.starts_with(&krate.folder));
    let nearest = holds.max_by_key(|krate| krate.folder.components().count())?;
    nearest.library.as_deref()
}

/// How grave a diagnostic of the compiler's level `level` is; none for a note or a remark.
fn severity(level: &str) -> Option<RustSeverity> {
    match level {
        "error" | "error: internal compiler error" => Some(RustSeverity::Error),
        "warning" => Some(RustSeverity::Warning),
        _ => None,
    }
}

/// The diagnostic `diagnostic` of one of `crates`, rendered as `rendered`, when it is an error or a
/// warning whose primary span lies in the crate's files.
fn of_a_crate(
    diagnostic: &Diagnostic,
    severity: Option<RustSeverity>,
    rendered: &str,
    crates: &[LinkedCrate],
) -> Option<RustDiagnostic> {
    let span = diagnostic.spans.iter().find(|span| span.is_primary)?;
    let file = crate_file(&span.file_name, crates)?;
    Some(RustDiagnostic {
        severity: severity?,
        code: diagnostic.code.as_ref().map(|code| code.code.clone()),
        message: diagnostic.message.clone(),
        file,
        line: span.line_start,
        column: utf16_column(span.text.first(), span.column_start),
        end_line: span.line_end,
        end_column: utf16_column(span.text.last(), span.column_end),
        rendered: rendered.to_string(),
    })
}

/// The project's name of the compiler's file `file_name` when it lies in the folder of one of `crates`:
/// `project/src/lib.rs`, or `project\src\lib.rs` on Windows, is `<label>/src/lib.rs`, and
/// `src/lib.rs` when the crate is the project's own folder, `.`, as a Rust-first project's is.
fn crate_file(file_name: &str, crates: &[LinkedCrate]) -> Option<String> {
    crates.iter().find_map(|krate| {
        let rest = file_name
            .strip_prefix(&*krate.remapped)?
            .strip_prefix(['/', '\\'])?
            .replace('\\', "/");
        let label = krate.label.trim_start_matches("./").trim_end_matches('/');
        Some(match label {
            "" | "." => rest,
            label => format!("{label}/{rest}"),
        })
    })
}

/// The 1-based column, in UTF-16 code units, of the compiler's character column `column` of the
/// line `line`; `column` itself when the compiler gave no text of the line. A column past the
/// line's text, as an end after its last character is, counts one unit per character beyond it.
fn utf16_column(line: Option<&SpanLine>, column: u32) -> u32 {
    let Some(line) = line else {
        return column;
    };
    let before = usize::try_from(column.saturating_sub(1)).unwrap_or(usize::MAX);
    let units: usize = line.text.chars().take(before).map(char::len_utf16).sum();
    let beyond = before.saturating_sub(line.text.chars().count());
    u32::try_from(units + beyond + 1).unwrap_or(u32::MAX)
}

/// `text` with the files of `crates` named as the project names them: the compiler's location lines,
/// `--> project/src/lib.rs:10:21` and `::: project/src/lib.rs:4:1`, name `<label>/src/lib.rs`.
fn in_the_project(text: &str, crates: &[LinkedCrate]) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let indent = line.len() - line.trim_start().len();
        let (head, rest) = line.split_at(indent);
        let renamed = ["--> ", "::: "].iter().find_map(|arrow| {
            let place = rest.strip_prefix(arrow)?;
            let end = place.find(':').unwrap_or(place.len());
            let file = crate_file(place[..end].trim_end(), crates)?;
            Some(format!("{head}{arrow}{file}{}", &place[end..]))
        });
        out.push_str(renamed.as_deref().unwrap_or(line));
    }
    out
}

#[cfg(test)]
mod tests;
