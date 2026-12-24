//! The marks of the variables whose addresses overlap (specification 44 §7.7): which declarations
//! of a program have one, by hand from their addresses.

use trust_hir::Dialect;
use trust_runtime_core::native::image::Target;

use super::super::front::Front;
use super::super::prepare::{generate, Generation, Prepared};
use crate::harness::SourceFile;

/// The program of `source`, prepared for a computer.
fn prepared<'a>(front: &'a Front) -> Prepared<'a> {
    generate(front, &[], Generation::for_target(Target::X86_64), false)
        .expect("the test project generates")
}

fn front(source: &str) -> Front {
    let file = SourceFile::with_path("src/main.st", source);
    Front::analyze(&[file], &[], Dialect::Iec).expect("the test project checks")
}

/// `declarations` in the program `Main`, run by one task.
fn program(declarations: &str) -> String {
    format!(
        "PROGRAM Main\nVAR\n{declarations}\nEND_VAR\nEND_PROGRAM\n\
         CONFIGURATION Cell\nRESOURCE Station ON PLC\n\
         TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);\n\
         PROGRAM M WITH Fast : Main;\nEND_RESOURCE\nEND_CONFIGURATION\n"
    )
}

/// The names in capitals of the variables of `Main` whose writes are shared.
fn shared_of(declarations: &str) -> Vec<String> {
    let front = front(&program(declarations));
    let prepared = prepared(&front);
    let shared = &prepared.model.types.shared;
    assert!(shared.globals.is_empty() && shared.members.is_empty());
    shared
        .programs
        .iter()
        .map(|(_, name)| name.clone())
        .collect()
}

/// `%QX0.3` is the fourth bit of `%QB0`, `%QX1.0` the first of the next byte: the byte and its
/// bit are shared, the bit beside them is not. Catches a mark by the byte's number alone and an end
/// that counts one bit too many.
#[test]
fn a_bit_inside_a_byte_is_shared_and_the_next_byte_is_not() {
    let shared = shared_of("status AT %QB0 : BYTE; fault AT %QX0.3 : BOOL; next AT %QX1.0 : BOOL;");
    assert_eq!(shared, ["FAULT", "STATUS"]);
}

/// The same numbers in the three images are three places (IEC 61131-3 Table 16). Catches a mark
/// that leaves the image out.
#[test]
fn one_address_in_two_images_is_not_shared() {
    let shared = shared_of("a AT %IW2 : WORD; b AT %QW2 : WORD; c AT %MW2 : WORD;");
    assert_eq!(shared, Vec::<String>::new());
}

/// A long word covers bytes 0 to 7, so it meets the word in its last two bytes, although a bit
/// that lies between them in the order of the addresses ends before the word begins. Catches a sweep that
/// compares neighbours alone.
#[test]
fn a_wide_variable_meets_every_one_that_it_covers() {
    let shared = shared_of(
        "wide AT %ML0 : LWORD; flag AT %MX1.0 : BOOL; last AT %MW6 : WORD; past AT %MW8 : WORD;",
    );
    assert_eq!(shared, ["FLAG", "LAST", "WIDE"]);
}

/// Two variables at one hierarchical address share its value; one at another address of the same
/// first number does not, nor one of another size or another bit at the same numbers (specification 03
/// §5). Catches a hierarchical address taken for the byte of its first number, or for its numbers alone.
#[test]
fn one_hierarchical_address_is_shared() {
    let shared = shared_of(
        "first AT %QW2.5.7 : WORD; second AT %QW2.5.7 : WORD; other AT %QW2.5.8 : WORD;
         flat AT %QW2 : WORD; narrow AT %QB2.5.7 : BYTE;
         bit AT %QX2.5.7 : BOOL; beside AT %QX2.5.6 : BOOL;",
    );
    assert_eq!(shared, ["FIRST", "SECOND"]);
}

/// One element of an array at `%QW4` to `%QW8` lies where the word does, so writes of the array are
/// shared; `alone` at `%QW10` is not. Catches an array that is judged by its first element.
#[test]
fn an_arrays_later_element_counts() {
    let shared = shared_of(
        "speeds AT %QW4 : ARRAY[1..3] OF INT; third AT %QW8 : INT; alone AT %QW10 : INT;",
    );
    assert_eq!(shared, ["SPEEDS", "THIRD"]);
}

/// A program without two variables at one place has no mark, and no write of it, by name, through
/// a reference or by a block's output, is followed by a step: it has no code for what it does not
/// use. Catches a mark for every located variable, and a step after every write through a reference.
#[test]
fn a_program_without_overlaps_shares_nothing() {
    let source = "FUNCTION_BLOCK Blinker\nVAR_OUTPUT\nq : BOOL;\nEND_VAR\nq := NOT q;\n\
                  END_FUNCTION_BLOCK\n\
                  PROGRAM Main\nVAR\n\
                  run AT %QX0.0 : BOOL; ready AT %QX0.1 : BOOL; level AT %QW1 : INT;\n\
                  way : REF_TO INT; blinker : Blinker;\nEND_VAR\n\
                  way := REF(level);\nrun := TRUE;\nway^ := 5;\nblinker(q => ready);\n\
                  END_PROGRAM\n\
                  CONFIGURATION Cell\nRESOURCE Station ON PLC\n\
                  TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);\n\
                  PROGRAM M WITH Fast : Main;\nEND_RESOURCE\nEND_CONFIGURATION\n";
    let front = front(source);
    let prepared = prepared(&front);
    assert!(!prepared.model.types.shared.any());
    let steps: Vec<&str> = prepared
        .generated
        .source
        .lines()
        .filter(|line| line.contains(".share("))
        .collect();
    assert_eq!(steps, Vec::<&str>::new());
}

/// The bodies of a program with a global word and a program's bit of it: each write is followed by
/// its `share`, and a write of the variable that has no address is not. Catches a store without
/// its step and a step after every store.
#[test]
fn a_shared_write_is_followed_by_its_step() {
    let source = "PROGRAM Main\nVAR\nfault AT %MX0.3 : BOOL; n : INT;\nEND_VAR\n\
                  VAR_EXTERNAL\nstatus : WORD;\nEND_VAR\n\
                  fault := TRUE;\nstatus := 16#0001;\nn := 5;\nEND_PROGRAM\n\
                  CONFIGURATION Cell\nVAR_GLOBAL\nstatus AT %MW0 : WORD;\nEND_VAR\n\
                  RESOURCE Station ON PLC\nTASK Fast (INTERVAL := T#10ms, PRIORITY := 1);\n\
                  PROGRAM M WITH Fast : Main;\nEND_RESOURCE\nEND_CONFIGURATION\n";
    let front = front(source);
    let prepared = prepared(&front);
    let shared = &prepared.model.types.shared;
    assert!(shared.globals.contains("STATUS"), "{shared:?}");
    let lines: Vec<&str> = prepared.generated.source.lines().map(str::trim).collect();
    let stores: Vec<(&str, &str)> = lines
        .windows(2)
        .filter(|pair| pair[1].contains(".areas.share("))
        .map(|pair| (pair[0], pair[1]))
        .collect();
    assert_eq!(
        stores,
        [
            (
                "me.FAULT.set(u8::from(true));",
                "w.areas.share(cx, &me.FAULT);"
            ),
            ("w.g.STATUS.set(1u16);", "w.areas.share(cx, &w.g.STATUS);"),
        ]
    );
}
