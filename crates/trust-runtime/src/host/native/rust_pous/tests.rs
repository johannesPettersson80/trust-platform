//! A project's Rust POUs are read from its crate's sources and declared as specification 48 gives
//! (RU-06, RU-22 to RU-24). Every expected text is RU-23's or worked out by hand from it.

use std::path::{Path, PathBuf};

use super::{
    declarations_text, read, structure_paths, write_declarations, ItemSpan, RustPou, Written,
    DECLARATIONS_FILE,
};

#[test]
fn an_exact_generated_name_wins_over_a_programs_retained_body() {
    // RU-45 must not blame PICK for a panic in PICK_RETAIN.
    let code = "#[trust_function(name = \"PICK\")]\n#[budget(\"1us\")]\n\
                pub fn pick(_cx: &mut Cx) -> Result<i32, Fault> { Ok(1) }\n\
                #[trust_function(name = \"PICK_RETAIN\")]\n#[budget(\"1us\")]\n\
                pub fn second(_cx: &mut Cx) -> Result<i32, Fault> { Ok(2) }\n\
                #[trust_program(name = \"CELL\")]\n#[budget(\"1us\")]\npub struct Cell;\n\
                #[trust_program(name = \"CELL_RETAIN\")]\n#[budget(\"1us\")]\npub struct Other;\n";
    let root = project(&[("rust/Cargo.toml", MANIFEST), ("rust/src/lib.rs", code)]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    for (symbol, pou, line) in [
        ("f_PICK_RETAIN", "PICK_RETAIN", 6),
        ("prog_CELL_RETAIN", "CELL_RETAIN", 12),
        ("prog_CELL_RETAIN_RETAIN", "CELL_RETAIN", 12),
    ] {
        assert_eq!(
            super::pou_named(&krate, symbol),
            Some(format!("the Rust POU {pou} (rust/src/lib.rs:{line})"))
        );
    }
    assert_eq!(super::pou_named(&krate, "f_PICK_RETAIN_RETAIN"), None);
}

#[test]
fn a_symbol_names_a_whole_pou_item() {
    // RU-45 names the POU that uses a constant with addresses. Catches a refusal that blames
    // read for a table in read_table, or a POU for a function of another crate.
    let code = "#[trust_function(name = \"READ\")]\n#[budget(\"1us\")]\n\
                pub fn read(_cx: &mut Cx) -> Result<i32, Fault> { Ok(1) }\n\
                #[trust_function(name = \"READ_TABLE\")]\n#[budget(\"1us\")]\n\
                pub fn read_table(_cx: &mut Cx) -> Result<i32, Fault> { Ok(2) }\n";
    let root = project(&[("rust/Cargo.toml", MANIFEST), ("rust/src/lib.rs", code)]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    assert_eq!(
        super::pou_named(&krate, "filling_line::read_table").as_deref(),
        Some("the Rust POU READ_TABLE (rust/src/lib.rs:6)")
    );
    assert_eq!(super::pou_named(&krate, "other_filling_line::read"), None);
}

/// A project folder holding `files`, each a path relative to it and its text.
pub(super) fn project(files: &[(&str, &str)]) -> PathBuf {
    let root = trust_test_support::unique_temp_path("rust-pous");
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(file, text).expect("the file");
    }
    root
}

pub(super) const MANIFEST: &str = "[package]\nname = \"filling-line\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ntrust-plc = \"=0.42.0\"\n";

const LIB: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

pub mod filter;
mod helpers;

#[cfg(test)]
mod tests;

/// The larger of two inputs, limited to a maximum.
#[trust_function(name = \"MAX_LIMITED\")]
#[budget(\"2us\")]
pub fn max_limited(_cx: &mut Cx, a: i32, b: i32, limit: i32) -> Result<i32, Fault> {
    Ok(a.max(b).min(limit))
}
";

const FILTER: &str = "use trust_plc::prelude::*;

/// Exponential moving average of one input.
#[trust_fb(name = \"FILTER_EMA\")]
#[budget(\"15us\")]
pub struct FilterEma {
    #[input] pub x: f64,
    #[input] #[init(0.1)] pub alpha: f64,
    #[output] pub y: f64,
    primed: bool,
}
";

fn paths(pous: &[RustPou]) -> Vec<(String, Vec<String>)> {
    pous.iter()
        .map(|pou| (pou.pou.name.clone(), pou.path.clone()))
        .collect()
}

pub(super) fn errors(root: &Path) -> Vec<String> {
    read(root)
        .expect_err("the crate is refused")
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_crates_declarations_are_its_pous_in_the_order_its_modules_declare_them() {
    // Catches a writer that misses a module's POU, reads the crate's tests (`#[cfg(test)]`, whose
    // file need not exist) or loses the place an item lies: `pub mod filter` comes before
    // MAX_LIMITED in lib.rs, each declaration names its file (RU-23), and a tool opens the item at
    // its attribute (RU-50).
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", LIB),
        ("rust/src/filter.rs", FILTER),
        (
            "rust/src/helpers.rs",
            "pub fn twice(x: i32) -> i32 {\n    x * 2\n}\n",
        ),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    assert_eq!(krate.name, "filling_line");
    assert_eq!(
        paths(&krate.pous),
        [
            (
                "FILTER_EMA".into(),
                vec!["filter".into(), "FilterEma".into()]
            ),
            ("MAX_LIMITED".into(), vec!["max_limited".into()]),
        ]
    );
    let places: Vec<(&str, usize)> = krate
        .pous
        .iter()
        .map(|pou| (pou.file.as_str(), pou.line))
        .collect();
    assert_eq!(places, [("rust/src/filter.rs", 6), ("rust/src/lib.rs", 15)]);
    // A tool opens the item from its attribute to its name (RU-31, RU-50): `#[trust_fb]` starts at
    // line 4 and `FilterEma` ends at column 20 of line 6, `#[trust_function]` starts at line 13 and
    // `max_limited` ends at column 18 of line 15, past the doc comments above them.
    let items: Vec<ItemSpan> = krate.pous.iter().map(|pou| pou.item).collect();
    assert_eq!(
        items,
        [
            ItemSpan {
                start: (4, 0),
                end: (6, 20)
            },
            ItemSpan {
                start: (13, 0),
                end: (15, 18)
            },
        ]
    );
    assert_eq!(
        declarations_text(&krate),
        "(* GENERATED by trust-runtime from rust/src/filter.rs - do not edit *)\n\
         {attribute 'rust'}\n\
         FUNCTION_BLOCK FILTER_EMA\n\
         VAR_INPUT\n    EN : BOOL := TRUE;\n    x : LREAL;\n    alpha : LREAL := 0.1;\nEND_VAR\n\
         VAR_OUTPUT\n    y : LREAL;\nEND_VAR\n\
         VAR\n    primed : BOOL;\nEND_VAR\n\
         VAR_OUTPUT\n    ENO : BOOL;\nEND_VAR\n\
         END_FUNCTION_BLOCK\n\
         \n\
         (* GENERATED by trust-runtime from rust/src/lib.rs - do not edit *)\n\
         {attribute 'rust'}\n\
         FUNCTION MAX_LIMITED : DINT\n\
         VAR_INPUT\n    EN : BOOL := TRUE;\n    a : DINT;\n    b : DINT;\n    limit : DINT;\nEND_VAR\n\
         VAR_OUTPUT\n    ENO : BOOL;\nEND_VAR\n\
         END_FUNCTION\n"
    );
}

#[test]
fn a_pou_in_a_private_module_is_reached_through_the_roots_re_export() {
    // RU-22: the generated code calls the item from another crate, through `pub` modules or the
    // root's `pub use` of the item, under its exported name, or of its module's items.
    for (lib, expected) in [
        ("mod filter;\npub use filter::FilterEma;\n", "FilterEma"),
        ("mod filter;\npub use crate::filter::*;\n", "FilterEma"),
        (
            "mod filter;\npub use self::filter::{FilterEma as Ema};\n",
            "Ema",
        ),
    ] {
        let root = project(&[
            ("rust/Cargo.toml", MANIFEST),
            ("rust/src/lib.rs", lib),
            ("rust/src/filter.rs", FILTER),
        ]);
        let krate = read(&root).expect("the crate reads").expect("a crate");
        assert_eq!(
            paths(&krate.pous),
            [("FILTER_EMA".into(), vec![expected.to_string()])],
            "{lib}"
        );
    }
}

#[test]
fn module_files_are_found_where_the_compiler_finds_them() {
    // Catches a module file looked for in the wrong folder: `name.rs` or `name/mod.rs` beside the
    // declaring file's own modules, a child of `a/mod.rs` in `a/`, `#[path]` relative to the
    // declaring file, and an inline module's file module in its folder.
    let block = |name: &str, item: &str| {
        format!(
            "#[trust_plc::trust_fb(name = \"{name}\")]\n#[trust_plc::budget(\"1us\")]\npub struct {item};\n"
        )
    };
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        (
            "rust/src/lib.rs",
            "pub mod a;\n#[path = \"other/c.rs\"]\npub mod c;\npub mod d {\n    pub mod e;\n}\n",
        ),
        (
            "rust/src/a/mod.rs",
            &format!("pub mod b;\n{}", block("W", "W")),
        ),
        ("rust/src/a/b.rs", &block("X", "X")),
        ("rust/src/other/c.rs", &block("Y", "Y")),
        ("rust/src/d/e.rs", &block("Z", "Z")),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    let found: Vec<(String, String)> = krate
        .pous
        .iter()
        .map(|pou| (pou.path.join("::"), pou.file.clone()))
        .collect();
    assert_eq!(
        found,
        [
            ("a::b::X".to_string(), "rust/src/a/b.rs".to_string()),
            ("a::W".to_string(), "rust/src/a/mod.rs".to_string()),
            ("c::Y".to_string(), "rust/src/other/c.rs".to_string()),
            ("d::e::Z".to_string(), "rust/src/d/e.rs".to_string()),
        ]
    );
}

#[test]
fn what_keeps_the_declarations_from_being_written_is_named_where_it_is() {
    // Catches a writer that skips a refused item or loses its place: each error names the file,
    // the line and the column, and says what to do.
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        (
            "rust/src/lib.rs",
            "mod hidden;\npub mod missing;\n\n#[trust_fb(name = \"TEXT\")]\n#[budget(\"1us\")]\npub struct Text {\n    #[input] pub name: String,\n}\n\n#[trust_fb(name = \"WRONG\")]\npub fn wrong() {}\n\n#[trust_function(name = \"twice\")]\n#[budget(\"1us\")]\npub fn first(_cx: &mut Cx) -> Result<(), Fault> { Ok(()) }\n\n#[trust_function(name = \"TWICE\")]\n#[budget(\"1us\")]\npub fn second(_cx: &mut Cx) -> Result<(), Fault> { Ok(()) }\n",
        ),
        ("rust/src/hidden.rs", FILTER),
    ]);
    let found = errors(&root);
    let expected = [
        "rust/src/lib.rs:2:9: the module `missing` has no file",
        "rust/src/lib.rs:7:24: a Rust POU's variable has one of the types",
        "rust/src/lib.rs:11:8: `#[trust_fb]` and `#[trust_program]` declare a struct",
        "rust/src/hidden.rs:6:12: FILTER_EMA lies in the module `hidden`, which is not public",
        "rust/src/lib.rs:19:8: TWICE is declared twice: also at rust/src/lib.rs:15",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (error, start) in found.iter().zip(expected) {
        assert!(error.starts_with(start), "{error}\n  expected: {start}");
    }
    let broken = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", "pub fn unfinished( {\n"),
    ]);
    let found = errors(&broken);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("rust/src/lib.rs:1:"), "{found:?}");
}

