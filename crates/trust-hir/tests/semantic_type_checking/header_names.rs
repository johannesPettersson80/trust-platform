//! The names after `EXTENDS` and `IMPLEMENTS` (specification 04, rule 8 of "USING Directive";
//! checklist G436): each is read where its type is declared, with the `USING` directives in force
//! there, never among the type's own members, and another file reads them through the type's own
//! file's directives. Before G436 a member named like the base, or a middle base in another file
//! that reached its own base through `USING`, cut the chain, so a valid program got
//! "undefined identifier" and "no member" errors for every inherited member.

use crate::common::*;

/// The error messages of each of `files`, a project in that order. Each file must parse: the
/// semantic diagnostics leave parse errors out.
fn errors_by_file(files: &[&str]) -> Vec<Vec<String>> {
    let mut db = Database::new();
    for (index, source) in files.iter().enumerate() {
        let parse = trust_syntax::parser::parse(source);
        assert!(parse.ok(), "file {index}: {:?}", parse.errors());
        let index = u32::try_from(index).expect("a few files");
        db.set_source_text(FileId(index), (*source).to_string());
    }
    (0..files.len())
        .map(|index| {
            let index = u32::try_from(index).expect("a few files");
            db.diagnostics(FileId(index))
                .iter()
                .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
                .map(|diagnostic| diagnostic.message.to_string())
                .collect()
        })
        .collect()
}

/// No file of the project has an error.
fn assert_valid(files: &[&str], case: &str) {
    let errors = errors_by_file(files);
    assert!(
        errors.iter().all(Vec::is_empty),
        "{case}: expected no errors, got {errors:?}"
    );
}

const BASE: &str = "CLASS Base\nVAR PUBLIC x : INT; END_VAR\n\
                    METHOD PUBLIC Get : INT\nGet := x;\nEND_METHOD\nEND_CLASS\n";

/// A method of `Derived` that reads the inherited `x` and calls the base's `Get` through `SUPER`.
const TWICE: &str = "METHOD PUBLIC Twice : INT\nTwice := x + SUPER^.Get();\nEND_METHOD\n";

/// A program that reads the inherited `x` and calls `Get` and `Twice` through a `Derived`.
const CLIENT: &str = "PROGRAM P\nVAR d : Derived; i : INT; END_VAR\n\
                      i := d.x;\ni := d.Get();\ni := d.Twice();\nEND_PROGRAM\n";

/// Rule 8: a member of the derived type named like its base leaves `EXTENDS Base` naming the
/// type, for a class and a function block, a variable and a method alike, and an unknown base stays
/// unknown. Catches the base looked up among the derived type's own members, which emptied the
/// chain: "undefined identifier 'x'" in the derived body, "no member 'x' on type" for `d.x`, and
/// `SUPER` typed as the member; and an unknown base reported as the member ("identifier 'Missing'
/// is a variable, not a type").
#[test]
fn a_member_named_like_the_base_does_not_hide_it() {
    let variable = format!(
        "{BASE}CLASS Derived EXTENDS Base\nVAR PUBLIC Base : INT; END_VAR\n{TWICE}END_CLASS\n\
         {CLIENT}"
    );
    assert_valid(&[&variable], "a class's variable named like its base");
    let method = format!(
        "{BASE}CLASS Derived EXTENDS Base\nMETHOD PUBLIC Base\nEND_METHOD\n{TWICE}END_CLASS\n\
         {CLIENT}"
    );
    assert_valid(&[&method], "a class's method named like its base");
    // A base declared after the derived class, beside a member named like it.
    let later = format!(
        "CLASS Derived EXTENDS Base\nVAR PUBLIC Base : INT; END_VAR\n{TWICE}END_CLASS\n{BASE}\
         {CLIENT}"
    );
    assert_valid(&[&later], "a variable named like a base declared later");
    let block = "FUNCTION_BLOCK Base\nVAR_OUTPUT x : INT; END_VAR\nEND_FUNCTION_BLOCK\n\
                 FUNCTION_BLOCK Derived EXTENDS Base\nVAR Base : INT; END_VAR\nx := 1;\n\
                 END_FUNCTION_BLOCK\n\
                 PROGRAM P\nVAR d : Derived; i : INT; END_VAR\nd();\ni := d.x;\nEND_PROGRAM\n";
    assert_valid(&[block], "a block's variable named like its base");
    // The chain is whole, so the inherited-name rule still sees the base's `x`.
    let conflict = format!(
        "{BASE}CLASS Derived EXTENDS Base\nVAR PUBLIC Base : INT; x : INT; END_VAR\n\
         END_CLASS\n"
    );
    assert_eq!(
        errors_by_file(&[&conflict]),
        [["member 'x' conflicts with inherited variable 'x'"]]
    );
    // No type `Missing` exists: the error names the missing type, not the member of its name.
    let unknown = "CLASS Derived EXTENDS Missing\nVAR PUBLIC Missing : INT; END_VAR\nEND_CLASS\n";
    assert_eq!(
        errors_by_file(&[unknown]),
        [["cannot resolve type 'Missing'"]]
    );
}

