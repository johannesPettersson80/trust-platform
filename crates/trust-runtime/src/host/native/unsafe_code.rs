//! The `unsafe` code in the sources of a crate, and the names that the SDK keeps for generated code
//! (specification 48 RU-20, RU-43). The compiler's lint `unsafe_code` names the former, but not what a macro
//! of one crate writes into another, so the build looks for both in the text of the crate's files, a macro's
//! among them. A crate has no other code, since no procedural macro of the scan crate graph writes any.

use std::fmt;
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};

/// The keyword.
const KEYWORD: &str = "unsafe";

/// The macro that writes machine code into the module, which needs the keyword in no edition.
const ASSEMBLY: &str = "global_asm";

/// The attributes that give an item a name or a place of its own in the module, which need the keyword
/// only since edition 2024.
const ATTRIBUTES: [&str; 3] = ["no_mangle", "export_name", "link_section"];

/// The names of `trust-plc` that only the code of its macros and of the build uses, which trusts what
/// these are given: with one of them a crate could do what `unsafe` code does.
pub(super) const GENERATED_ONLY: [&str; 7] = [
    "__private",
    "__numbered",
    "__at",
    "__from_bytes",
    "__from_units",
    "__call_structured_text",
    "__state",
];

/// A place of `unsafe` code, or of a name that the SDK keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) file: PathBuf,
    /// The line, from 1.
    pub(super) line: usize,
    /// The word that makes the code `unsafe`, or the name.
    pub(super) word: &'static str,
}

impl Place {
    /// Whether it is a place of a name that the SDK keeps for generated code.
    pub(super) fn is_a_kept_name(&self) -> bool {
        GENERATED_ONLY.contains(&self.word)
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { file, line, word } = self;
        f.write_str("`unsafe` code")?;
        if *word != KEYWORD {
            write!(f, " (`{word}`)")?;
        }
        write!(f, " at {}:{line}", file.display())
    }
}

/// The places of the keyword `unsafe` and of the names that the SDK keeps in the Rust files below
/// `folder`, in the order of their paths. A file that does not read as Rust, such as a template, is
/// passed over: [`in_compiled`] reads each file that the compiler read.
pub(super) fn words_below(folder: &Path) -> Vec<Place> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(current) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if is_rust(&path) {
                files.push(path);
            }
        }
    }
    files.sort();
    let places = files.iter().filter_map(|file| in_compiled(file).ok());
    places
        .flatten()
        .filter(|place| place.word == KEYWORD || place.is_a_kept_name())
        .collect()
}

/// The places of `unsafe` code and of the names that the SDK keeps in `file`, which the compiler read for a
/// crate. The compiler does not say how the crate takes a file, so the text of one whose name does not end in
/// `.rs` tells whether it is code ([`is_code`]): a README that is the crate's documentation is none, nor is a
/// table of bytes.
///
/// # Errors
///
/// Why the file cannot be read.
pub(super) fn in_compiled(file: &Path) -> Result<Vec<Place>, String> {
    let rust = is_rust(file);
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    let read = String::from_utf8(bytes)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            let tokens = text.parse::<TokenStream>();
            let tokens = tokens.map_err(|error| error.to_string())?;
            Ok((lines_with(tokens), text))
        });
    let lines = match read {
        Ok((lines, text)) if rust || lines.is_empty() || is_code(&text) => lines,
        Err(error) if rust => return Err(error),
        _ => return Ok(Vec::new()),
    };
    let place = |(line, word)| Place {
        file: file.to_path_buf(),
        line,
        word,
    };
    Ok(lines.into_iter().map(place).collect())
}

/// Whether `text` reads as what a crate can take in as code with `include!` or the attribute `path`: items, or
/// an expression.
fn is_code(text: &str) -> bool {
    syn::parse_file(text).is_ok() || syn::parse_str::<syn::Expr>(text).is_ok()
}

fn is_rust(file: &Path) -> bool {
    file.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"))
}

/// The lines of `text` with `unsafe` code or a name that the SDK keeps, in their order, each with its word. The
/// name of an attribute counts in the brackets of an attribute, and in a macro's, whose tokens can become one.
fn lines_with(text: TokenStream) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    // The texts still to read, each with whether its names can be an attribute's.
    let mut texts = vec![(text, false)];
    while let Some((tokens, attribute)) = texts.pop() {
        // Whether the token before was a `#` or a `!`, behind which an attribute's and a macro's brackets
        // stand.
        let mut opens = false;
        for token in tokens {
            let opened = std::mem::take(&mut opens);
            match token {
                TokenTree::Ident(ident) => {
                    if let Some(word) = searched(&ident.to_string(), attribute) {
                        found.push((ident.span().start().line, word));
                    }
                }
                TokenTree::Group(group) => texts.push((group.stream(), attribute || opened)),
                TokenTree::Punct(sign) => opens = matches!(sign.as_char(), '#' | '!'),
                TokenTree::Literal(_) => {}
            }
        }
    }
    // One word for a line, the keyword first: `#[unsafe(no_mangle)]` is one place. A kept name comes last:
    // in a crate that the SDK does not serve it counts for nothing.
    found.sort_by_key(|(line, word)| (*line, GENERATED_ONLY.contains(word), *word != KEYWORD));
    found.dedup_by_key(|(line, _)| *line);
    found
}

/// The word that the build looks for and the name `written` is: the keyword, the macro of machine code, the
/// name of an attribute where it can be one's, `attribute`, and a name that the SDK keeps.
fn searched(written: &str, attribute: bool) -> Option<&'static str> {
    if written == KEYWORD {
        return Some(KEYWORD);
    }
    // `r#no_mangle` is the same name.
    let name = written.strip_prefix("r#").unwrap_or(written);
    let attributes = ATTRIBUTES.into_iter().filter(|_| attribute);
    let mut words = attributes.chain([ASSEMBLY]).chain(GENERATED_ONLY);
    words.find(|word| *word == name)
}

/// The files that the compiler read for the crate whose library it wrote as `library`, as it lists them in
/// the dependency file beside the library: `gain-<hash>.d` for `libgain-<hash>.rlib`.
///
/// # Errors
///
/// Why there is no such list.
pub(super) fn files_read(library: &Path) -> Result<Vec<PathBuf>, String> {
    let name = library.file_stem().and_then(|name| name.to_str());
    let name = name.and_then(|name| name.strip_prefix("lib"));
    let list = library.with_file_name(format!("{}.d", name.unwrap_or_default()));
    let text =
        std::fs::read_to_string(&list).map_err(|error| format!("{}: {error}", list.display()))?;
    let files = listed(&text);
    if files.is_empty() {
        return Err(format!("{} names no file", list.display()));
    }
    Ok(files)
}

/// The files that the dependency file `text` lists: each stands in a line of its own before a `:`, its
/// spaces written as `\ `.
fn listed(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.strip_suffix(':'))
        .map(|file| PathBuf::from(file.replace("\\ ", " ")))
        .collect()
}

#[cfg(test)]
#[path = "unsafe_code_tests.rs"]
mod tests;
