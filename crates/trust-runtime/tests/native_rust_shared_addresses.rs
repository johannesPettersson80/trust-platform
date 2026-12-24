//! What Rust code writes into a variable whose address another one's overlaps (specification 03 §5,
//! "Variables at Overlapping Addresses"), that one holds too (specification 44 §7.7): through a `Ref` at
//! once, through a function's `InOut` once its call has ended, also with a fault (specification 48 RU-29),
//! and of a body's own variables, a held Structured Text block's among them, those that the body changed
//! (RU-28, RU-39); and what a library's code gives its blocks (specification 44 §8.11). Every expected
//! value is worked out by hand from the addresses: `%QX0.3` is bit 3 of `%QW0`, 16#0008.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`, with cargo and the SDK's
//! sources.

mod library_code_support;
mod rust_pous_support;

use library_code_support::pulse;
use rust_pous_support::{built, custom_project, manifest};
use trust_runtime::error::RuntimeError;
use trust_runtime::native::{load, HostCode, NativeProgram, NoHooks, Target};
use trust_runtime::value::{Duration, Value};
use trust_runtime::{CompiledRuntime, RestartMode};

/// The crate's blocks, its function and its program.
const CRATE: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

/// Sets the word it refers to to 16#0009, tells what the bit then reads, and clears the bit.
#[trust_fb(name = \"SETTER\")]
#[budget(\"2us\")]
pub struct Setter {
    #[in_out]
    pub status: Ref<Word>,
    #[in_out]
    pub fault: Ref<bool>,
    #[output]
    pub seen: bool,
}

impl Body for Setter {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.status.set(cx, Word(0x0009))?;
        self.seen = self.fault.get(cx)?;
        self.fault.set(cx, false)
    }
}

/// Sets the word it is given to 16#0009, and ends with a fault when it is told to.
#[trust_function(name = \"RAISE\")]
#[budget(\"1us\")]
pub fn raise(cx: &mut Cx, status: InOut<'_, Word>, fail: bool) -> Result<bool, Fault> {
    status.set(Word(0x0009));
    if fail {
        return Err(rust_fault(cx, 7, 0, 0));
    }
    Ok(true)
}

/// Holds a lamp whose input lies at an address: switches it on by a call, or through the word there.
#[trust_fb(name = \"DESK\")]
#[budget(\"2us\")]
pub struct Desk {
    #[in_out]
    pub status: Ref<Word>,
    #[input]
    pub direct: bool,
    #[output]
    pub seen: Word,
    lamp: st::LAMP,
}

impl Body for Desk {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        if self.direct {
            return self.status.set(cx, Word(0x0008));
        }
        self.lamp.input.LIT = true;
        self.lamp.call(cx)?;
        self.seen = self.status.get(cx)?;
        Ok(())
    }
}

/// Holds a mixer: writes two of its inputs' addresses through references, then changes the last field of
/// its grid and the name of its order, and calls it.
#[trust_fb(name = \"PLANNER\")]
#[budget(\"4us\")]
pub struct Planner {
    #[in_out]
    pub corner: Ref<Byte>,
    #[in_out]
    pub amount: Ref<Word>,
    mixer: st::MIXER,
}

impl Body for Planner {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.corner.set(cx, Byte(5))?;
        self.amount.set(cx, Word(0x0102))?;
        let grid = &mut self.mixer.input.GRID;
        if let Some(field) = grid.get_mut(2).and_then(|row| row.get_mut(1)) {
            *field = Byte(9);
        }
        self.mixer.input.ORDER.NAME = Str::from_text(\"Oat\");
        self.mixer.call(cx)
    }
}