const IA: &str = "INTERFACE IA\nMETHOD Go : INT\nEND_METHOD\nEND_INTERFACE\n";

/// Rule 8 for `IMPLEMENTS` and an interface's `EXTENDS`: a class's variable named like the
/// interface it implements, or an interface's method named like its base interface, hides
/// neither. Catches the interface looked up among the type's own members: "'IA' is not an
/// interface", an instance refused where its interface is due, a base interface's method missing
/// from the interface (`rb.Go()`) and from what an implementation owes, and, unseen, two bases'
/// clashing prototypes (E208), a class that lacks its interface's method, and an interface that
/// extends a class.
#[test]
fn a_member_named_like_an_interface_does_not_hide_it() {
    let variable = format!(
        "{IA}CLASS Thing IMPLEMENTS IA\nVAR PUBLIC IA : INT; END_VAR\n\
         METHOD PUBLIC Go : INT\nGo := IA;\nEND_METHOD\nEND_CLASS\n\
         PROGRAM P\nVAR t : Thing; r : IA; i : INT; END_VAR\nr := t;\ni := r.Go();\nEND_PROGRAM\n"
    );
    assert_valid(&[&variable], "a class's variable named like its interface");
    let ib = "INTERFACE IB EXTENDS IA\nMETHOD IA : INT\nEND_METHOD\nEND_INTERFACE\n";
    let implementations = format!(
        "{IA}{ib}CLASS Both IMPLEMENTS IB\nMETHOD PUBLIC Go : INT\nGo := 1;\nEND_METHOD\n\
         METHOD PUBLIC IA : INT\nIA := 2;\nEND_METHOD\nEND_CLASS\n\
         CLASS OnlyIA IMPLEMENTS IB\nMETHOD PUBLIC IA : INT\nIA := 2;\nEND_METHOD\nEND_CLASS\n\
         PROGRAM P\nVAR b : Both; rb : IB; ra : IA; i : INT; END_VAR\n\
         rb := b;\nra := b;\ni := rb.Go();\nEND_PROGRAM\n"
    );
    assert_eq!(
        errors_by_file(&[&implementations]),
        [["type 'OnlyIA' must implement method 'Go' from interface 'IB'"]]
    );
    let clash = format!(
        "{IA}INTERFACE IA2\nMETHOD Go : BOOL\nEND_METHOD\nEND_INTERFACE\n\
         INTERFACE IC EXTENDS IA, IA2\nMETHOD IA : INT\nEND_METHOD\nEND_INTERFACE\n"
    );
    assert_eq!(
        errors_by_file(&[&clash]),
        [[
            "interface 'IC' inherits method 'Go' from 'IA' and from 'IA2' with different \
             signatures"
        ]]
    );
    // A class whose variable is named like its interface still owes the interface's method.
    let missing =
        format!("{IA}CLASS Thing IMPLEMENTS IA\nVAR PUBLIC IA : INT; END_VAR\nEND_CLASS\n");
    assert_eq!(
        errors_by_file(&[&missing]),
        [["type 'Thing' must implement method 'Go' from interface 'IA'"]]
    );
    // An interface whose method is named like its base still has that base's kind checked.
    let kind = "CLASS Other\nEND_CLASS\n\
                INTERFACE IBad EXTENDS Other\nMETHOD Other : INT\nEND_METHOD\nEND_INTERFACE\n";
    assert_eq!(
        errors_by_file(&[kind]),
        [["INTERFACE can only EXTENDS another INTERFACE"]]
    );
}

