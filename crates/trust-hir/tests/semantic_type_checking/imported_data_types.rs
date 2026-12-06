//! A data type that another file of the project declares (specification 26 §3; checklist G460):
//! the declaring file reports each fault of the declaration, at its place there, and a file that
//! uses the type reports none of them; and a member that names its own type again through a
//! pointer or a reference is that type, whichever files hold the declarations, as in one file.

use crate::common::*;

/// Each file's errors in the order reported, each as its message and the text at its place in that
/// file, without trailing white space.
fn errors_by_file(sources: &[&str]) -> Vec<Vec<(String, String)>> {
    let mut db = Database::new();
    for (index, source) in sources.iter().enumerate() {
        let index = u32::try_from(index).expect("a few files");
        db.set_source_text(FileId(index), (*source).to_string());
    }
    sources
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let file = FileId(u32::try_from(index).expect("a few files"));
            db.diagnostics(file)
                .iter()
                .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
                .map(|diagnostic| {
                    let place =
                        usize::from(diagnostic.range.start())..usize::from(diagnostic.range.end());
                    let text = source.get(place).unwrap_or("<past the end of the file>");
                    (diagnostic.message.to_string(), text.trim_end().to_string())
                })
                .collect()
        })
        .collect()
}

/// The expected errors of one file, from (message, text at its place) pairs.
fn expected(errors: &[(&str, &str)]) -> Vec<(String, String)> {
    errors
        .iter()
        .map(|(message, text)| ((*message).to_string(), (*text).to_string()))
        .collect()
}

/// Two programs that use the structure `S`, each in a file of its own.
const USERS: [&str; 2] = [
    "PROGRAM Main\nVAR\n    x : S;\nEND_VAR\nEND_PROGRAM\n",
    "PROGRAM Second\nVAR\n    y : S;\nEND_VAR\nEND_PROGRAM\n",
];

