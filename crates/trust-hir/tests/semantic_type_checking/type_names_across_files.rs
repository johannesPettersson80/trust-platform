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
///   61131-3 Ed.3 Table 65, feature 2);
/// - a method of an interface in a namespace with `USING Lib` names `Lib.Item` before the global
///   one, as a program there does: an interface is no namespace, so its namespace's `USING` is the
///   next scope's.
const CASES: [Case; 12] = [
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
    (
        "the namespace's USING before the global declaration, for an interface's method",
        &[GLOBAL_ITEM, LIB_ITEM],
        &["NAMESPACE User\nUSING Lib;\nINTERFACE Source\nMETHOD Take : INT\n\
           VAR_INPUT x : Item; END_VAR\nEND_METHOD\nEND_INTERFACE\nEND_NAMESPACE\nPROGRAM P\n\
           VAR s : User.Source; v : Lib.Item; i : INT; END_VAR\ni := s.Take(x := v);\nEND_PROGRAM\n"],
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
/// namespace's `USING` (the tenth); `Mid.Inner` taken as one scope, without `Mid` around it
/// (the eleventh); and an interface's scope taken as a namespace, which left `User` before its
/// `USING` was read, so that the method's parameter named the global `Item` (the twelfth).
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

/// `Mid.Derived`, which extends `Item`, and a program that reads the member only `Mid.Item` has and
/// copies the structure to a `Mid.Item`.
const MID_DERIVED: &str = "NAMESPACE Mid\nTYPE Derived EXTENDS Item : STRUCT own : INT; END_STRUCT \
                           END_TYPE\nEND_NAMESPACE\nPROGRAM P\nVAR d : Mid.Derived; base : Mid.Item; \
                           i : INT; END_VAR\ni := d.mid_only;\nbase := d;\nEND_PROGRAM\n";

/// `User.Derived`, which extends `Item` in a namespace whose one `USING` directive names `Lib` and
/// `Other`.
const AMBIGUOUS_DERIVED: &str = "NAMESPACE User\nUSING Lib, Other;\nTYPE Derived EXTENDS Item : \
                                 STRUCT own : INT; END_STRUCT END_TYPE\nEND_NAMESPACE\n";

/// The cases of a structure's base (specification 02 §3.5.1), each file's errors worked out from
/// rule 5, which looks the base's name up from where the derived structure is declared:
/// - a structure in `Mid` extends `Mid.Item`, the namespace's own, before the global one;
/// - a structure in `NAMESPACE Mid.Inner` extends `Mid.Item`, as `Mid` encloses `Mid.Inner`;
/// - a structure in a namespace with `USING Lib` extends `Lib.Item` before the global one;
/// - a global structure, with `USING Lib` in the global namespace, extends the global `Item`, the
///   namespace's own declaration;
/// - a qualified base, `Lib.Item`, names that declaration;
/// - a base whose namespace's one `USING` directive brings in both `Lib.Item` and `Other.Item` is
///   ambiguous, an error;
/// - the first again, `Mid.Item` in another file and the global `Item` in the structure's own file;
/// - the ambiguous base again, with the global `Item` in the structure's own file.
///
/// Each program reads a member only the expected base has and copies the derived structure to that
/// base (`base := derived`).
const BASE_CASES: [Case; 8] = [
    (
        "a structure in a namespace extends the namespace's own declaration before the global one",
        &[GLOBAL_ITEM, MID_ITEM],
        &[MID_DERIVED],
        &[],
    ),
    (
        "a structure in a nested namespace extends the enclosing namespace's declaration",
        &[MID_ITEM],
        &["NAMESPACE Mid.Inner\nTYPE Derived EXTENDS Item : STRUCT own : INT; END_STRUCT END_TYPE\n\
           END_NAMESPACE\nPROGRAM P\nVAR d : Mid.Inner.Derived; base : Mid.Item; i : INT; END_VAR\n\
           i := d.mid_only;\nbase := d;\nEND_PROGRAM\n"],
        &[],
    ),
    (
        "a structure in a namespace with USING extends the declaration it brings in before the global one",
        &[GLOBAL_ITEM, LIB_ITEM],
        &["NAMESPACE User\nUSING Lib;\nTYPE Derived EXTENDS Item : STRUCT own : INT; END_STRUCT \
           END_TYPE\nEND_NAMESPACE\nPROGRAM P\nVAR d : User.Derived; base : Lib.Item; i : INT; \
           END_VAR\ni := d.lib_only;\nbase := d;\nEND_PROGRAM\n"],
        &[],
    ),
    (
        "a global structure extends the global declaration before the global namespace's USING",
        &[GLOBAL_ITEM, LIB_ITEM],
        &["USING Lib;\nTYPE Derived EXTENDS Item : STRUCT own : INT; END_STRUCT END_TYPE\nPROGRAM P\n\
           VAR d : Derived; base : Item; b : BOOL; END_VAR\nb := d.global_only;\nbase := d;\n\
           END_PROGRAM\n"],
        &[],
    ),
    (
        "a qualified base names the declaration of that name",
        &[GLOBAL_ITEM, LIB_ITEM],
        &["TYPE Derived EXTENDS Lib.Item : STRUCT own : INT; END_STRUCT END_TYPE\nPROGRAM P\n\
           VAR d : Derived; base : Lib.Item; i : INT; END_VAR\ni := d.lib_only;\nbase := d;\n\
           END_PROGRAM\n"],
        &[],
    ),
    (
        "a base that two namespaces of one USING both declare",
        &[LIB_ITEM, OTHER_ITEM],
        &[AMBIGUOUS_DERIVED],
        &[AMBIGUOUS],
    ),
    (
        "the namespace's base in another file before the global one in the own file",
        &[MID_ITEM],
        &[GLOBAL_ITEM, MID_DERIVED],
        &[],
    ),
    (
        "the ambiguity of the namespace's USING before the global base in the own file",
        &[LIB_ITEM, OTHER_ITEM],
        &[GLOBAL_ITEM, AMBIGUOUS_DERIVED],
        &[AMBIGUOUS],
    ),
];

/// Specification 02 §3.5.1 with rule 5 of specification 04 §9: a structure's base is the nearest
/// declaration of its name, with the same errors when the declarations are in other files of the
/// project as when they are in the structure's own file. Catches the base looked up as a global
/// name, as before G443 or once recorded as written: the global `Item`'s members and no copy to
/// the right base for the first, third and seventh cases ("no field 'mid_only' on struct",
/// "cannot assign 'Mid.Derived' to 'Mid.Item'"), and no base at all for the second, whose project
/// has no global `Item` ("cannot resolve type 'Item'"); an ambiguous base reported as a name that
/// cannot be resolved (the sixth) or taken as the global `Item` without an error (the eighth); and
/// the inheritance checks looking up the name written in the clause rather than the base recorded
/// for it ("cannot resolve type 'Item'" for the second).
#[test]
fn a_structures_base_names_its_nearest_declaration_however_the_files_split_the_project() {
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, other_files, own_file, errors) in BASE_CASES {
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

/// One case of a structure used in another file than its own: its name, the files that declare the
/// `Item`s, the structure's file, the program's file, which uses the structure, and the errors the
/// program's file has.
type MemberCase = (
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static str,
    &'static [&'static str],
);

/// The cases of a structure's member types and base, each worked out from rule 5, which looks a
/// name up from where the structure is declared, in the structure's file, whichever file uses it:
/// - a member of a structure in `Mid` has `Mid.Item`, the namespace's own, before the global one;
/// - a member of a structure in a namespace with `USING Lib` has `Lib.Item` before the global one;
/// - a member of a structure whose file says `USING Lib` has `Lib.Item`;
/// - a member of a global structure has the global `Item` where the program's own `USING Lib`
///   would bring in a `Lib.Item` that the program's file declares: the program's directives say
///   nothing about the structure;
/// - a structure in a namespace with `USING Lib` extends `Lib.Item` before the global one;
/// - a member of a global structure has the function block `Counter` that the program's file
///   declares, a global declaration of the project like any other.
///
/// Each program reads a member only the expected `Item` or block has.
const MEMBER_CASES: [MemberCase; 6] = [
    (
        "a member of a structure in a namespace has the namespace's own declaration",
        &[GLOBAL_ITEM, MID_ITEM],
        "NAMESPACE Mid\nTYPE Box : STRUCT x : Item; END_STRUCT END_TYPE\nEND_NAMESPACE\n",
        "PROGRAM P\nVAR b : Mid.Box; i : INT; END_VAR\ni := b.x.mid_only;\nEND_PROGRAM\n",
        &[],
    ),
    (
        "a member of a structure in a namespace with USING has the declaration it brings in",
        &[GLOBAL_ITEM, LIB_ITEM],
        "NAMESPACE User\nUSING Lib;\nTYPE Box : STRUCT x : Item; END_STRUCT END_TYPE\n\
         END_NAMESPACE\n",
        "PROGRAM P\nVAR b : User.Box; i : INT; END_VAR\ni := b.x.lib_only;\nEND_PROGRAM\n",
        &[],
    ),
    (
        "a member of a structure under its file's USING has the declaration it brings in",
        &[LIB_ITEM],
        "USING Lib;\nNAMESPACE User\nTYPE Box : STRUCT x : Item; END_STRUCT END_TYPE\n\
         END_NAMESPACE\n",
        "PROGRAM P\nVAR b : User.Box; i : INT; END_VAR\ni := b.x.lib_only;\nEND_PROGRAM\n",
        &[],
    ),
    (
        "a member of a global structure has the global declaration whatever the program's USING",
        &[GLOBAL_ITEM],
        "TYPE Box : STRUCT x : Item; END_STRUCT END_TYPE\n",
        "NAMESPACE Lib\nTYPE Item : STRUCT lib_only : INT; END_STRUCT END_TYPE\nEND_NAMESPACE\n\
         PROGRAM P\nUSING Lib;\nVAR b : Box; f : BOOL; END_VAR\nf := b.x.global_only;\n\
         END_PROGRAM\n",
        &[],
    ),
    (
        "a structure in a namespace with USING extends the declaration it brings in",
        &[GLOBAL_ITEM, LIB_ITEM],
        "NAMESPACE User\nUSING Lib;\nTYPE Derived EXTENDS Item : STRUCT own : INT; END_STRUCT \
         END_TYPE\nEND_NAMESPACE\n",
        "PROGRAM P\nVAR d : User.Derived; base : Lib.Item; i : INT; END_VAR\ni := d.lib_only;\n\
         base := d;\nEND_PROGRAM\n",
        &[],
    ),
    (
        "a member of a global structure has a block that the program's file declares",
        &[],
        "TYPE Box : STRUCT x : Counter; END_STRUCT END_TYPE\n",
        "FUNCTION_BLOCK Counter\nVAR_OUTPUT count : INT; END_VAR\nEND_FUNCTION_BLOCK\n\
         PROGRAM P\nVAR b : Box; i : INT; END_VAR\ni := b.x.count;\nEND_PROGRAM\n",
        &[],
    ),
];

/// Rule 5 of specification 04 §9 for a structure that another file uses: its member types and its
/// base are the nearest declarations of their names where the structure is declared, so the
/// program's file has the same errors when the structure is in another file, alone or beside the
/// `Item`s, as when everything is in one file. Catches the lookup that importing the structure did
/// before G440, as if its member types were written where the program uses it: the program's own
/// scopes and `USING` directives, then the global name, then the structure's namespace's, the
/// structure's file's directives never read. That gave the global `Item` in the first two cases
/// ("no field 'mid_only' on struct", "no field 'lib_only' on struct"), no `Item` in the third
/// ("cannot resolve type 'Item'"), and `Lib.Item` through the program's `USING` in the fourth
/// ("no field 'global_only' on struct"). The last two cases held before G440 and guard the new
/// lookup: the structure's own file records its base's full name (G438), and the program's file
/// is a file of the project like any other.
#[test]
fn a_structures_member_types_are_read_where_it_is_declared_whichever_file_uses_it() {
    let (actual, expected) = program_errors_in_each_arrangement(&MEMBER_CASES);
    assert_eq!(
        actual, expected,
        "each case: its name, the program file's errors with every declaration in a file of its own, \
         with the declarations in one other file, and with everything in one file"
    );
}

/// A case's name and the errors of its program's file in each arrangement of the project's files.
type Arrangements = (&'static str, Vec<String>, Vec<String>, Vec<String>);

/// For each case, the errors that its program's file has, and those the case expects, with every
/// declaration in a file of its own, with the declarations in one other file, and with everything
/// in one file.
fn program_errors_in_each_arrangement(
    cases: &[MemberCase],
) -> (Vec<Arrangements>, Vec<Arrangements>) {
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, item_files, structure, program, errors) in cases {
        let errors: Vec<String> = errors.iter().map(|error| (*error).to_string()).collect();
        let mut apart = item_files.to_vec();
        apart.push(structure);
        apart.push(program);
        let apart_errors = error_messages_by_file(&apart)
            .pop()
            .expect("the program's file");
        let declarations = format!("{}{structure}", item_files.concat());
        let beside_errors = error_messages_by_file(&[&declarations, program])
            .pop()
            .expect("the program's file");
        let together = format!("{declarations}{program}");
        let together_errors = error_messages_by_file(&[&together])
            .pop()
            .expect("the one file");
        expected.push((*case, errors.clone(), errors.clone(), errors));
        actual.push((*case, apart_errors, beside_errors, together_errors));
    }
    (actual, expected)
}

/// The cases of a `USING` directive that a file holds after a declaration, each worked out from
/// rule 2 of specification 04 §9, under which the directive applies to every declaration of its
/// file wherever it is written, and rule 5:
/// - a member of a structure declared before its file's `USING Lib` has `Lib.Item`;
/// - a structure declared before its file's `USING Lib` extends `Lib.Item`;
/// - a variable of a program declared before its file's `USING Lib` has `Lib.TON`, before the
///   standard block, as with the directive first (Table 66, feature 1).
///
/// Each program reads a member only `Lib.Item` or `Lib.TON` has.
const LATE_USING_CASES: [MemberCase; 3] = [
    (
        "a member of a structure has the declaration that its file's later USING brings in",
        &[LIB_ITEM],
        "TYPE Box : STRUCT x : Item; END_STRUCT END_TYPE\nUSING Lib;\n",
        "PROGRAM P\nVAR b : Box; i : INT; END_VAR\ni := b.x.lib_only;\nEND_PROGRAM\n",
        &[],
    ),
    (
        "a structure extends the declaration that its file's later USING brings in",
        &[LIB_ITEM],
        "TYPE Derived EXTENDS Item : STRUCT own : INT; END_STRUCT END_TYPE\nUSING Lib;\n",
        "PROGRAM P\nVAR d : Derived; i : INT; END_VAR\ni := d.lib_only;\nEND_PROGRAM\n",
        &[],
    ),
    (
        "a variable of a program has the block that its file's later USING brings in",
        &[LIB_TON],
        "",
        "PROGRAM P\nVAR t : TON; i : INT; END_VAR\ni := t.lib_only;\nEND_PROGRAM\nUSING Lib;\n",
        &[],
    ),
];

/// Rule 2 of specification 04 §9 (IEC 61131-3 Ed.3 §6.9.4: a directive enables its namespaces "in
/// the enclosing namespace"): a `USING` directive that a file holds after a declaration applies to
/// that declaration too, so the program's file has no error in any arrangement of the project's
/// files. Catches the file's own declarations collected in document order (G461), measured with
/// the collector before the fix: the structure's base written before the directive could not be
/// resolved ("cannot resolve type 'Item'", "no field 'lib_only' on struct"), and the program's
/// `TON` written before it named the standard block ("no member 'lib_only' on type"), while the
/// compiler, which reads every directive of the file, built `Lib.TON`. The first case guards a
/// late directive that applies to nothing.
#[test]
fn a_files_using_applies_to_every_declaration_of_the_file_wherever_it_is_written() {
    let (actual, expected) = program_errors_in_each_arrangement(&LATE_USING_CASES);
    assert_eq!(
        actual, expected,
        "each case: its name, the program file's errors with every declaration in a file of its own, \
         with the declarations in one other file, and with everything in one file"
    );
}

/// `Lib.Base` and `Lib.Shape`, a block with an output only it has, and an interface.
const LIB_BASES: &str = "NAMESPACE Lib\nFUNCTION_BLOCK Base\nVAR_OUTPUT lib_only : INT; END_VAR\n\
                         END_FUNCTION_BLOCK\nINTERFACE Shape\nEND_INTERFACE\nEND_NAMESPACE\n";

/// `Other.Base` and `Other.Shape`, a block with an output only it has, and an interface.
const OTHER_BASES: &str = "NAMESPACE Other\nFUNCTION_BLOCK Base\nVAR_OUTPUT other_only : INT; \
                           END_VAR\nEND_FUNCTION_BLOCK\nINTERFACE Shape\nEND_INTERFACE\n\
                           END_NAMESPACE\n";

/// The global `Base` and `Shape`, a block with an output only it has, and an interface.
const GLOBAL_BASES: &str = "FUNCTION_BLOCK Base\nVAR_OUTPUT global_only : BOOL; END_VAR\n\
                            END_FUNCTION_BLOCK\nINTERFACE Shape\nEND_INTERFACE\n";

/// A block in a namespace whose one `USING` directive names `Lib` and `Other`, extending `Base`.
const AMBIGUOUS_BLOCK_BASE: &str = "NAMESPACE User\nUSING Lib, Other;\nFUNCTION_BLOCK Derived \
                                    EXTENDS Base\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n";

/// A block in that namespace implementing `Shape`.
const AMBIGUOUS_IMPLEMENTED: &str = "NAMESPACE User\nUSING Lib, Other;\nFUNCTION_BLOCK Derived \
                                     IMPLEMENTS Shape\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n";

/// An interface in that namespace extending `Shape`.
const AMBIGUOUS_INTERFACE_BASE: &str = "NAMESPACE User\nUSING Lib, Other;\nINTERFACE Derived \
                                        EXTENDS Shape\nEND_INTERFACE\nEND_NAMESPACE\n";

/// The error for `Base` when two declarations of it come in through one scope's directives.
const AMBIGUOUS_BASE: &str = "ambiguous type reference to 'Base'; qualify the name";

/// The error for `Shape` when two declarations of it come in through one scope's directives.
const AMBIGUOUS_SHAPE: &str = "ambiguous type reference to 'Shape'; qualify the name";

/// The cases of a block's base and interfaces and of an interface's base (specification 04,
/// "Inheritance" and "Interface Inheritance"), each file's errors worked out from rule 5, which
/// looks a name of an `EXTENDS` or `IMPLEMENTS` clause up from where the block or interface is
/// declared:
/// - a block in a namespace with `USING Lib` extends `Lib.Base` before the global one, and its
///   instance has the output only `Lib.Base` has;
/// - a qualified base, `Lib.Base`, names that declaration;
/// - a block's base, a block's interface and an interface's base that two namespaces of one
///   `USING` both declare are ambiguous, an error;
/// - each of these again with the global `Base` and `Shape` in the own file: the ambiguity of the
///   nearer scope is the error, not the outer declaration.
const CLAUSE_CASES: [Case; 8] = [
    (
        "a block in a namespace with USING extends the block it brings in before the global one",
        &[GLOBAL_BASES, LIB_BASES],
        &[
            "NAMESPACE User\nUSING Lib;\nFUNCTION_BLOCK Derived EXTENDS Base\nEND_FUNCTION_BLOCK\n\
           END_NAMESPACE\nPROGRAM P\nVAR d : User.Derived; i : INT; END_VAR\ni := d.lib_only;\n\
           END_PROGRAM\n",
        ],
        &[],
    ),
    (
        "a qualified block base names the declaration of that name",
        &[GLOBAL_BASES, LIB_BASES],
        &[
            "FUNCTION_BLOCK Derived EXTENDS Lib.Base\nEND_FUNCTION_BLOCK\nPROGRAM P\n\
           VAR d : Derived; i : INT; END_VAR\ni := d.lib_only;\nEND_PROGRAM\n",
        ],
        &[],
    ),
    (
        "a block's base that two namespaces of one USING both declare",
        &[LIB_BASES, OTHER_BASES],
        &[AMBIGUOUS_BLOCK_BASE],
        &[AMBIGUOUS_BASE],
    ),
    (
        "the ambiguity of a block's base before the global block in the own file",
        &[LIB_BASES, OTHER_BASES],
        &[GLOBAL_BASES, AMBIGUOUS_BLOCK_BASE],
        &[AMBIGUOUS_BASE],
    ),
    (
        "a block's interface that two namespaces of one USING both declare",
        &[LIB_BASES, OTHER_BASES],
        &[AMBIGUOUS_IMPLEMENTED],
        &[AMBIGUOUS_SHAPE],
    ),
    (
        "the ambiguity of a block's interface before the global interface in the own file",
        &[LIB_BASES, OTHER_BASES],
        &[GLOBAL_BASES, AMBIGUOUS_IMPLEMENTED],
        &[AMBIGUOUS_SHAPE],
    ),
    (
        "an interface's base that two namespaces of one USING both declare",
        &[LIB_BASES, OTHER_BASES],
        &[AMBIGUOUS_INTERFACE_BASE],
        &[AMBIGUOUS_SHAPE],
    ),
    (
        "the ambiguity of an interface's base before the global interface in the own file",
        &[LIB_BASES, OTHER_BASES],
        &[GLOBAL_BASES, AMBIGUOUS_INTERFACE_BASE],
        &[AMBIGUOUS_SHAPE],
    ),
];

/// Rule 5 of specification 04 §9 for the names of `EXTENDS` and `IMPLEMENTS` clauses: each names
/// the nearest declaration, and a name that two declarations of one scope's `USING` directives share
/// is an error, even when an outer scope declares it, with the same errors when the declarations are
/// in other files of the project as when they are in the own file. Catches an ambiguous clause name
/// left to the check that runs once every file is collected (G439), which reported it as a name
/// that cannot be resolved ("cannot resolve type 'Base'"), or took the global declaration without an
/// error when the own file declares one.
#[test]
fn the_bases_and_interfaces_of_a_block_name_their_nearest_declaration_however_the_files_split_the_project(
) {
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, other_files, own_file, errors) in CLAUSE_CASES {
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
