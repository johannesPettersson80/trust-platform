//! A type's name names its nearest declaration, however the project's files split the declarations
//! (specification 04 §9, rule 5; checklist G438). From the scope that names the type outward, each
//! scope's own declarations come before the names its `USING` directives bring in, two namespaces
//! that the directives of one scope bring in, both declaring the name, make it ambiguous, and a
//! standard function block comes after every scope (IEC 61131-3 Ed.3 §6.9.1: a namespace's members
//! are in its local scope; §6.9.4 Example 1: a block's own `USING` makes `TON` name
//! `Standard.Timers.TON`; Table 65 NOTE: the declarations of one namespace in several files
//! contribute to the same namespace; Table 66, feature 1: `USING Standard.Timers;` in the global
//! namespace, then `TON`).

use crate::common::*;

/// The global `Item`, with a member only it has.
const GLOBAL_ITEM: &str = "TYPE Item : STRUCT global_only : BOOL; END_STRUCT END_TYPE\n";

/// `Mid.Item`, with a member only it has.
const MID_ITEM: &str =
    "NAMESPACE Mid\nTYPE Item : STRUCT mid_only : INT; END_STRUCT END_TYPE\nEND_NAMESPACE\n";

/// `Lib.Item`, with a member only it has.
const LIB_ITEM: &str =
    "NAMESPACE Lib\nTYPE Item : STRUCT lib_only : INT; END_STRUCT END_TYPE\nEND_NAMESPACE\n";

/// `Other.Item`, with a member only it has.
const OTHER_ITEM: &str =
    "NAMESPACE Other\nTYPE Item : STRUCT other_only : INT; END_STRUCT END_TYPE\nEND_NAMESPACE\n";

/// `Lib.TON`, a block named like the standard timer, with an output the timer does not have.
const LIB_TON: &str = "NAMESPACE Lib\nFUNCTION_BLOCK TON\nVAR_OUTPUT lib_only : INT; END_VAR\n\
                       END_FUNCTION_BLOCK\nEND_NAMESPACE\n";

/// The error for `Item` when two declarations of it come in through one scope's directives.
const AMBIGUOUS: &str = "ambiguous type reference to 'Item'; qualify the name";

/// One case: its name, the other files of the project, the pieces of the file that names `Item` and
/// reads the member of the declaration it must name, and the errors that file has.
type Case = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

/// The cases, each file's errors worked out from the rule:
/// - a program in `Mid` names `Mid.Item`, the namespace's own, before the global one;
/// - a program with its own `USING Lib` names `Lib.Item` before the global one;
/// - a program in a namespace with `USING Lib` names `Lib.Item` before the global one;
/// - a program in `Mid` with its own `USING Lib` names `Lib.Item` before `Mid.Item`, as its own
///   scope is nearer than its namespace's;
/// - a program whose one `USING` directive brings in both `Lib.Item` and `Other.Item` has an
///   ambiguous name, an error;
/// - the first two again, `Mid.Item` and `Lib.Item` in another file, with the global `Item` declared
///   in the program's own file: an outer declaration of the own file does not beat a nearer one of
///   another file;
/// - the ambiguous name again, with the global `Item` in the program's own file: the ambiguity of the
///   nearer scope is the error, not the outer declaration;
/// - in the global namespace, `USING Lib` with both `Lib.Item` and a global `Item` names the global
///   `Item`, the namespace's own declaration;
/// - in the global namespace, `USING Lib` makes `TON` name `Lib.TON`, before the standard block;
/// - a program in `NAMESPACE Mid.Inner` names `Mid.Item`, as `Mid` encloses `Mid.Inner` (IEC
///   61131-3 Ed.3 Table 65, feature 2).
const CASES: [Case; 11] = [
    (
        "the namespace's own declaration before the global one",
        &[GLOBAL_ITEM, MID_ITEM],
        &[IN_MID_PROGRAM],
        &[],
    ),
    (
        "the program's own USING before the global declaration",
        &[GLOBAL_ITEM, LIB_ITEM],
        &[OWN_USING_PROGRAM],
        &[],
    ),
    (
        "the namespace's USING before the global declaration",
        &[GLOBAL_ITEM, LIB_ITEM],
        &[
            "NAMESPACE User\nUSING Lib;\nPROGRAM P\nVAR x : Item; i : INT; END_VAR\n\
           i := x.lib_only;\nEND_PROGRAM\nEND_NAMESPACE\n",
        ],
        &[],
    ),
    (
        "the program's own USING before its namespace's declaration",
        &[MID_ITEM, LIB_ITEM],
        &[
            "NAMESPACE Mid\nPROGRAM P\nUSING Lib;\nVAR x : Item; i : INT; END_VAR\n\
           i := x.lib_only;\nEND_PROGRAM\nEND_NAMESPACE\n",
        ],
        &[],
    ),
    (
        "two namespaces of one USING that both declare the name",
        &[LIB_ITEM, OTHER_ITEM],
        &[AMBIGUOUS_PROGRAM],
        &[AMBIGUOUS],
    ),
    (
        "the namespace's declaration in another file before the global one in the own file",
        &[MID_ITEM],
        &[GLOBAL_ITEM, IN_MID_PROGRAM],
        &[],
    ),
    (
        "the program's own USING of another file before the global declaration in the own file",
        &[LIB_ITEM],
        &[GLOBAL_ITEM, OWN_USING_PROGRAM],
        &[],
    ),
    (
        "the ambiguity of the program's USING before the global declaration in the own file",
        &[LIB_ITEM, OTHER_ITEM],
        &[GLOBAL_ITEM, AMBIGUOUS_PROGRAM],
        &[AMBIGUOUS],
    ),
    (
        "the global namespace's own declaration before its USING",
        &[GLOBAL_ITEM, LIB_ITEM],
        &["USING Lib;\nPROGRAM P\nVAR x : Item; b : BOOL; END_VAR\nb := x.global_only;\nEND_PROGRAM\n"],
        &[],
    ),
    (
        "the global namespace's USING before the standard block",
        &[LIB_TON],
        &["USING Lib;\nPROGRAM P\nVAR t : TON; i : INT; END_VAR\ni := t.lib_only;\nEND_PROGRAM\n"],
        &[],
    ),
    (
        "the enclosing namespace's declaration in a namespace declared by a qualified name",
        &[GLOBAL_ITEM, MID_ITEM],
        &["NAMESPACE Mid.Inner\nPROGRAM P\nVAR x : Item; i : INT; END_VAR\ni := x.mid_only;\n\
           END_PROGRAM\nEND_NAMESPACE\n"],
        &[],
    ),
];