/// Gives the recipe it is given a name and the amount 16#0203.
#[trust_function(name = \"PRESCRIBE\")]
#[budget(\"1us\")]
pub fn prescribe(_cx: &mut Cx, recipe: InOut<'_, st::RECIPE>) -> Result<bool, Fault> {
    let mut prescribed = recipe.get();
    prescribed.NAME = Str::from_text(\"Rye\");
    prescribed.AMOUNT = Word(0x0203);
    recipe.set(prescribed);
    Ok(true)
}
";

/// Runs one scan of a program with the variables `variables` and the statements `body`, and has `check` look
/// at what it left and how it ended; nothing with a toolchain that builds no crate.
fn one_scan(
    variables: &str,
    body: &str,
    check: impl FnOnce(&NativeProgram<'_, HostCode>, Result<(), RuntimeError>),
) {
    let root = custom_project(
        "rust-pous-shared-addresses",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", CRATE),
        ],
        &format!(
            "FUNCTION_BLOCK LAMP
VAR_INPUT
    LIT AT %QX0.3 : BOOL;
END_VAR
VAR
    CALLS : INT;
END_VAR
CALLS := CALLS + 1;
END_FUNCTION_BLOCK

TYPE RECIPE : STRUCT
    NAME : STRING[8];
    AMOUNT AT %QW4 : WORD;
END_STRUCT; END_TYPE

FUNCTION_BLOCK MIXER
VAR_INPUT
    GRID AT %QB8 : ARRAY[1..2, 0..1] OF BYTE;
    ORDER : RECIPE;
END_VAR
VAR
    MIXED : STRING[8];
END_VAR
MIXED := ORDER.NAME;
END_FUNCTION_BLOCK

PROGRAM Line
VAR
    Status AT %QW0 : WORD;
    Fault AT %QX0.3 : BOOL;
    Seen : WORD;
{variables}
END_VAR
{body}
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
"
        ),
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3): the scan at 0 ms is its activation.
    let ended = program.scan(Duration::ZERO, &mut NoHooks).map(|_| ());
    check(&program, ended);
}

/// SETTER writes 16#0009, bits 0 and 3, and reads the bit TRUE through its other reference within the same body;
/// FALSE there leaves 16#0001 in the word. Catches a `Ref` whose writes the other variable takes only when the
/// block has returned, or never.
#[test]
fn a_write_through_a_reference_is_shared_at_once() {
    one_scan(
        "Block : SETTER; SeenFault : BOOL;",
        "Block(status := Status, fault := Fault); SeenFault := Block.seen; Seen := Status;",
        |program, ended| {
            assert_eq!(ended, Ok(()));
            assert_eq!(program.value("MAIN.SEENFAULT"), Some(Value::Bool(true)));
            assert_eq!(program.value("MAIN.SEEN"), Some(Value::Word(0x0001)));
        },
    );
}

/// RAISE writes 16#0009 through its in-out: the next statement reads the bit TRUE. The call that ends with a
/// fault has written it all the same, so the bit is TRUE after the scan. Catches an in-out's write that
/// nobody shares, and a fault that leaves the word and its bit apart.
#[test]
fn a_write_through_an_in_out_is_shared_when_its_call_has_ended() {
    let fault = RuntimeError::RustFault {
        number: 7,
        first: 0,
        second: 0,
    };
    for (fail, expected, seen) in [("FALSE", Ok(()), true), ("TRUE", Err(fault), false)] {
        one_scan(
            "Raised : BOOL; SeenFault : BOOL;",
            &format!("Raised := RAISE(status := Status, fail := {fail}); SeenFault := Fault;"),
            |program, ended| {
                assert_eq!(ended, expected);
                assert_eq!(program.value("MAIN.STATUS"), Some(Value::Word(0x0009)));
                assert_eq!(program.value("MAIN.FAULT"), Some(Value::Bool(true)));
                assert_eq!(program.value("MAIN.SEENFAULT"), Some(Value::Bool(seen)));
            },
        );
    }
}

/// DESK's lamp takes its input TRUE at its call, so the word reads 16#0008 in the next line of Rust. Told to
/// write the word through its reference, DESK never touches the lamp's input, which it copied as FALSE when it
/// was called: the word stays 16#0008 and the lamp's input reads TRUE. Catches a held block's input that
/// no other variable takes, and one that goes back, older than what was written meanwhile.
#[test]
fn a_held_blocks_input_at_an_address_is_shared_both_ways() {
    for (direct, told) in [("FALSE", 0x0008), ("TRUE", 0)] {
        one_scan(
            "Block : DESK; Told : WORD;",
            &format!(
                "Block(status := Status, direct := {direct}); Told := Block.seen; Seen := Status;"
            ),
            |program, ended| {
                assert_eq!(ended, Ok(()), "direct {direct}");
                assert_eq!(program.value("MAIN.TOLD"), Some(Value::Word(told)));
                assert_eq!(program.value("MAIN.SEEN"), Some(Value::Word(0x0008)));
                let lit = program.value("MAIN.BLOCK.LAMP.LIT");
                assert_eq!(lit, Some(Value::Bool(true)), "direct {direct}");
            },
        );
    }
}

/// The mixer's grid lies at `%QB8` to `%QB11`, row by row, and its order's amount at `%QW4`. PLANNER changes
/// the grid's last field and the order's name alone: `Edge` at `%QB11` reads 9, and what its references wrote
/// meanwhile stays, 5 in the first field and 16#0102 in the amount. Catches an array of two dimensions that is
/// written as one of a single one, and a structure with a text that goes back whole, older than what was written
/// at its component's address.
#[test]
fn a_held_blocks_arrays_and_structures_give_back_only_what_changed() {
    one_scan(
        "Block : PLANNER; Corner AT %QB8 : BYTE; Edge AT %QB11 : BYTE; Amount AT %QW4 : WORD;",
        "Block(corner := Corner, amount := Amount);",
        |program, ended| {
            assert_eq!(ended, Ok(()));
            assert_eq!(program.value("MAIN.EDGE"), Some(Value::Byte(9)));
            assert_eq!(program.value("MAIN.CORNER"), Some(Value::Byte(5)));
            assert_eq!(program.value("MAIN.AMOUNT"), Some(Value::Word(0x0102)));
            let ordered = program.value("MAIN.BLOCK.MIXER.ORDER.AMOUNT");
            assert_eq!(ordered, Some(Value::Word(0x0102)));
            let mixed = program.value("MAIN.BLOCK.MIXER.MIXED");
            assert_eq!(mixed, Some(Value::String("Oat".into())));
        },
    );
}

/// PRESCRIBE writes a whole recipe through its in-out, a text among its components: the next statement reads
/// the amount 16#0203 at `%QW4`. Catches an in-out that nobody shares because it holds more than numbers.
#[test]
fn a_structure_written_through_an_in_out_is_shared() {
    one_scan(
        "Order : RECIPE; Amount AT %QW4 : WORD; Done : BOOL;",
        "Done := PRESCRIBE(recipe := Order); Seen := Amount;",
        |program, ended| {
            assert_eq!(ended, Ok(()));
            assert_eq!(program.value("MAIN.SEEN"), Some(Value::Word(0x0203)));
            let name = program.value("MAIN.ORDER.NAME");
            assert_eq!(name, Some(Value::String("Rye".into())));
        },
    );
}

/// A program that writes its byte in its first run and its bit in its second.
const PANEL: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_program(name = \"PANEL\")]
#[budget(\"2us\")]
pub struct Panel {
    #[output]
    pub alarm: bool,
    #[output]
    pub lamps: Byte,
    #[output]
    pub seen: Byte,
    runs: u8,
}

impl Body for Panel {
    fn body(&mut self, _cx: &mut Cx) -> Result<(), Fault> {
        self.seen = self.lamps;
        match self.runs {
            0 => self.lamps = Byte(1),
            1 => self.alarm = true,
            _ => {}
        }
        self.runs = self.runs.saturating_add(1);
        Ok(())
    }
}
";

/// PANEL's `lamps` lie at `%QB0` and its `alarm` at `%QX0.3`. The second run switches the alarm on beside the
/// lamp 16#01 of the first: 16#09, which the third run finds in its byte. Catches a body whose untouched copy
/// of the byte, 16#01, goes back after the bit and switches it off.
#[test]
fn a_rust_program_gives_back_only_what_it_changed() {
    let root = custom_project(
        "rust-programs-shared-addresses",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", PANEL)],
        "CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P WITH Fast : PANEL(alarm => %QX0.3, lamps => %QB0);
END_RESOURCE
END_CONFIGURATION
",
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    for time in [0, 10, 20] {
        program
            .scan(Duration::from_millis(time), &mut NoHooks)
            .expect("the scan runs");
    }
    assert_eq!(program.value("P.LAMPS"), Some(Value::Byte(0x09)));
    assert_eq!(program.value("P.ALARM"), Some(Value::Bool(true)));
    assert_eq!(program.value("P.SEEN"), Some(Value::Byte(0x09)));
}

/// The library's counter lies at `%MD0` and the program's `Low` at `%MW0`. The exchange before the program's
/// tasks (NX-26) sees `Active` FALSE in cycle 1 and TRUE in cycles 2 and 3, so in cycle 3 the program reads 2.
/// Catches what a library's code gives its block, seen by no other variable at the address.
#[test]
fn what_a_librarys_code_writes_is_shared() {
    let root = pulse::project(
        "library-shared-addresses",
        1,
        "PROGRAM Main
VAR
    Block : Pulse.Counter;
    Low AT %MW0 : UINT;
    Seen : UINT;
END_VAR
Seen := Low;
Block(Active := TRUE);
END_PROGRAM

CONFIGURATION Plant
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Main;
END_RESOURCE
VAR_CONFIG
    Line.Block.Count AT %MD0 : UDINT;
END_VAR
END_CONFIGURATION
",
    );
    let declarations = root.with_file_name("pulse").join("src/pulse.st");
    let plain = std::fs::read_to_string(&declarations).expect("the library's declarations");
    let placed = plain.replace("    Count : UDINT;", "    Count AT %M* : UDINT;");
    assert_ne!(placed, plain);
    std::fs::write(&declarations, placed).expect("the library's declarations");
    let host = Target::this_cpu().expect("a computer target");
    let Some(built) = library_code_support::build(&root, host) else {
        return;
    };
    let built = built.unwrap_or_else(|error| panic!("the project builds: {error}"));
    let mut runtime = CompiledRuntime::load(built.image, "RESOURCE").expect("the image loads");
    runtime.restart(RestartMode::Cold).expect("the cold start");
    for time in [0, 10, 20] {
        runtime.set_current_time(Duration::from_millis(time));
        runtime.execute_cycle().expect("the cycle runs");
    }
    assert_eq!(runtime.read_variable("Line.Seen"), Ok(Value::UInt(2)));
}
