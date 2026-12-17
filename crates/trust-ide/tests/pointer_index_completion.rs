//! Member completion on an element (specification 02 §4.2, "Pointer index"): `p[i]` is a value of
//! the type `p` points to, and `a[i]` a value of the array's element type, so a dot after either
//! offers that type's members.

use text_size::TextSize;

use trust_hir::db::{FileId, SourceDatabase};
use trust_hir::Database;
use trust_ide::completion::complete;

/// The labels that completion offers after `receiver` and a dot, in a program that declares an
/// array of `Pair` and a pointer to one.
fn labels_after_dot(receiver: &str) -> Vec<String> {
    let source = format!(
        "TYPE Pair : STRUCT left : INT; right : INT; END_STRUCT END_TYPE\n\
        PROGRAM Main\n\
        VAR\n    pairs : ARRAY[0..3] OF Pair;\n    p : POINTER TO Pair;\nEND_VAR\n\
        p := ADR(pairs[0]);\n\
        {receiver}.\n\
        END_PROGRAM\n"
    );
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(file, source.clone());
    let typed = format!("{receiver}.");
    let position = TextSize::from((source.find(&typed).unwrap() + typed.len()) as u32);
    complete(&db, file, position)
        .iter()
        .map(|item| item.label.to_string())
        .collect()
}

/// A dot after `p[1]`, where `p` is a `POINTER TO Pair`, offers the fields of `Pair`. Catches an
/// element that the editor types as the pointer itself, which has no members: the list would be
/// empty and the fields would have to be typed from memory.
#[test]
fn a_dot_after_a_pointer_element_offers_the_fields_of_the_pointed_to_type() {
    let labels = labels_after_dot("p[1]");
    for field in ["left", "right"] {
        assert!(
            labels.iter().any(|label| label == field),
            "{field} is offered after `p[1].`, got {labels:?}"
        );
    }
}

/// A dot after `pairs[1]`, an element of an array of `Pair`, offers the fields of `Pair` too.
/// Catches a fix for pointer elements that leaves the array element, the same expression, typed as
/// the array.
#[test]
fn a_dot_after_an_array_element_offers_the_fields_of_the_element_type() {
    let labels = labels_after_dot("pairs[1]");
    for field in ["left", "right"] {
        assert!(
            labels.iter().any(|label| label == field),
            "{field} is offered after `pairs[1].`, got {labels:?}"
        );
    }
}

/// A dot after the pointer itself offers no field: the fields belong to what it points to, and
/// are reached through `p^` or `p[i]`. Catches a completion that takes a pointer for the value it
/// points to, so that `p.` offers fields that the compiler refuses.
#[test]
fn a_dot_after_the_pointer_itself_offers_no_field() {
    let labels = labels_after_dot("p");
    for field in ["left", "right"] {
        assert!(
            !labels.iter().any(|label| label == field),
            "{field} is not offered after `p.`, got {labels:?}"
        );
    }
}