/// A program in `Mid` that reads `Mid.Item`'s member.
const IN_MID_PROGRAM: &str = "NAMESPACE Mid\nPROGRAM P\nVAR x : Item; i : INT; END_VAR\n\
                              i := x.mid_only;\nEND_PROGRAM\nEND_NAMESPACE\n";

/// A program with its own `USING Lib` that reads `Lib.Item`'s member.
const OWN_USING_PROGRAM: &str =
    "PROGRAM P\nUSING Lib;\nVAR x : Item; i : INT; END_VAR\ni := x.lib_only;\nEND_PROGRAM\n";

/// A program whose one `USING` directive names `Lib` and `Other`.
const AMBIGUOUS_PROGRAM: &str =
    "PROGRAM P\nUSING Lib, Other;\nVAR x : Item; END_VAR\nEND_PROGRAM\n";

/// Rule 5 of specification 04 §9: each case's file has the same errors when the other declarations
/// are in other files of the project as when they are in its own, the errors the rule gives. Catches
/// a name declared only in other files looked up as the global name first, then the namespace's,
/// then the names of every `USING` directive, the first found taken (G438): the global `Item` for
/// the first three cases ("no field 'mid_only' on struct", "no field 'lib_only' on struct"),
/// `Mid.Item` for the fourth and `Lib.Item`, with no error, for the fifth; an outer declaration of
/// the own file taken before a nearer one of another file: the global `Item` for the sixth to
/// eighth; an ambiguity reported as a name that cannot be resolved; a `USING` taken before the
/// global namespace's own declaration (the ninth); the standard block taken before the global
/// namespace's `USING` (the tenth); and `Mid.Inner` taken as one scope, without `Mid` around it
/// (the eleventh).
#[test]
fn a_type_name_names_its_nearest_declaration_however_the_files_split_the_project() {
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, other_files, own_file, errors) in CASES {
        let errors: Vec<String> = errors.iter().map(|error| (*error).to_string()).collect();
        let own_file = own_file.concat();
        let mut split = other_files.to_vec();
        split.push(&own_file);
        let split_errors = error_messages_by_file(&split).pop().expect("the own file");
        let together = format!("{}{own_file}", other_files.concat());
        let together_errors = error_messages_by_file(&[&together])
            .pop()
            .expect("the one file");
        expected.push((case, errors.clone(), errors));
        actual.push((case, split_errors, together_errors));
    }
    assert_eq!(
        actual, expected,
        "each case: its name, its file's errors with the other declarations in other files, and in one file"
    );
}