/// Rule 8 for what an implementing method owes: a class's variable named like its interface leaves
/// the interface's prototype fixing the signature of the class's method, so an input that method
/// does not read is no unused parameter (W002, specification 28 §1), while an input of a method
/// that no interface declares still warns. Catches the class's `IMPLEMENTS` references resolved
/// among its own members, which left it implementing nothing, so that `x` warned too.
#[test]
fn a_member_named_like_an_interface_leaves_its_prototypes_binding() {
    let source = "INTERFACE IA\nMETHOD Go : INT\nVAR_INPUT x : INT; END_VAR\nEND_METHOD\n\
                  END_INTERFACE\n\
                  CLASS Thing IMPLEMENTS IA\nVAR PUBLIC IA : INT; END_VAR\n\
                  METHOD PUBLIC Go : INT\nVAR_INPUT x : INT; END_VAR\nGo := IA;\nEND_METHOD\n\
                  METHOD PUBLIC Other : INT\nVAR_INPUT unread : INT; END_VAR\nOther := IA;\n\
                  END_METHOD\nEND_CLASS\n\
                  PROGRAM P\nVAR t : Thing; i : INT; END_VAR\n\
                  i := t.Go(x := 1);\ni := t.Other(unread := 2);\nEND_PROGRAM\n";
    assert_valid(&[source], "a class implementing IA beside its variable IA");
    let mut db = Database::new();
    db.set_source_text(FileId(0), source.to_string());
    let warnings: Vec<String> = db
        .diagnostics(FileId(0))
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagnosticCode::UnusedParameter)
        .map(|diagnostic| diagnostic.message.to_string())
        .collect();
    assert_eq!(warnings, ["unused parameter 'unread'"]);
}

/// Rule 8's order: a type's own `USING` comes before the declarations of the namespace that holds
/// the type, as for a name in its body. With `USING Lib` on `Mid.Thing` and `Mid.Derived`, and an
/// `IThing` and a `Base` in both `Lib` and `Mid`, `Thing` implements `Lib.IThing` and `Derived`
/// extends `Lib.Base`. Catches the type's own directive collected after its header, which made
/// `Thing` implement `Mid.IThing`, refused `it := t` and accepted `other := t`, and a header lookup
/// that tried the namespace's declarations first.
#[test]
fn a_types_own_using_comes_before_its_namespaces_declarations() {
    let libraries = "NAMESPACE Lib\nINTERFACE IThing\nMETHOD Stop : INT\nEND_METHOD\n\
                     END_INTERFACE\nCLASS Base\nVAR PUBLIC x : INT; END_VAR\nEND_CLASS\n\
                     END_NAMESPACE\n\
                     NAMESPACE Mid\nINTERFACE IThing\nMETHOD Go : INT\nEND_METHOD\n\
                     END_INTERFACE\nCLASS Base\nVAR PUBLIC y : INT; END_VAR\nEND_CLASS\n\
                     CLASS Thing\nUSING Lib;\nIMPLEMENTS IThing\n\
                     METHOD PUBLIC Stop : INT\nStop := 1;\nEND_METHOD\nEND_CLASS\n\
                     CLASS Derived\nUSING Lib;\nEXTENDS Base\nEND_CLASS\nEND_NAMESPACE\n";
    let user = "PROGRAM P\nVAR t : Mid.Thing; it : Lib.IThing; d : Mid.Derived; i : INT; END_VAR\n\
                it := t;\ni := it.Stop();\ni := d.x;\nEND_PROGRAM\n";
    assert_valid(&[libraries, user], "the type's own USING");
    let user = "PROGRAM P\nVAR t : Mid.Thing; other : Mid.IThing; d : Mid.Derived; i : INT;\n\
                END_VAR\nother := t;\ni := d.y;\nEND_PROGRAM\n";
    let errors = errors_by_file(&[libraries, user]);
    assert!(errors[0].is_empty(), "{errors:?}");
    assert!(
        matches!(errors[1].as_slice(), [assign, member]
            if assign.starts_with("cannot assign") && member == "no member 'y' on type"),
        "Thing implements no Mid.IThing and Derived has no Mid.Base: {errors:?}"
    );
}

