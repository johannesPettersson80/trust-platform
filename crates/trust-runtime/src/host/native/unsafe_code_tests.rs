//! What counts as `unsafe` code, and in which files the build looks for it (specification 48 RU-20,
//! RU-43). The words of RU-20 are the ones that the lint `unsafe_code` of the pinned compiler names,
//! tried with it on 23 December 2026.

use std::path::{Path, PathBuf};

use super::{files_read, in_compiled, words_below};

/// A new folder with the file `name`, which holds `text`.
fn file(name: &str, text: &[u8]) -> PathBuf {
    let file = trust_test_support::unique_temp_path("unsafe-code").join(name);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    std::fs::write(&file, text).expect("the file");
    file
}

/// The lines and words of `unsafe` code in a file `name` that holds `text`.
fn found(name: &str, text: &str) -> Vec<(usize, &'static str)> {
    let places = in_compiled(&file(name, text.as_bytes())).expect("the file reads");
    places
        .iter()
        .map(|place| (place.line, place.word))
        .collect()
}

#[test]
fn each_construct_that_the_compiler_calls_unsafe_is_found() {
    // RU-20. Catches a build that knows the keyword alone: before edition 2024 a function that takes the
    // name `memcpy` with `#[no_mangle]` replaces the program's own, and `global_asm!` writes machine code
    // in every edition, all without the keyword.
    for (text, expected) in [
        ("fn f(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n", vec![(2, "unsafe")]),
        ("unsafe impl Sync for A {}\n", vec![(1, "unsafe")]),
        ("#[no_mangle]\npub fn memcpy() {}\n", vec![(1, "no_mangle")]),
        ("#[r#no_mangle]\npub fn memcpy() {}\n", vec![(1, "no_mangle")]),
        ("#[export_name = \"memcpy\"]\npub fn f() {}\n", vec![(1, "export_name")]),
        ("#[link_section = \".x\"]\nstatic A: u8 = 1;\n", vec![(1, "link_section")]),
        ("#[cfg_attr(all(), no_mangle)]\npub fn f() {}\n", vec![(1, "no_mangle")]),
        ("\ncore::arch::global_asm!(\"nop\");\n", vec![(2, "global_asm")]),
        ("use core::arch::global_asm as text;\ntext!(\"nop\");\n", vec![(1, "global_asm")]),
        // An attribute that a macro writes from the name that it is given.
        ("name!(no_mangle);\nname! { export_name }\n", vec![(1, "no_mangle"), (2, "export_name")]),
        ("macro_rules! name {\n    ($f:ident) => {\n        #[no_mangle]\n        fn $f() {}\n    };\n}\n", vec![(3, "no_mangle")]),
        // A crate that the SDK does not serve may have a function `__at`; the machine code beside it counts.
        ("fn __at() {} core::arch::global_asm!(\"nop\");\n", vec![(1, "global_asm")]),
        // Edition 2024 writes the attribute with the keyword: one place.
        ("#[unsafe(no_mangle)]\npub fn f() {}\n", vec![(1, "unsafe")]),
    ] {
        assert_eq!(found("lib.rs", text), expected, "{text}");
    }
}

#[test]
fn a_name_or_a_text_that_only_looks_like_unsafe_code_is_none() {
    // RU-43: the text is read as the compiler reads it. Catches a build that refuses a crate for its
    // comments, its texts or the names of its own functions.
    for text in [
        "// unsafe in a comment\n//! #[no_mangle]\npub fn f() -> &'static str {\n    \"unsafe\"\n}\n",
        "/// No `unsafe` code, no global_asm!.\npub fn no_mangle(link_section: u8) -> u8 {\n    link_section\n}\n",
        "pub struct A { export_name: u8 }\nfn f(a: &A) -> u8 {\n    a.export_name\n}\n",
        "fn f(no_mangle: bool) -> bool {\n    !g(no_mangle)\n}\n",
        "pub fn r#unsafe() {}\n",
    ] {
        assert_eq!(found("lib.rs", text), [], "{text}");
    }
}

#[test]
fn a_file_of_another_name_is_code_when_it_reads_as_code() {
    // RU-43: a crate takes its README as its documentation with `include_str!`, and `include!` takes items or
    // an expression from a file of any name. Catches a crate refused because its README says "No unsafe
    // code.", and code in `more.inc` that nobody reads, also where the keyword stands before tokens that only
    // a macro understands.
    for text in [
        "# Gain\n\nNo unsafe code. It has no unsafe, and unsafe [parts] neither.\n",
        "This crate holds no unsafe\n",
        "```rust\nunsafe { never() }\n```\n",
        "unsafe: never\n",
    ] {
        assert_eq!(found("README.md", text), [], "{text}");
    }
    let table = file("table.bin", &[0xFF, 0x00, 0xFE]);
    assert_eq!(in_compiled(&table), Ok(Vec::new()));
    for (text, line) in [
        ("pub fn f(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n", 2),
        ("unsafe impl Sync for A {}\n", 1),
        ("pass!(unsafe, *p);\n", 1),
        ("[\n    unsafe { *P },\n]\n", 2),
    ] {
        assert_eq!(found("more.inc", text), [(line, "unsafe")], "{text}");
    }
    assert_eq!(
        found("more.inc", "#[no_mangle]\nfn f() {}\n"),
        [(1, "no_mangle")]
    );
}