#[test]
fn a_bench_case_is_read_with_its_pou_and_a_refused_one_is_named_where_it_is() {
    // Specification 48 RU-48: the build reads a POU's `#[bench_case]` cases with the POU, and
    // refuses a case that gives a value to anything but an input or in-out at the case's file, line
    // and column (`y` starts at column 14 of line 6). Catches cases lost between the reader and the
    // build, and a refused case reported without its place.
    let lib = "use trust_plc::prelude::*;\n\n#[trust_fb(name = \"FILTER_EMA\")]\n#[budget(\"15us\")]\n#[bench_case(x = 1.0e6)]\n#[bench_case(y = 1.0)]\npub struct FilterEma {\n    #[input] pub x: f64,\n    #[output] pub y: f64,\n}\n";
    let refused = project(&[("rust/Cargo.toml", MANIFEST), ("rust/src/lib.rs", lib)]);
    let found = errors(&refused);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("rust/src/lib.rs:6:14: `y` is no input or in-out of the POU"),
        "{found:#?}"
    );
    let accepted = project(&[
        ("rust/Cargo.toml", MANIFEST),
        (
            "rust/src/lib.rs",
            lib.replace("#[bench_case(y = 1.0)]\n", "").as_str(),
        ),
    ]);
    let krate = read(&accepted).expect("the crate reads").expect("a crate");
    assert_eq!(
        krate.pous[0].pou.bench,
        vec![trust_plc_decl::Case {
            values: vec![("x".to_string(), trust_plc_decl::Value::Lreal(1.0e6))],
        }]
    );
}