const LIB: &str =
    "NAMESPACE Lib\nCLASS Base\nVAR PUBLIC x : INT; END_VAR\nEND_CLASS\nEND_NAMESPACE\n";

/// A class that extends `Mid.Middle` and reads the inherited `x`, and a program that reads it
/// through an instance.
const USER: &str = "USING Mid;\nCLASS Derived EXTENDS Middle\n\
                    METHOD PUBLIC Get : INT\nGet := x;\nEND_METHOD\nEND_CLASS\n\
                    PROGRAM P\nVAR d : Derived; i : INT; END_VAR\n\
                    i := d.x;\ni := d.Get();\nEND_PROGRAM\n";

/// Rule 8: a middle class in another file that reaches its base through that file's `USING`, at
/// the file's top, in its namespace or after its own name, has that base for the file that
/// extends it in turn; so does a middle function block. Catches the imported middle type's header
/// read without its own file's directives, which cut the chain there, and a directive read at
/// another level than its own.
#[test]
fn a_base_found_through_its_files_using_is_inherited_in_every_file() {
    for (case, middle) in [
        (
            "USING at the file's top",
            "USING Lib;\nNAMESPACE Mid\nCLASS Middle EXTENDS Base\nEND_CLASS\nEND_NAMESPACE\n",
        ),
        (
            "USING in the namespace",
            "NAMESPACE Mid\nUSING Lib;\nCLASS Middle EXTENDS Base\nEND_CLASS\nEND_NAMESPACE\n",
        ),
        (
            "USING after the class's name",
            "NAMESPACE Mid\nCLASS Middle\nUSING Lib;\nEXTENDS Base\nEND_CLASS\nEND_NAMESPACE\n",
        ),
    ] {
        assert_valid(&[LIB, middle, USER], case);
    }
    let blocks = [
        "NAMESPACE Lib\nFUNCTION_BLOCK Base\nVAR_OUTPUT x : INT; END_VAR\nEND_FUNCTION_BLOCK\n\
         END_NAMESPACE\n",
        "USING Lib;\nNAMESPACE Mid\nFUNCTION_BLOCK Middle EXTENDS Base\nEND_FUNCTION_BLOCK\n\
         END_NAMESPACE\n",
        "USING Mid;\nFUNCTION_BLOCK Derived EXTENDS Middle\nx := 1;\nEND_FUNCTION_BLOCK\n\
         PROGRAM P\nVAR d : Derived; i : INT; END_VAR\nd();\ni := d.x;\nEND_PROGRAM\n",
    ];
    assert_valid(&blocks, "function blocks");
}