#[test]
fn a_rust_file_that_does_not_read_is_no_empty_one() {
    // RU-43 refuses it. Catches a build that passes over a file which the compiler could read and it
    // could not.
    let unread = file("lib.rs", b"pub fn f() { \"\n");
    assert!(in_compiled(&unread).is_err());
    let upper = file("MORE.RS", b"pub fn f() { \"\n");
    assert!(in_compiled(&upper).is_err());
    let bytes = file("lib.rs", &[b'/', b'/', 0xFF]);
    assert!(in_compiled(&bytes).is_err());
    assert!(in_compiled(&unread.with_file_name("gone.rs")).is_err());
}

#[test]
fn the_folder_is_searched_for_the_keyword_in_the_order_of_the_files() {
    // RU-43: before the compile the build reads every Rust file in the folder of the crate's library, for
    // the keyword alone: another word may stand in a file that is never compiled. Catches a walk that
    // stops at the first folder, and one that refuses a crate for its tests' `#[no_mangle]`.
    let inner = file("inner/deep.rs", b"\nunsafe fn f() {}\n");
    let folder = inner.ancestors().nth(2).expect("the folder");
    std::fs::write(
        folder.join("a.rs"),
        "#[no_mangle]\nfn f() {}\nunsafe fn g() {}\n",
    )
    .expect("a.rs");
    std::fs::write(folder.join("template.rs"), "{{ \"unsafe\n").expect("template.rs");
    std::fs::write(folder.join("notes.txt"), "unsafe fn f() {}").expect("notes.txt");
    let places = words_below(folder);
    let named: Vec<(&Path, usize)> = places
        .iter()
        .map(|place| (place.file.as_path(), place.line))
        .collect();
    assert_eq!(
        named,
        [(folder.join("a.rs").as_path(), 3), (inner.as_path(), 2)]
    );
}

#[test]
fn a_place_names_its_file_its_line_and_what_stands_there() {
    // RU-43: a refusal names the file and the line; an attribute is not what a reader looks for when the
    // message says `unsafe`, so its name stands in it.
    let attribute = file("lib.rs", b"\n#[no_mangle]\nfn f() {}\n");
    let place = &in_compiled(&attribute).expect("the file reads")[0];
    let path = attribute.display();
    assert_eq!(
        place.to_string(),
        format!("`unsafe` code (`no_mangle`) at {path}:2")
    );
    let keyword = file("lib.rs", b"unsafe fn f() {}\n");
    let place = &in_compiled(&keyword).expect("the file reads")[0];
    let path = keyword.display();
    assert_eq!(place.to_string(), format!("`unsafe` code at {path}:1"));
}

#[test]
fn the_compilers_list_names_every_file_that_it_read_for_a_crate() {
    // The form is the pinned compiler's, of a crate with a README of two words: a line for each of its
    // outputs with all files, then one for each file, their spaces escaped, then the variables that the
    // crate reads, one of which ends in a `:` here. Catches a list whose file with a space is looked for by
    // another name, or is left out, and a variable taken for a file.
    let library = file("libgain-05023bcdbce7e3e7.rlib", b"");
    let list = library.with_file_name("gain-05023bcdbce7e3e7.d");
    std::fs::write(
        &list,
        "/w/deps/gain-05023bcdbce7e3e7.d: /v/gain/src/lib.rs /v/gain/src/../READ\\ ME.md\n\n\
         /w/deps/libgain-05023bcdbce7e3e7.rlib: /v/gain/src/lib.rs /v/gain/src/../READ\\ ME.md\n\n\
         /v/gain/src/lib.rs:\n/v/gain/src/../READ\\ ME.md:\n\n\
         # env-dep:CARGO_PKG_NAME=gain\n# env-dep:FOLDERS=/v/a:/v/b:\n",
    )
    .expect("the list");
    let files = ["/v/gain/src/lib.rs", "/v/gain/src/../READ ME.md"].map(PathBuf::from);
    assert_eq!(files_read(&library), Ok(files.to_vec()));
    // `cargo check` writes the crate's metadata alone.
    assert_eq!(
        files_read(&library.with_extension("rmeta")),
        Ok(files.to_vec())
    );
}

#[test]
fn a_missing_or_empty_list_is_no_crate_without_files() {
    // RU-43. Catches a crate that passes unread because its list was not found.
    let library = file("libgain-1.rlib", b"");
    let list = library.with_file_name("gain-1.d");
    let error = files_read(&library).expect_err("no list");
    assert!(error.starts_with(&list.display().to_string()), "{error}");
    std::fs::write(&list, "/w/deps/gain-1.d: \n").expect("the list");
    let error = files_read(&library).expect_err("no file");
    assert_eq!(error, format!("{} names no file", list.display()));
}