#[test]
fn writing_the_declarations_writes_keeps_and_removes_the_file() {
    // RU-24: `trust-dev rust declarations` writes the crate's declarations, leaves a file that holds
    // them, and removes the file of a project that has no POU left; a project without a crate has
    // no Rust (RU-06).
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", LIB),
        ("rust/src/filter.rs", FILTER),
        ("rust/src/helpers.rs", ""),
    ]);
    assert_eq!(write_declarations(&root), Ok(Written::Wrote(2)));
    let krate = read(&root).expect("the crate reads").expect("a crate");
    let written = std::fs::read_to_string(root.join(DECLARATIONS_FILE)).expect("the file");
    assert_eq!(written, declarations_text(&krate));
    assert_eq!(write_declarations(&root), Ok(Written::UpToDate));
    std::fs::remove_dir_all(root.join("rust")).expect("the crate removed");
    assert_eq!(read(&root), Ok(None));
    assert_eq!(write_declarations(&root), Ok(Written::Removed));
    assert!(!root.join(DECLARATIONS_FILE).exists());
    assert_eq!(write_declarations(&root), Ok(Written::Nothing));
}

/// An enumeration and a block whose variables are of it, in two modules.
const MODES: &str = "use trust_plc::prelude::*;

/// The modes of a pump.
#[trust_enum(name = \"MODE\")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off = 0,
    Auto = 1,
    Manual = 5,
}
";