/// Rule 8: the file that imports a type reads its base through the type's own file's `USING`
/// directives, never its own, also where the type's file has none. The user file's `USING Other`
/// brings a second `Base`. Catches the importing file's directives read for the imported header,
/// which gave the middle class `Other.Base` and its `y`.
#[test]
fn the_importing_files_using_does_not_change_an_imported_types_base() {
    let other =
        "NAMESPACE Other\nCLASS Base\nVAR PUBLIC y : INT; END_VAR\nEND_CLASS\nEND_NAMESPACE\n";
    let user = "USING Mid;\nUSING Other;\nCLASS Derived EXTENDS Middle\nEND_CLASS\n\
                PROGRAM P\nVAR d : Derived; i : INT; END_VAR\ni := d.x;\ni := d.y;\nEND_PROGRAM\n";
    let middle = "USING Lib;\nNAMESPACE Mid\nCLASS Middle EXTENDS Base\nEND_CLASS\nEND_NAMESPACE\n";
    let errors = errors_by_file(&[LIB, other, middle, user]);
    assert_eq!(
        errors,
        [vec![], vec![], vec![], vec!["no member 'y' on type"]],
        "Lib.Base's x alone is inherited"
    );
    // Its own file has no `USING`, so `Base` names nothing there, nor in the user file.
    let lone = "NAMESPACE Mid\nCLASS Middle EXTENDS Base\nEND_CLASS\nEND_NAMESPACE\n";
    let user = "USING Mid;\nUSING Other;\nCLASS Derived EXTENDS Middle\nEND_CLASS\n\
                PROGRAM P\nVAR d : Derived; i : INT; END_VAR\ni := d.y;\nEND_PROGRAM\n";
    let errors = errors_by_file(&[other, lone, user]);
    assert_eq!(
        errors[1],
        ["cannot resolve type 'Base'"],
        "the middle class's own file names no Base: {errors:?}"
    );
    assert_eq!(
        errors[2],
        ["no member 'y' on type"],
        "the user file's USING Other gives the middle class no base: {errors:?}"
    );
}

/// Rule 8 for `IMPLEMENTS`: a class whose own `USING` names its interface implements it for every
/// file, so its instance is assignable to the interface; where the class's own file cannot name its
/// interface, an importing file's `USING` does not supply one. Catches the class's own directive
/// collected after its header, which left "cannot resolve type 'IThing'" in its file, and the
/// imported class's interfaces read through the importing file's directives, which made `Thing`
/// implement `Lib.IThing` there.
#[test]
fn an_imported_types_interfaces_are_read_through_its_own_files_using() {
    let interface = "NAMESPACE Lib\nINTERFACE IThing\nMETHOD Go : INT\nEND_METHOD\nEND_INTERFACE\n\
                     END_NAMESPACE\n";
    let thing = "NAMESPACE Mid\nCLASS Thing\nUSING Lib;\nIMPLEMENTS IThing\n\
                 METHOD PUBLIC Go : INT\nGo := 1;\nEND_METHOD\nEND_CLASS\nEND_NAMESPACE\n";
    let user = "USING Mid;\nPROGRAM P\nVAR t : Thing; it : Lib.IThing; i : INT; END_VAR\n\
                it := t;\ni := it.Go();\nEND_PROGRAM\n";
    assert_valid(&[interface, thing, user], "the class's own USING");
    // Its own file has no `USING`, so `IThing` names nothing there, nor in the user file.
    let lone = "NAMESPACE Mid\nCLASS Thing IMPLEMENTS IThing\n\
                METHOD PUBLIC Go : INT\nGo := 1;\nEND_METHOD\nEND_CLASS\nEND_NAMESPACE\n";
    let user = "USING Mid;\nUSING Lib;\nPROGRAM P\nVAR t : Thing; it : IThing; END_VAR\n\
                it := t;\nEND_PROGRAM\n";
    let errors = errors_by_file(&[interface, lone, user]);
    assert_eq!(errors[1], ["cannot resolve type 'IThing'"], "{errors:?}");
    assert!(
        matches!(errors[2].as_slice(), [only] if only.starts_with("cannot assign")),
        "the user file's USING Lib gives Thing no interface: {errors:?}"
    );
}
