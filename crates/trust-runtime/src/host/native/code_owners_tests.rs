//! Whose a function is, as specification 52 RC-61 has it: Structured Text by the file that declares it, Rust
//! code by the first crate in its name that is not Rust's own. The names are those of real modules.

use std::path::Path;

use super::*;
use crate::native::library_crates::LibraryCrate;
use crate::native::rust_pous::{layout, RustCrate};

fn library(name: &str, library: &str) -> LibraryCrate {
    LibraryCrate {
        library: library.into(),
        folder: "native".into(),
        label: "native".into(),
        project: ".".into(),
        sources: "src".into(),
        package: name.into(),
        name: name.into(),
        families: Vec::new(),
    }
}

/// The file that declares each function of the example, by its name in the generated code.
fn declared(function: &str) -> Option<String> {
    let label = match function {
        "prog_MAIN" => "src/main.st",
        "f_UPPERCASE" | "fb_TICKER" => "/libraries/oscat/src/text.st",
        _ => return None,
    };
    Some(label.into())
}

/// RC-61: every kind of function goes to whoever wrote it. The generic code of Rust's library counts for the
/// crate whose types it is compiled for, whatever stands before that crate in the name; the closure of a
/// Structured Text function counts for the function's file; what the build writes itself, for truST. Catches
/// a library whose code hides under Rust's name, and one that is charged with truST's functions.
#[test]
fn a_function_belongs_to_whoever_wrote_it() {
    let libraries = [library("comm_native", "Comm"), library("comm", "Radio")];
    let rust = RustCode {
        project: None,
        libraries: &libraries,
        families: &[],
    };
    let text = CodeOwner::File("/libraries/oscat/src/text.st".into());
    let comm = CodeOwner::LibraryCrate("Comm".into());
    for (name, expected) in [
        (
            "trust_module::prog_MAIN::{closure#0}",
            CodeOwner::File("src/main.st".into()),
        ),
        ("trust_module::f_UPPERCASE", text.clone()),
        ("st::__generated::fb_TICKER", text.clone()),
        ("trust_module::init_area_g", CodeOwner::Trust),
        ("st::Ticker::call", CodeOwner::Trust),
        ("trust_entry_0", CodeOwner::Trust),
        ("trust_plc_lib::number_text::write_real", CodeOwner::Trust),
        ("comm_native::tcp::Client::exchange", comm.clone()),
        ("comm::send", CodeOwner::LibraryCrate("Radio".into())),
        (
            "<comm_native::tcp::Client as trust_plc::family::Family>::stop",
            comm.clone(),
        ),
        (
            "core::ptr::drop_in_place::<comm_native::tcp::Client>",
            comm,
        ),
        (
            "<core::iter::Map<u8, trust_module::f_UPPERCASE::{closure#1}> as core::iter::Iterator>::next",
            text,
        ),
        ("libm::math::rem_pio2::rem_pio2", CodeOwner::OtherCrates),
        ("compiler_builtins::float::add::__adddf3", CodeOwner::OtherCrates),
        ("core::str::count::do_count_chars", CodeOwner::OtherCrates),
        ("memcpy", CodeOwner::OtherCrates),
    ] {
        assert_eq!(owner(name, declared, Some(rust)), expected, "{name}");
    }
}

/// RC-61: a function's name gives its crate's name and no more. Two libraries whose crates are both called
/// `native` share a line, and so do a library and the project; a message names each library that the function
/// can be of. Catches a library that is charged with another one's code, or blamed for it.
#[test]
fn libraries_whose_crates_have_one_name_are_named_together() {
    let libraries = [
        library("native", "Comm"),
        library("native", "Radio"),
        library("press", "Press"),
    ];
    let rust = |project| RustCode {
        project,
        libraries: &libraries,
        families: &[],
    };
    let owner_of = |name, project| owner(name, declared, Some(rust(project)));
    let both = CodeOwner::LibraryCrate("Comm and Radio".into());
    assert_eq!(owner_of("native::tcp::send", None), both);
    let press = RustCrate {
        name: "press".into(),
        package: "press".into(),
        root: "rust/src/lib.rs".into(),
        pous: Vec::new(),
        enumerations: Vec::new(),
        structures: Vec::new(),
        layout: layout(Path::new("a folder without a project")).expect("the usual places"),
        structured_text: Vec::new(),
    };
    let shared = CodeOwner::LibraryCrate("Press and the project".into());
    assert_eq!(owner_of("press::stamp", Some(&press)), shared);

    let named = |name| rust(None).named(name);
    assert_eq!(
        named("native::tcp::send"),
        "native::tcp::send of the library Comm or Radio"
    );
    assert_eq!(named("press::stamp"), "press::stamp of the library Press");
    assert_eq!(named("own::stamp"), "own::stamp");
}

/// RC-61: the bytes of each owner's functions add up, and a build without Rust code of its own has owners
/// too. Catches a function that is counted twice or left out.
#[test]
fn an_owners_functions_add_up() {
    let sized = |name: &str, bytes| SizedFunction {
        name: name.into(),
        bytes,
    };
    let functions = [
        sized("trust_module::f_UPPERCASE", 700),
        sized("trust_module::fb_TICKER", 40),
        sized("trust_module::prog_MAIN", 5),
        sized("trust_plc_lib::math::real32", 900),
        sized("libm::math::sqrt", 60),
    ];
    let owners: Vec<_> = of(&functions, declared, None).into_iter().collect();
    assert_eq!(
        owners,
        [
            (CodeOwner::File("/libraries/oscat/src/text.st".into()), 740),
            (CodeOwner::File("src/main.st".into()), 5),
            (CodeOwner::Trust, 900),
            (CodeOwner::OtherCrates, 60),
        ]
    );
}
