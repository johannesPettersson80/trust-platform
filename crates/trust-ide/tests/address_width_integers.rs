//! CODESYS's integers as wide as an address, `__XINT`, `__UXINT` and `__XWORD`, in the editor
//! (specification 02 §1, "Address-Width Integers"): a type annotation offers them, they are
//! coloured as the types they are, and a hover names a variable's type as it is declared.

use text_size::TextSize;

use trust_hir::db::{FileId, SourceDatabase};
use trust_hir::Database;
use trust_ide::completion::{complete, CompletionKind};
use trust_ide::hover;
use trust_ide::semantic_tokens::{semantic_tokens, SemanticTokenType};

const NAMES: [&str; 3] = ["__XINT", "__UXINT", "__XWORD"];

fn setup(source: &str) -> (Database, FileId) {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    (db, file)
}

/// A type annotation offers each of the three as a type. Catches a completion list that holds the
/// IEC types only, which left CODESYS's three to be typed from memory.
#[test]
fn a_type_annotation_offers_the_address_width_integers() {
    let source = "PROGRAM Test VAR x : END_VAR END_PROGRAM";
    let (db, file) = setup(source);
    let position = TextSize::from(source.find(": ").unwrap() as u32 + 2);
    let completions = complete(&db, file, position);
    for name in NAMES {
        let item = completions
            .iter()
            .find(|item| item.label == name)
            .unwrap_or_else(|| panic!("{name} is offered"));
        assert!(matches!(item.kind, CompletionKind::Type), "{name}");
    }
}

/// Each of the three in a declaration is a type token, as `LINT` is. Catches a keyword that the
/// editor leaves uncoloured, or colours as a plain keyword.
#[test]
fn the_address_width_integers_are_coloured_as_types() {
    let source = "PROGRAM Test\nVAR a : __XINT; b : __UXINT; c : __XWORD; END_VAR\nEND_PROGRAM\n";
    let (db, file) = setup(source);
    let tokens = semantic_tokens(&db, file);
    for name in NAMES {
        let start = source.find(name).unwrap() as u32;
        let token = tokens
            .iter()
            .find(|token| u32::from(token.range.start()) == start)
            .unwrap_or_else(|| panic!("{name} has a token"));
        assert_eq!(token.token_type, SemanticTokenType::Type, "{name}");
    }
}

/// A hover on a variable shows the type it is declared with, not the 64-bit type it is checked as.
/// Catches the three registered as no types of their own, which hid the names the program wrote.
#[test]
fn a_hover_names_the_type_as_it_is_declared() {
    let source = "PROGRAM Test\nVAR\n    a : __XINT;\n    b : __UXINT;\n    c : __XWORD;\nEND_VAR\nEND_PROGRAM\n";
    let (db, file) = setup(source);
    for (variable, shown) in [
        ("a : __XINT", "a : __XINT"),
        ("b : __UXINT", "b : __UXINT"),
        ("c : __XWORD", "c : __XWORD"),
    ] {
        let offset = TextSize::from(source.find(variable).unwrap() as u32);
        let hover = hover(&db, file, offset).expect("a hover");
        assert!(
            hover.contents.contains(shown),
            "{shown} in {}",
            hover.contents
        );
    }
}