/// One case of a structure `S` with a fault: its name, the project's other files, the file that
/// declares `S`, and that file's errors, each as its message and the text at its place.
type FaultCase = (
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// The faults, each reported where it is written in `S`'s file, as when the file stands alone:
/// a member type that names nothing; one that names a function; a field declared twice; a member
/// type that two `USING` directives of `S`'s file bring in (specification 04 §9, rule 5); and an
/// initialiser that names a member its block does not have.
const FAULT_CASES: [FaultCase; 5] = [
    (
        "a member type that names nothing",
        &[],
        "TYPE S : STRUCT\n    m : Missing;\nEND_STRUCT\nEND_TYPE\n",
        &[("cannot resolve type 'Missing'", "Missing")],
    ),
    (
        "a member type that names a function",
        &["FUNCTION Helper : INT\nHelper := 1;\nEND_FUNCTION\n"],
        "TYPE S : STRUCT\n    m : Helper;\nEND_STRUCT\nEND_TYPE\n",
        &[("identifier 'Helper' is a function, not a type", "Helper")],
    ),
    (
        "a field declared twice",
        &[],
        "TYPE S : STRUCT\n    a : INT;\n    a : BOOL;\nEND_STRUCT\nEND_TYPE\n",
        &[("duplicate structure field 'a'", "a")],
    ),
    (
        "a member type that two USING directives bring in",
        &[
            "NAMESPACE Lib\nTYPE Item : INT; END_TYPE\nEND_NAMESPACE\n",
            "NAMESPACE Other\nTYPE Item : BOOL; END_TYPE\nEND_NAMESPACE\n",
        ],
        "USING Lib;\nUSING Other;\nTYPE S : STRUCT\n    m : Item;\nEND_STRUCT\nEND_TYPE\n",
        &[(
            "ambiguous type reference to 'Item'; qualify the name",
            "Item",
        )],
    ),
    (
        "an initialiser that names a member the block does not have",
        &["FUNCTION_BLOCK Counter\nVAR_INPUT\n    increment : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\n"],
        "TYPE S : STRUCT\n    c : Counter := (bogus := 1);\nEND_STRUCT\nEND_TYPE\n",
        &[("unknown aggregate field 'bogus'", "bogus")],
    ),
];

/// Specification 26 §3: a fault of a data type is reported once, by the file that declares it, at
/// its place there; each program that uses the type in a file of its own reports none of it, and
/// the project's other files report nothing. Catches the using files reporting the declaration's
/// faults again at the declaring file's offsets, which before G460 put "cannot resolve type
/// 'Missing'" on " S;\nEND" of a using file, and an ambiguous member type past its end.
#[test]
fn a_fault_of_a_data_type_is_reported_only_by_the_file_that_declares_it() {
    for (case, others, declaring, errors) in FAULT_CASES {
        let mut files = others.to_vec();
        files.push(declaring);
        files.extend(USERS);
        let mut wanted = vec![Vec::new(); others.len()];
        wanted.push(expected(errors));
        wanted.extend([Vec::new(), Vec::new()]);
        assert_eq!(
            errors_by_file(&files),
            wanted,
            "{case}: the errors of the other files, of S's file, then of each program's"
        );
    }
}

/// Specification 26 §3: a cycle of types whose declarations are in two files is reported by each
/// of the two, for its own type, at its name; a program in a third file that declares a variable of
/// one of them reports nothing, as in one file. Catches the third file reporting "cyclic project
/// type import involving 'A'" at another file's offset, and each declaring file reporting the
/// other's type at the other's offset, both before G460.
#[test]
fn a_type_cycle_across_files_is_reported_by_each_declaring_file_for_its_own_type() {
    assert_eq!(
        errors_by_file(&[
            "TYPE A : B;\nEND_TYPE\n",
            "TYPE B : A;\nEND_TYPE\n",
            "PROGRAM Main\nVAR\n    x : A;\nEND_VAR\nEND_PROGRAM\n",
        ]),
        vec![
            expected(&[("type 'A' recursively contains itself by value", "A")]),
            expected(&[("type 'B' recursively contains itself by value", "B")]),
            Vec::new(),
        ]
    );
}

/// One case of `Node` and `Link`, which name each other, `Link` holding a `Node` by value and
/// `Node` reaching `Link` through a pointer or a reference: its name, `Node`'s file, `Link`'s
/// file, and the error of the program's file.
type RecursionCase = (&'static str, &'static str, &'static str, &'static str);

/// The program that walks from a `Node` to the next one's `Node` (`n.next^.node`, IEC 61131-3 Ed.3
/// Table 12 for the dereference): its first assignment is right, and its second assigns the next
/// `Node`'s pointer or reference to an `INT`, an error.
const WALKER: &str = "PROGRAM Main\nVAR\n    n : NODE_TYPE;\n    v : INT;\nEND_VAR\n\
                      v := n.next^.node.value;\nv := n.next^.node.next;\nEND_PROGRAM\n";

const RECURSION_CASES: [RecursionCase; 3] = [
    (
        "through a pointer",
        "TYPE Node : STRUCT\n    next : POINTER TO Link;\n    value : INT;\nEND_STRUCT\nEND_TYPE\n",
        "TYPE Link : STRUCT\n    node : Node;\nEND_STRUCT\nEND_TYPE\n",
        "cannot assign 'POINTER TO Link' to 'INT'",
    ),
    (
        "through a reference",
        "TYPE Node : STRUCT\n    next : REF_TO Link;\n    value : INT;\nEND_STRUCT\nEND_TYPE\n",
        "TYPE Link : STRUCT\n    node : Node;\nEND_STRUCT\nEND_TYPE\n",
        "cannot assign 'REF_TO Link' to 'INT'",
    ),
    (
        "through a pointer, by qualified names",
        "NAMESPACE Lib\nTYPE Node : STRUCT\n    next : POINTER TO Lib.Link;\n    value : INT;\n\
         END_STRUCT\nEND_TYPE\nEND_NAMESPACE\n",
        "NAMESPACE Lib\nTYPE Link : STRUCT\n    node : Lib.Node;\nEND_STRUCT\nEND_TYPE\nEND_NAMESPACE\n",
        "cannot assign 'POINTER TO Lib.Link' to 'INT'",
    ),
];

/// Specification 26 §3: `Node` and `Link`, each in a file of its own, name each other through a
/// pointer or a reference, which is no cycle by value, and a program in a third file walks from
/// one `Node` to the next: the two declaring files have no error, and the program's file has the
/// error of its second assignment alone, as in one file. Catches the importer taking `Node`, which
/// `Link` names while `Node` is being imported, for a cycle: before G460 the program's file had
/// "cyclic project type import involving 'Node'", which stopped the build of a correct project,
/// and the member's type was lost, so the wrong assignment went unreported.
#[test]
fn a_type_named_again_through_a_pointer_from_another_file_is_that_type() {
    for (case, node, link, error) in RECURSION_CASES {
        let node_type = if node.starts_with("NAMESPACE") {
            "Lib.Node"
        } else {
            "Node"
        };
        let walker = WALKER.replace("NODE_TYPE", node_type);
        assert_eq!(
            errors_by_file(&[node, link, &walker]),
            vec![
                Vec::new(),
                Vec::new(),
                expected(&[(error, "v := n.next^.node.next;")]),
            ],
            "{case}: the errors of Node's file, Link's file and the program's"
        );
    }
}