const PUMP: &str = "use trust_plc::prelude::*;
use crate::modes::Mode;

#[trust_fb(name = \"PUMP\")]
#[budget(\"1us\")]
pub struct Pump {
    #[input] #[init(Mode::Auto)] pub mode: Mode,
    #[output] pub modes: Array<Mode, 1, 2>,
}
";

#[test]
fn an_enumeration_is_declared_before_the_pous_and_named_by_its_variables() {
    // RU-25: the declarations write each enumeration before the POUs, and a variable of it with
    // the enumeration's Structured Text name, an array's element too, starting at the variant
    // written. Catches a type left with its Rust name, which Structured Text does not know, and an
    // enumeration declared after the POU that uses it.
    let lib = "#![cfg_attr(not(test), no_std)]\n#![forbid(unsafe_code)]\n\npub mod modes;\npub mod pump;\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/pump.rs", PUMP),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    assert_eq!(
        declarations_text(&krate),
        "(* GENERATED by trust-runtime from rust/src/modes.rs - do not edit *)\n\
         TYPE\n    MODE : (Off := 0, Auto := 1, Manual := 5);\nEND_TYPE\n\
         \n\
         (* GENERATED by trust-runtime from rust/src/pump.rs - do not edit *)\n\
         {attribute 'rust'}\n\
         FUNCTION_BLOCK PUMP\n\
         VAR_INPUT\n    EN : BOOL := TRUE;\n    mode : MODE := Auto;\nEND_VAR\n\
         VAR_OUTPUT\n    modes : ARRAY[1..2] OF MODE;\n    ENO : BOOL;\nEND_VAR\n\
         END_FUNCTION_BLOCK\n"
    );
}

#[test]
fn a_type_or_a_variant_the_crate_does_not_declare_is_named_where_its_pou_is() {
    // RU-25: a variable's type is a type of RU-25's table or one the crate declares, and the
    // variant it starts at is one of its type's; two types or a type and a POU have one name at
    // most. Catches a declaration that Structured Text would refuse with an error far from its
    // cause.
    let lib = "#![cfg_attr(not(test), no_std)]\n\npub mod modes;\npub mod pump;\n";
    let unknown = PUMP.replace("pub mode: Mode,", "pub mode: Mood,");
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/pump.rs", &unknown),
    ]);
    let found = errors(&root);
    assert!(
        found.iter().any(|error| error.starts_with(
            "rust/src/pump.rs:6:1: PUMP: the variable mode: its type `Mood` is no `#[trust_enum]`"
        )),
        "{found:?}"
    );
    let wrong = PUMP.replace("Mode::Auto", "Mode::Fast");
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/pump.rs", &wrong),
    ]);
    let found = errors(&root);
    assert!(
        found
            .iter()
            .any(|error| error.contains("the variable mode: `Fast` is no value of MODE")),
        "{found:?}"
    );
    let clash = MODES.replace("name = \"MODE\"", "name = \"PUMP\"");
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", &clash),
        ("rust/src/pump.rs", PUMP),
    ]);
    let found = errors(&root);
    assert!(
        found
            .iter()
            .any(|error| error.contains("PUMP is declared twice")),
        "{found:?}"
    );
}

/// A structure with a field of the enumeration, and a block whose variables are of the structure.
const GEOMETRY: &str = "use trust_plc::prelude::*;
use crate::modes::Mode;

#[trust_struct(name = \"POINT\")]
#[derive(Clone, Copy)]
pub struct Point {
    pub x: f64,
    #[init(Mode::Manual)] pub mode: Mode,
}
";

const TRACKER: &str = "use trust_plc::prelude::*;
use crate::geometry::Point;

#[trust_fb(name = \"TRACKER\")]
#[budget(\"1us\")]
pub struct Tracker {
    #[input] pub target: Point,
    #[output] pub path: Array<Point, 1, 2>,
}
";

