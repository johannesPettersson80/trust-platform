//! The AArch64 module keeps no value in `x18` (specification 44 §4.4): macOS reserves the register
//! and may overwrite it when it switches threads, so a module whose code names it computes a wrong
//! value or crashes at random on a Mac with Apple silicon, and more often the busier the computer.
//! The test builds the OSCAT core fixture, the project that uses the most of the program library,
//! for `aarch64` and reads the linked module's machine code (`native_module_support`).
#![cfg(unix)]

mod native_module_support;

use native_module_support::{instructions, oscat_module, Folder};

/// Whether `instruction` names `x18` or `w18` in its operands: a branch's target symbol and a comment
/// after them may spell anything.
fn names_x18(instruction: &str) -> bool {
    let operands = instruction.split(['<', '/']).next().unwrap_or_default();
    operands
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token == "x18" || token == "w18")
}

#[test]
fn an_aarch64_module_names_no_x18() {
    // Specification 44 §4.4: "The AArch64 module reserves `x18`, which macOS reserves." Every
    // instruction of the linked module counts: the generated code, the program library and the
    // compiler's own functions. Until 6 November 2026 the libraries were built without the
    // reservation, and this module named x18 in 140 instructions, among them `write_parts`, which
    // `CONCAT` runs, and `find`, which `FIND` runs: on macOS, OSCAT's `DT_TO_STRF` once gave
    // '2026-0 4-15 13:14'. A build that leaves any library or compiler function without the
    // reservation names x18 again.
    let folder = Folder::new("trust-aarch64-x18");
    let module = oscat_module(&folder, "aarch64", "aarch64-unknown-linux-gnu");
    let instructions = instructions(&module, &[]);
    let named: Vec<&str> = instructions
        .iter()
        .map(String::as_str)
        .filter(|instruction| names_x18(instruction))
        .collect();
    assert!(
        named.is_empty(),
        "{} of {} instructions name x18 or w18, the first:\n{}",
        named.len(),
        instructions.len(),
        named
            .iter()
            .take(20)
            .copied()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