#[test]
fn a_structure_is_declared_between_the_enumerations_and_the_pous() {
    // RU-25: the declarations write the enumerations, then the structures, then the POUs; a
    // structure's field and a POU's variable of a crate type bear its Structured Text name; the
    // generated code builds the structure by its path. Catches a type left with its Rust name and a
    // structure the generated code would name by a path it cannot reach.
    let lib =
        "#![cfg_attr(not(test), no_std)]\n\npub mod modes;\npub mod geometry;\npub mod tracker;\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/geometry.rs", GEOMETRY),
        ("rust/src/tracker.rs", TRACKER),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    assert_eq!(
        declarations_text(&krate),
        "(* GENERATED by trust-runtime from rust/src/modes.rs - do not edit *)\n\
         TYPE\n    MODE : (Off := 0, Auto := 1, Manual := 5);\nEND_TYPE\n\
         \n\
         (* GENERATED by trust-runtime from rust/src/geometry.rs - do not edit *)\n\
         TYPE\n    POINT :\n    STRUCT\n        x : LREAL;\n        mode : MODE := Manual;\n    \
         END_STRUCT;\nEND_TYPE\n\
         \n\
         (* GENERATED by trust-runtime from rust/src/tracker.rs - do not edit *)\n\
         {attribute 'rust'}\n\
         FUNCTION_BLOCK TRACKER\n\
         VAR_INPUT\n    EN : BOOL := TRUE;\n    target : POINT;\nEND_VAR\n\
         VAR_OUTPUT\n    path : ARRAY[1..2] OF POINT;\n    ENO : BOOL;\nEND_VAR\n\
         END_FUNCTION_BLOCK\n"
    );
    let paths = structure_paths(&krate);
    assert_eq!(
        paths.get("POINT").map(String::as_str),
        Some("::trust_project::geometry::Point")
    );
}

#[test]
fn a_structure_the_generated_code_cannot_reach_or_a_variable_of_it_with_a_value_is_refused() {
    // RU-25: the generated code builds a structure by a path through `pub` modules or the root's
    // re-export, as it calls a POU; a variable of a structure starts at its fields' initial values.
    // Catches a structure the generated code could not name and an initial value the declarations
    // would drop.
    let hidden =
        "#![cfg_attr(not(test), no_std)]\n\npub mod modes;\nmod geometry;\npub mod tracker;\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", hidden),
        ("rust/src/modes.rs", MODES),
        ("rust/src/geometry.rs", GEOMETRY),
        ("rust/src/tracker.rs", TRACKER),
    ]);
    let found = errors(&root);
    assert!(
        found
            .iter()
            .any(|error| error.contains("POINT lies in the module `geometry`, which is not public")),
        "{found:?}"
    );
    let exported = format!("{hidden}pub use geometry::Point;\n");
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", &exported),
        ("rust/src/modes.rs", MODES),
        ("rust/src/geometry.rs", GEOMETRY),
        ("rust/src/tracker.rs", TRACKER),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    assert_eq!(
        structure_paths(&krate).get("POINT").map(String::as_str),
        Some("::trust_project::Point")
    );
    let valued = TRACKER.replace(
        "#[input] pub target: Point,",
        "#[input] #[init(Point::ORIGIN)] pub target: Point,",
    );
    let lib =
        "#![cfg_attr(not(test), no_std)]\n\npub mod modes;\npub mod geometry;\npub mod tracker;\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/geometry.rs", GEOMETRY),
        ("rust/src/tracker.rs", &valued),
    ]);
    let found = errors(&root);
    assert!(
        found.iter().any(|error| error.contains(
            "the variable target: a variable of the structure POINT starts at its fields' initial values"
        )),
        "{found:?}"
    );
}

#[test]
fn the_declarations_take_only_names_structured_text_takes() {
    // RU-22 and specification 01 §3: the declarations a crate's attributes write parse and check
    // under every profile, so every name the attributes take, truST's parser and its check of
    // identifiers take at each place a Rust POU names one (a POU, a VAR variable, a parameter, a
    // structure's field, an enumeration's value) under the IEC profile, the stricter. The list of
    // reserved words is the lexer's and the check's. The check takes three reserved words the
    // attributes keep refusing, as specification 01 §3 reserves them: STEP as a VAR variable, EN and
    // ENO as parameters (IEC Table 18), pinned here (checklist G182). Catches a word the lexer or
    // the check gains that the list lacks, and a name the attributes take that a project's check
    // refuses.
    use trust_hir::db::{Database, FileId, SemanticDatabase, SourceDatabase};
    let source = |path: &str| {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
            .expect("a source of the language")
    };
    let lexer = source("../trust-syntax/src/lexer/tokens/token_kind.rs");
    let mut words: Vec<String> = lexer
        .split("#[token(\"")
        .skip(1)
        .filter_map(|rest| rest.split_once("\", ignore(case))]").map(|(word, _)| word))
        .filter(|word| {
            word.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
        .map(str::to_string)
        .collect();
    // The check's own table, `trust_hir::ident::is_reserved_keyword`'s words.
    let ident = source("../trust-hir/src/ident.rs");
    let table = ident
        .split_once("pub fn is_reserved_keyword")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .map(|(body, _)| body)
        .expect("the check's table");
    words.extend(table.split('"').skip(1).step_by(2).map(str::to_string));
    words.sort_unstable();
    words.dedup();
    let mut reserved: Vec<String> = trust_plc_decl::names::RESERVED
        .iter()
        .map(|word| (*word).to_string())
        .collect();
    reserved.sort_unstable();
    assert_eq!(
        reserved, words,
        "the declarations' reserved words are the lexer's and the check's"
    );
    let places = [
        ("a POU", "FUNCTION_BLOCK {}\nEND_FUNCTION_BLOCK\n"),
        (
            "a VAR variable",
            "FUNCTION_BLOCK FB_NAMES\nVAR\n    {} : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\n",
        ),
        (
            "a parameter",
            "FUNCTION_BLOCK FB_NAMES\nVAR_INPUT\n    {} : BOOL;\nEND_VAR\nEND_FUNCTION_BLOCK\n",
        ),
        (
            "a field",
            "TYPE S_NAMES :\nSTRUCT\n    {} : INT;\nEND_STRUCT\nEND_TYPE\n",
        ),
        (
            "a value",
            "TYPE E_NAMES : ({} := 0, OTHER := 1);\nEND_TYPE\n",
        ),
    ];
    let pinned = [
        ("a VAR variable", "STEP"),
        ("a parameter", "EN"),
        ("a parameter", "ENO"),
    ];
    let mut database = Database::new();
    database.set_dialect(trust_hir::Dialect::Iec);
    let mut takes = |text: String| {
        let parsed = trust_syntax::parser::parse(&text).errors().is_empty();
        database.set_source_text(FileId(0), text);
        parsed
            && !database.diagnostics(FileId(0)).iter().any(|diagnostic| {
                diagnostic.code == trust_hir::diagnostics::DiagnosticCode::InvalidIdentifier
            })
    };
    let mut differing = Vec::new();
    for word in
        words
            .iter()
            .map(String::as_str)
            .chain(["LEVEL", "Level", "REFERENCE", "_ALPHA2", "ONWARD"])
    {
        let attributes = trust_plc_decl::names::takes_name(word);
        for (place, template) in places {
            let checked = takes(template.replace("{}", word));
            let exception = pinned.contains(&(place, word));
            if attributes && !checked {
                differing.push(format!(
                    "{word} as {place}: taken by the attributes, refused by the check"
                ));
            } else if !attributes && checked && !exception {
                differing.push(format!(
                    "{word} as {place}: taken by the check, refused by the attributes"
                ));
            } else if exception && !checked {
                differing.push(format!(
                    "{word} as {place}: no longer taken by the check, no exception"
                ));
            }
        }
    }
    assert!(differing.is_empty(), "{differing:#?}");
}

#[test]
fn an_in_out_or_a_reference_the_sdk_does_not_carry_yet_is_refused() {
    // RU-29 as built so far (checklist G183): an in-out and a reference reach their variable through
    // the place of the type it has, a structure's too, and a function's string in-out the caller's
    // string of any capacity (DEV-035), so HOLDER and LABEL are declared. A reference's place does
    // not hold the type it names, so an in-out of a reference, a reference to one, an array of them
    // included, and a structure's field that is a reference to a reference are refused, each with
    // its reason. Catches a declaration whose glue could not be built, with a compiler error in its
    // place, and an in-out refused that is carried now.
    let lib =
        "#![cfg_attr(not(test), no_std)]\n\npub mod modes;\npub mod geometry;\npub mod tracker;\n\
               pub mod uses;\n";
    let uses = "use trust_plc::prelude::*;\nuse crate::geometry::Point;\n\n\
                #[trust_struct(name = \"LINKED\")]\n#[derive(Clone, Copy)]\npub struct Linked {\n    \
                pub next: Ref<Ref<i16>>,\n}\n\n\
                #[trust_fb(name = \"HOLDER\")]\n#[budget(\"1us\")]\npub struct Holder {\n    \
                #[in_out] pub spot: Ref<Point>,\n    #[input] pub seen: Ref<Point>,\n}\n\n\
                #[trust_fb(name = \"CHAIN\")]\n#[budget(\"1us\")]\npub struct Chain {\n    \
                #[in_out] pub link: Ref<Ref<i16>>,\n    #[input] pub far: Ref<Array<Ref<i16>, 0, 1>>,\n}\n\n\
                #[trust_function(name = \"LABEL\")]\n#[budget(\"1us\")]\n\
                pub fn label(_cx: &mut Cx, text: InOut<'_, Str<20>>) -> Result<(), Fault> {\n    \
                let _ = text;\n    Ok(())\n}\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/geometry.rs", GEOMETRY),
        ("rust/src/tracker.rs", TRACKER),
        ("rust/src/uses.rs", uses),
    ]);
    let found = errors(&root);
    assert!(
        !found
            .iter()
            .any(|error| error.contains("HOLDER") || error.contains("LABEL")),
        "{found:?}"
    );
    let refused = [
        (
            "LINKED",
            "the field next: a reference to a reference is not carried yet",
        ),
        (
            "CHAIN",
            "the variable link: an in-out of a reference is not carried yet",
        ),
        (
            "CHAIN",
            "the variable far: a reference to a reference is not carried yet",
        ),
    ];
    for (pou, reason) in refused {
        assert!(
            found
                .iter()
                .any(|error| error.contains(pou) && error.contains(reason)),
            "{pou}: {reason}\n{found:?}"
        );
    }
}

/// A crate whose block AXIS has the method `jog`.
const AXIS: &str = "use trust_plc::prelude::*;

#[trust_fb(name = \"AXIS\")]
#[budget(\"1us\")]
pub struct Axis {
    #[input] pub target: f64,
}

impl Axis {
    #[trust_method]
    #[budget(\"2us\")]
    pub fn jog(&mut self, _cx: &mut Cx, distance: f64) -> Result<f64, Fault> {
        Ok(distance)
    }
}
";

#[test]
fn a_blocks_methods_are_declared_with_it() {
    // RU-32: the `#[trust_method]` functions of a block's `impl` blocks are its methods, declared
    // after its variables, each found where it lies for a tool to open (RU-50); a method of a type
    // that is no `#[trust_fb]` struct, and one named as a variable of its block is, are refused at
    // their place. Catches a method left out of the declarations, one its declaration could not
    // hold, and a tool sent away from a method's `fn`.
    let lib = "#![cfg_attr(not(test), no_std)]\n\npub mod axis;\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/axis.rs", AXIS),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    let text = declarations_text(&krate);
    assert!(
        text.ends_with(
            "VAR_OUTPUT\n    ENO : BOOL;\nEND_VAR\n\
             METHOD PUBLIC jog : LREAL\nVAR_INPUT\n    distance : LREAL;\nEND_VAR\nEND_METHOD\n\
             END_FUNCTION_BLOCK\n"
        ),
        "{text}"
    );
    // `#[trust_method]` at column 4 of line 10 to the end of `jog`, column 14 of line 12.
    assert_eq!(
        krate.pous[0].method_items,
        [(
            "rust/src/axis.rs".to_string(),
            ItemSpan {
                start: (10, 4),
                end: (12, 14)
            }
        )]
    );
    let stray = format!(
        "{AXIS}\npub struct Other;\n\nimpl Other {{\n    #[trust_method]\n    #[budget(\"1us\")]\n    \
         pub fn run(&mut self, _cx: &mut Cx) -> Result<(), Fault> {{\n        Ok(())\n    }}\n}}\n\n\
         impl Axis {{\n    #[trust_method]\n    #[budget(\"1us\")]\n    \
         pub fn target(&mut self, _cx: &mut Cx) -> Result<(), Fault> {{\n        Ok(())\n    }}\n}}\n"
    );
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/axis.rs", &stray),
    ]);
    let found = errors(&root);
    assert!(
        found
            .iter()
            .any(|error| error.contains("the method run is of `Other`, which is not one")),
        "{found:?}"
    );
    assert!(
        found.iter().any(
            |error| error.contains("the method target of AXIS is named as target of the block")
        ),
        "{found:?}"
    );
}

/// A crate whose block AIM has a method with variables and a result of the crate's types, one of
/// them named otherwise in Structured Text.
const AIM: &str = "use trust_plc::prelude::*;
use crate::modes::Mode;

#[trust_struct(name = \"S_SPOT\")]
#[derive(Clone, Copy)]
pub struct Spot {
    pub x: f64,
}

#[trust_fb(name = \"AIM\")]
#[budget(\"1us\")]
pub struct Aim {
    #[input] pub gain: f64,
}

impl Aim {
    #[trust_method]
    #[budget(\"1us\")]
    pub fn aim(&mut self, _cx: &mut Cx, spot: Spot, mode: Mode) -> Result<Spot, Fault> {
        let _ = mode;
        Ok(spot)
    }
}
";

#[test]
fn a_methods_variables_bear_the_crates_type_names_and_take_its_checks() {
    // RU-25, RU-29, RU-32: a method's variables and result of the crate's types bear their
    // Structured Text names, as the block's own variables do, and take the same checks: a type the
    // crate does not declare is refused, and a method's string in-out is the caller's string of any
    // capacity (DEV-035), as a function's is. Catches a method declared with its types' Rust names,
    // which Structured Text does not know, and a method's variable that skips the checks.
    let lib = "#![cfg_attr(not(test), no_std)]\n\npub mod modes;\npub mod aim;\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/aim.rs", AIM),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    let text = declarations_text(&krate);
    assert!(
        text.ends_with(
            "METHOD PUBLIC aim : S_SPOT\nVAR_INPUT\n    spot : S_SPOT;\n    mode : MODE;\nEND_VAR\n\
             END_METHOD\nEND_FUNCTION_BLOCK\n"
        ),
        "{text}"
    );
    let refused = format!(
        "{AIM}\nimpl Aim {{\n    #[trust_method]\n    #[budget(\"1us\")]\n    \
         pub fn tag(&mut self, _cx: &mut Cx, text: InOut<'_, Str<8>>) -> Result<(), Fault> {{\n        \
         let _ = text;\n        Ok(())\n    }}\n\n    #[trust_method]\n    #[budget(\"1us\")]\n    \
         pub fn odd(&mut self, _cx: &mut Cx, x: Unknown) -> Result<(), Fault> {{\n        \
         let _ = x;\n        Ok(())\n    }}\n}}\n"
    );
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/modes.rs", MODES),
        ("rust/src/aim.rs", &refused),
    ]);
    let found = errors(&root);
    assert!(
        !found.iter().any(|error| error.contains("method tag")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|error| error
            .contains("AIM: the variable x of the method odd: its type `Unknown` is no")),
        "{found:?}"
    );
}

/// A crate whose program AXIS has inputs, outputs, a retained variable and an internal one.
const PROGRAM: &str = "use trust_plc::prelude::*;

/// Moves its position half the way to its target.
#[trust_program(name = \"AXIS\")]
#[budget(\"2us\")]
pub struct Axis {
    #[input] pub target: f64,
    #[output] pub command: f64,
    #[retain] pub runs: u32,
    position: f64,
}
";

#[test]
fn a_rust_program_is_declared_as_a_program_without_en_eno_in_outs_or_methods() {
    // RU-35, RU-37: `#[trust_program]` declares a PROGRAM with its inputs, outputs, retained and
    // internal variables in their order and no EN or ENO, which no program has; an in-out, which
    // its program connections could not bind, and a method, which a Rust program has not, are
    // refused at their place with their reasons. Catches a program declared as a block, with
    // EN/ENO a configuration could not connect, and a method or an in-out declared without a body
    // that could run it.
    let lib = "#![cfg_attr(not(test), no_std)]\n\npub mod axis;\n";
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/axis.rs", PROGRAM),
    ]);
    let krate = read(&root).expect("the crate reads").expect("a crate");
    assert_eq!(
        declarations_text(&krate),
        "(* GENERATED by trust-runtime from rust/src/axis.rs - do not edit *)\n\
         {attribute 'rust'}\n\
         PROGRAM AXIS\n\
         VAR_INPUT\n    target : LREAL;\nEND_VAR\n\
         VAR_OUTPUT\n    command : LREAL;\nEND_VAR\n\
         VAR RETAIN\n    runs : UDINT;\nEND_VAR\n\
         VAR\n    position : LREAL;\nEND_VAR\n\
         END_PROGRAM\n"
    );
    let refused = format!(
        "{PROGRAM}\nimpl Axis {{\n    #[trust_method]\n    #[budget(\"1us\")]\n    \
         pub fn jog(&mut self, _cx: &mut Cx) -> Result<(), Fault> {{\n        Ok(())\n    }}\n}}\n\n\
         #[trust_program(name = \"HOLDING\")]\n#[budget(\"1us\")]\npub struct Holding {{\n    \
         #[in_out] pub level: Ref<f64>,\n}}\n"
    );
    let root = project(&[
        ("rust/Cargo.toml", MANIFEST),
        ("rust/src/lib.rs", lib),
        ("rust/src/axis.rs", &refused),
    ]);
    let found = errors(&root);
    assert!(
        found.iter().any(|error| error.contains(
            "the method jog is of the Rust program `Axis`, and a Rust program has no methods"
        )),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|error| error.contains("it has no in-out (specification 48 RU-35)")),
        "{found:?}"
    );
}
