//! Variables at overlapping addresses hold one value in the bits that they share (specification 03
//! §5, "Variables at Overlapping Addresses"; specification 44 §7.7). Every expected value is worked
//! out by hand from the addresses: an image lies in little-endian order, so `%QX0.3` is bit 3 of
//! `%QW0`, and `%MB1` the upper byte of `%MW0`.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_hir::Dialect;
use trust_runtime::harness::{CompileSession, SourceFile, TestHarness};
use trust_runtime::io::IoAddress;
use trust_runtime::native::{build, load, Device, NoHooks, Options, Target, Toolchain};
use trust_runtime::value::{Duration, Value};
use trust_runtime::RestartMode;

/// The program of `source` under the language rules `dialect`, before its first scan.
fn built(source: &str, dialect: Dialect) -> TestHarness {
    TestHarness::from_session(CompileSession::from_source(source).with_language_profile(dialect))
        .unwrap_or_else(|error| panic!("must build: {error}\n{source}"))
}

/// Runs one scan, which must end without a fault.
fn scan(harness: &mut TestHarness) {
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
}

/// One scan of the program `Main` with the variables `variables` and the statements `body`, after
/// the declarations `before`.
fn after_one_scan(before: &str, variables: &str, body: &str, dialect: Dialect) -> TestHarness {
    let source =
        format!("{before}\nPROGRAM Main\nVAR\n{variables}\nEND_VAR\n{body}\nEND_PROGRAM\n");
    let mut harness = built(&source, dialect);
    scan(&mut harness);
    harness
}

/// The value of the output or the marker at `address`.
fn at(harness: &TestHarness, address: &str) -> Value {
    harness
        .get_direct_output(address)
        .unwrap_or_else(|error| panic!("{address}: {error}"))
}

/// `Status` takes 16#0009, bits 0 and 3, so `Fault` reads TRUE in the next statement. FALSE in
/// `Fault` clears bit 3 alone: `Status` reads 16#0001, and the output image carries it. The order of the
/// declarations changes nothing. Catches storage of its own for each of them (`Seen` FALSE, `Cleared` 16#0009),
/// and an output that shows the one declared last.
#[test]
fn a_word_and_its_bit_hold_one_value_from_the_next_statement_on() {
    let word = "Status AT %QW0 : WORD;";
    let bit = "Fault AT %QX0.3 : BOOL;";
    for declarations in [[word, bit], [bit, word]] {
        let harness = after_one_scan(
            "",
            &format!("{} Seen : BOOL; Cleared : WORD;", declarations.concat()),
            "Status := 16#0009; Seen := Fault; Fault := FALSE; Cleared := Status;",
            Dialect::Iec,
        );
        harness.assert_eq("Seen", Value::Bool(true));
        harness.assert_eq("Cleared", Value::Word(0x0001));
        harness.assert_eq("Status", Value::Word(0x0001));
        assert_eq!(at(&harness, "%QW0"), Value::Word(0x0001));
    }
}

/// Two programs of one task with a variable each at `%MW4`. Scan 1: `First` sees 0 and adds 10, `Second` sees
/// 10 and adds 1. Scan 2: `First` sees 11 and makes 21, `Second` sees 21 and makes 22. Catches a program
/// that sees the other one's write a scan late, or never: the marker's image would hold 2.
#[test]
fn two_programs_share_a_marker_within_the_scan() {
    let mut harness = built(
        "PROGRAM First
VAR
    Count AT %MW4 : INT;
    Seen : INT;
END_VAR
Seen := Count;
Count := Count + 10;
END_PROGRAM

PROGRAM Second
VAR
    Count AT %MW4 : INT;
    Seen : INT;
END_VAR
Seen := Count;
Count := Count + 1;
END_PROGRAM

CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM A WITH Fast : First;
    PROGRAM B WITH Fast : Second;
END_RESOURCE
END_CONFIGURATION
",
        Dialect::Iec,
    );
    for expected in [[0, 10, 11], [11, 21, 22]] {
        harness.advance_time(Duration::from_millis(10));
        scan(&mut harness);
        let runtime = harness.runtime();
        let read = |path: &str| runtime.read_variable(path).expect("the variable reads");
        assert_eq!(
            [read("A.Seen"), read("B.Seen"), read("A.Count")],
            expected.map(Value::Int)
        );
        assert_eq!(read("B.Count"), read("A.Count"));
        assert_eq!(
            at(&harness, "%MW4"),
            Value::Word(expected[2].cast_unsigned())
        );
    }
}

/// `VAR_CONFIG` puts the output `Run` of each drive on a bit of `%QB1`, where the program has a byte. Both
/// blocks set theirs: 2#11. The byte 16#01 then takes the right one's away. Catches a member of an
/// instance that no write shares, and a member that takes no part of another variable's write.
#[test]
fn a_function_blocks_member_shares_with_the_programs_byte() {
    let mut harness = built(
        "FUNCTION_BLOCK Drive
VAR_INPUT
    Wanted : BOOL;
END_VAR
VAR_OUTPUT
    Run AT %Q* : BOOL;
END_VAR
Run := Wanted;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Left : Drive;
    Right : Drive;
    Outputs AT %QB1 : BYTE;
    Both : BYTE;
    LeftRuns : BOOL;
    RightRuns : BOOL;
END_VAR
Left(Wanted := TRUE);
Right(Wanted := TRUE);
Both := Outputs;
Outputs := 16#01;
LeftRuns := Left.Run;
RightRuns := Right.Run;
END_PROGRAM

CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM M WITH Fast : Main;
END_RESOURCE
VAR_CONFIG
    M.Left.Run AT %QX1.0 : BOOL;
    M.Right.Run AT %QX1.1 : BOOL;
END_VAR
END_CONFIGURATION
",
        Dialect::Iec,
    );
    harness.advance_time(Duration::from_millis(10));
    scan(&mut harness);
    harness.assert_eq("Both", Value::Byte(0b11));
    harness.assert_eq("LeftRuns", Value::Bool(true));
    harness.assert_eq("RightRuns", Value::Bool(false));
    assert_eq!(at(&harness, "%QB1"), Value::Byte(0b01));
}

/// Writes that do not name the variable: a `VAR_IN_OUT` of a function (bit 3) and of a block (bit 4),
/// each read back through the other variable in the callee's next statement, and a reference (16#0021).
/// Catches a share after the call alone and one that only a write by name makes.
#[test]
fn a_write_through_an_in_out_or_a_reference_is_shared_at_once() {
    let harness = after_one_scan(
        "FUNCTION SetThird : BYTE
VAR_IN_OUT
    Target : WORD;
END_VAR
Target := Target OR 16#0008;
SetThird := %MB0;
END_FUNCTION

FUNCTION_BLOCK SetFourth
VAR_IN_OUT
    Target : WORD;
END_VAR
VAR_OUTPUT
    Low : BYTE;
END_VAR
Target := Target OR 16#0010;
Low := %MB0;
END_FUNCTION_BLOCK
",
        "Status AT %MW0 : WORD; Fourth : SetFourth; Name : REF_TO WORD;
ByFunction : BYTE; ByBlock : BYTE; ByReference : BYTE;",
        "ByFunction := SetThird(Target := Status);
Fourth(Target := Status, Low => ByBlock);
Name := REF(Status);
Name^ := 16#0021;
ByReference := %MB0;",
        Dialect::Iec,
    );
    harness.assert_eq("ByFunction", Value::Byte(0x08));
    harness.assert_eq("ByBlock", Value::Byte(0x18));
    harness.assert_eq("ByReference", Value::Byte(0x21));
    assert_eq!(at(&harness, "%MW0"), Value::Word(0x0021));
}

/// The CODESYS ways to a variable: a pointer to one byte of `Status` writes 16#80 over its upper byte,
/// which is `High` (`%MB1`); a method writes its instance's member through `THIS`. Catches a pointer's write of a
/// part that shares nothing, or the whole variable's bytes from before it.
#[test]
fn a_write_through_a_pointer_or_this_is_shared_at_once() {
    let harness = after_one_scan(
        "FUNCTION_BLOCK Lamp
VAR
    Lit AT %MX4.2 : BOOL;
END_VAR
METHOD Light
THIS^.Lit := TRUE;
END_METHOD
END_FUNCTION_BLOCK
",
        "Status AT %MW0 : WORD; High AT %MB1 : BYTE; Lamps AT %MB4 : BYTE; Point : POINTER TO BYTE;
Signal : Lamp; ByPointer : BYTE; ByThis : BYTE;",
        "Status := 16#0102;
Point := ADR(Status);
Point[1] := 16#80;
ByPointer := High;
Signal.Light();
ByThis := Lamps;",
        Dialect::Codesys,
    );
    harness.assert_eq("ByPointer", Value::Byte(0x80));
    harness.assert_eq("Status", Value::Word(0x8002));
    harness.assert_eq("ByThis", Value::Byte(0b100));
}

/// Statements that write more than one elementary value, or less: a whole array (`Second` is its element
/// 1), a structure's copy (`Level` is its second member, at the third byte), a member of a `STRUCT OVERLAP`, and a bit of a word.
/// Catches a copy or a partial write without its step.
#[test]
fn copies_and_partial_writes_are_shared() {
    let harness = after_one_scan(
        "TYPE
Station : STRUCT
    Ready : BOOL;
    Level : INT;
END_STRUCT;
Halves : STRUCT OVERLAP
    Whole AT %B0 : DWORD;
    Part AT %B0 : ARRAY[0..1] OF WORD;
END_STRUCT;
END_TYPE
",
        "Block AT %MW10 : ARRAY[0..1] OF WORD; Second AT %MW12 : WORD;
Source : ARRAY[0..1] OF WORD := [16#0001, 16#0002];
Line AT %MB20 : Station; Copied AT %MB20 : BYTE; Model : Station := (Ready := TRUE, Level := 7);
Overlay AT %MD30 : Halves; Upper AT %MW32 : WORD;
Status AT %MW40 : WORD; Third AT %MX40.3 : BOOL;
ByArray : WORD; ByStructure : BYTE; ByOverlay : WORD; ByBit : BOOL; ByElement : WORD;",
        "Block := Source;
ByArray := Second;
Line := Model;
ByStructure := Copied;
Overlay.Whole := 16#00050004;
ByOverlay := Upper;
Status.%X3 := TRUE;
ByBit := Third;
Second := 16#0009;
ByElement := Block[1];",
        Dialect::Iec,
    );
    harness.assert_eq("ByArray", Value::Word(2));
    harness.assert_eq("ByStructure", Value::Byte(1));
    harness.assert_eq("ByOverlay", Value::Word(5));
    harness.assert_eq("ByBit", Value::Bool(true));
    harness.assert_eq("ByElement", Value::Word(9));
}

/// `Level` of every `Station` lies at `%MW0`, beside a timer, whose instance no copy moves: by the program's
/// variable (5), by an element (6), by a function's in-out (7) and by a block's variable (8), each write is read
/// in the byte there by the next statement, and the byte's 9 by all of them. Catches a structure that is judged by the
/// instance that it holds, whose own components no write shares.
#[test]
fn a_component_at_an_address_is_shared_beside_an_instance() {
    let harness = after_one_scan(
        "TYPE Station : STRUCT
    Level AT %MW0 : INT;
    Delay : TON;
END_STRUCT; END_TYPE

FUNCTION Fill : BYTE
VAR_IN_OUT
    Target : Station;
END_VAR
Target.Level := 7;
Fill := %MB0;
END_FUNCTION

FUNCTION_BLOCK Cellar
VAR
    Own : Station;
END_VAR
VAR_OUTPUT
    Low : BYTE;
END_VAR
Own.Level := 8;
Low := %MB0;
END_FUNCTION_BLOCK
",
        "One : Station; Many : ARRAY[0..1] OF Station; Block : Cellar;
ByVariable : BYTE; ByElement : BYTE; ByInOut : BYTE; ByBlock : BYTE; Sum : INT;",
        "One.Level := 5;
ByVariable := %MB0;
Many[1].Level := 6;
ByElement := %MB0;
ByInOut := Fill(Target := One);
Block(Low => ByBlock);
%MB0 := 9;
Sum := One.Level + Many[0].Level + Many[1].Level;",
        Dialect::Iec,
    );
    harness.assert_eq("ByVariable", Value::Byte(5));
    harness.assert_eq("ByElement", Value::Byte(6));
    harness.assert_eq("ByInOut", Value::Byte(7));
    harness.assert_eq("ByBlock", Value::Byte(8));
    harness.assert_eq("Sum", Value::Int(27));
    harness.assert_eq("Block.Own.Level", Value::Int(9));
}

/// A `FOR` loop's control variable at `%MW0`, in a release image, which keeps a control variable in a
/// register where nothing else can write it. The byte `%MB0` follows it: 1 + 2 + 3 = 6. A byte that the
/// body writes moves the loop on: 10 there makes the next value 11, past 5, so the second loop makes one
/// pass. Catches a control variable whose passes no other variable sees, and one that keeps its own count.
#[test]
fn a_loops_control_variable_is_shared_at_each_pass() {
    let source = "PROGRAM Main
VAR
    Index AT %MW0 : INT;
    Low AT %MB0 : USINT;
    Sum : INT;
    Passes : INT;
END_VAR
FOR Index := 1 TO 3 DO
    Sum := Sum + USINT_TO_INT(Low);
END_FOR;
FOR Index := 1 TO 5 DO
    Passes := Passes + 1;
    Low := 10;
END_FOR;
END_PROGRAM

CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM M WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let target = Target::this_cpu().expect("a computer target");
    let work = trust_test_support::unique_temp_path("trust-shared-addresses");
    let built = build(
        &[SourceFile::with_path("src/main.st", source)],
        &Options {
            target,
            hooks: false,
        },
        &toolchain,
        &work,
    )
    .expect("the program compiles");
    let device = Device {
        target,
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 1_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("M.SUM"), Some(Value::Int(6)));
    assert_eq!(program.value("M.PASSES"), Some(Value::Int(1)));
}

/// The outputs of a call are copied one after the other in the order of the block's declarations: `Word`
/// 16#0008 sets `Fault`, then `Bit` FALSE clears it, so both end at 0. A function's result is
/// shared as any store. Catches the copies made together and shared once, in which one of the two values stays
/// apart from the other.
#[test]
fn the_outputs_of_a_call_are_shared_one_after_the_other() {
    let harness = after_one_scan(
        "FUNCTION_BLOCK Pair
VAR_OUTPUT
    Whole : WORD;
    Single : BOOL;
END_VAR
Whole := 16#0008;
Single := FALSE;
END_FUNCTION_BLOCK

FUNCTION Nine : WORD
Nine := 16#0009;
END_FUNCTION
",
        "Status AT %MW0 : WORD; Fault AT %MX0.3 : BOOL; Both : Pair;
AfterCall : WORD; FaultAfterCall : BOOL; ByResult : BOOL;",
        "Both(Whole => Status, Single => Fault);
AfterCall := Status;
FaultAfterCall := Fault;
Status := Nine();
ByResult := Fault;",
        Dialect::Iec,
    );
    harness.assert_eq("AfterCall", Value::Word(0));
    harness.assert_eq("FaultAfterCall", Value::Bool(false));
    harness.assert_eq("ByResult", Value::Bool(true));
}

/// Every output of a call is taken before the first variable is written (specification 10 §7.5, step 6), also one
/// at the address of a variable that is written before it: `Copy` takes the 1 and the 2 that the block gave
/// `Values`, and then `First` leaves 16#77 in `Low` and in the first byte of `Values`. Catches an output that is
/// copied from its place after a write at its address: `Copy` would begin with 16#77.
#[test]
fn an_output_at_an_address_is_taken_before_a_variable_there_is_written() {
    let harness = after_one_scan(
        "FUNCTION_BLOCK Pair
VAR_OUTPUT
    First : BYTE;
    Values AT %MB0 : ARRAY[0..1] OF BYTE;
END_VAR
First := 16#77;
Values[0] := 1;
Values[1] := 2;
END_FUNCTION_BLOCK
",
        "Low AT %MB0 : BYTE; Both : Pair; Copy : ARRAY[0..1] OF BYTE; Left : BYTE;",
        "Both(First => Low, Values => Copy);
Left := Both.Values[0];",
        Dialect::Iec,
    );
    harness.assert_eq("Copy[0]", Value::Byte(1));
    harness.assert_eq("Copy[1]", Value::Byte(2));
    harness.assert_eq("Low", Value::Byte(0x77));
    harness.assert_eq("Left", Value::Byte(0x77));
}

/// Specification 11, "Directly represented variables at restart", for the start alone. A declared initial value
/// counts over the default of a variable without one, whichever is declared last (`Bare`); of two declared ones
/// the later counts in the bits that they share: 16#07 over the lower byte of 16#0102 (`Early`), and 16#0102 over
/// all of the byte declared before it (`Late`). A type's declared initial value is a declared one (`Typed`), and
/// an element that the list leaves out has none (`Listed`). Catches a zero that wipes a declared value, the
/// first of two that wins, and a list that counts for the elements after its end.
#[test]
fn a_start_gives_one_value_by_the_order_of_the_declarations() {
    let harness = after_one_scan(
        "TYPE Seven : INT := 7; Choice : UNION Count : WORD := 16#0108; END_UNION; END_TYPE",
        "BareByte AT %MB0 : BYTE := 16#05; Bare AT %MW0 : WORD;
Early AT %MW2 : WORD := 16#0102; EarlyByte AT %MB2 : BYTE := 16#07;
LateByte AT %MB4 : BYTE := 16#07; Late AT %MW4 : WORD := 16#0102;
Typed AT %MW6 : Seven; TypedByte AT %MB6 : BYTE;
Third AT %MB12 : BYTE := 16#09; Listed AT %MB10 : ARRAY[0..2] OF BYTE := [1, 2];
Chosen AT %MW14 : Choice; ChosenByte AT %MB14 : BYTE;",
        "",
        Dialect::Iec,
    );
    harness.assert_eq("Bare", Value::Word(0x0005));
    harness.assert_eq("Early", Value::Word(0x0107));
    harness.assert_eq("LateByte", Value::Byte(0x02));
    harness.assert_eq("TypedByte", Value::Byte(7));
    harness.assert_eq("Listed[2]", Value::Byte(9));
    harness.assert_eq("Third", Value::Byte(9));
    harness.assert_eq("Chosen.Count", Value::Word(0x0108));
    harness.assert_eq("ChosenByte", Value::Byte(8));
}

/// A warm restart keeps the retained byte, which then counts over the word's declared initial value: 16#0101
/// with the lower byte 9 is 16#0109. A cold restart starts both as the first start did: the word is declared last, so the byte takes
/// its 1. Catches a retained value that an initial value overwrites, and a cold restart that keeps one.
#[test]
fn a_kept_value_counts_over_an_initial_one() {
    let mut harness = built(
        "PROGRAM Main
VAR RETAIN
    Kept AT %MB0 : BYTE := 16#03;
END_VAR
VAR
    Wide AT %MW0 : WORD := 16#0101;
    First : BOOL := TRUE;
END_VAR
IF First THEN
    Kept := 16#09;
END_IF;
First := FALSE;
END_PROGRAM
",
        Dialect::Iec,
    );
    harness.assert_eq("Kept", Value::Byte(1));
    scan(&mut harness);
    harness.assert_eq("Wide", Value::Word(0x0109));
    harness
        .restart(RestartMode::Warm)
        .expect("the warm restart");
    harness.assert_eq("Kept", Value::Byte(9));
    harness.assert_eq("Wide", Value::Word(0x0109));
    harness
        .restart(RestartMode::Cold)
        .expect("the cold restart");
    harness.assert_eq("Kept", Value::Byte(1));
    harness.assert_eq("Wide", Value::Word(0x0101));
}

/// A `noinit` variable returns after `FB_init` has run (specification 10 §4.8), so its 9 counts over the 5 that
/// `FB_init` wrote into the word, whose upper byte stays 16#02. Catches the kept value settled before
/// the start entry alone, which leaves the word with what `FB_init` wrote.
#[test]
fn a_noinit_value_counts_over_what_fb_init_wrote() {
    let mut harness = built(
        "FUNCTION_BLOCK Starter
VAR
    Wide AT %MW0 : WORD;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
Wide := 16#0205;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Begin : Starter;
    {attribute 'noinit'}
    Kept AT %MB0 : BYTE;
END_VAR
Kept := 16#09;
END_PROGRAM
",
        Dialect::Codesys,
    );
    harness.assert_eq("Kept", Value::Byte(5));
    scan(&mut harness);
    harness
        .restart(RestartMode::Warm)
        .expect("the warm restart");
    harness.assert_eq("Kept", Value::Byte(9));
    let wide = harness
        .runtime()
        .read_variable("Main.Begin.Wide")
        .expect("the member reads");
    assert_eq!(wide, Value::Word(0x0209));
}

/// CODESYS's order for an instance whose declaration gives a member its value (specification 10 §4.8): `Level` holds
/// its type's 3 while `FB_init` runs, and the declaration's 5 right after it. The byte at its address has each at
/// once: `FB_init` reads the 3 there, and the 5 replaces the 7 that it leaves. Catches the two writes around the
/// call that no other variable sees: `Seen` would be the 5 that the start begins with, and `Low` 7.
#[test]
fn the_values_that_a_declaration_gives_around_fb_init_are_shared() {
    let harness = after_one_scan(
        "FUNCTION_BLOCK Starter
VAR
    Level AT %MW0 : INT := 3;
    Seen : BYTE;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
Seen := %MB0;
Level := 7;
END_METHOD
END_FUNCTION_BLOCK
",
        "Begin : Starter := (Level := 5); Low AT %MB0 : BYTE;",
        "",
        Dialect::Codesys,
    );
    harness.assert_eq("Begin.Seen", Value::Byte(3));
    harness.assert_eq("Begin.Level", Value::Int(5));
    harness.assert_eq("Low", Value::Byte(5));
}

/// A static variable at an address, written by its own function (16#11), by a block's method (16#22) and by
/// the program's method (16#33): the byte at its lower half holds the value in the next statement. Catches a
/// static variable that keeps what it is given to itself, in each of the three places where the build binds
/// one: the byte would read 0.
#[test]
fn a_static_variable_is_shared_at_once() {
    let harness = after_one_scan(
        "FUNCTION OfFunction : BYTE
VAR_STAT
    Kept AT %MW0 : WORD;
END_VAR
Kept := 16#0011;
OfFunction := %MB0;
END_FUNCTION

FUNCTION_BLOCK Holder
METHOD PUBLIC OfBlock : BYTE
VAR_STAT
    Kept AT %MW2 : WORD;
END_VAR
Kept := 16#0022;
OfBlock := %MB2;
END_METHOD
END_FUNCTION_BLOCK
",
        "Held : Holder; First : BYTE; Second : BYTE; Third : BYTE;",
        "First := OfFunction();
Second := Held.OfBlock();
Third := OfProgram();
METHOD PRIVATE OfProgram : BYTE
VAR_STAT
    Kept AT %MW4 : WORD;
END_VAR
Kept := 16#0033;
OfProgram := %MB4;
END_METHOD",
        Dialect::Codesys,
    );
    harness.assert_eq("First", Value::Byte(0x11));
    harness.assert_eq("Second", Value::Byte(0x22));
    harness.assert_eq("Third", Value::Byte(0x33));
}

/// An online change carries the word, 16#0203, and adds a byte at its lower half with the initial value
/// 16#FF: the carried value counts, so the new byte is 3. Catches a new variable's initial value that
/// changes the running program's.
#[test]
fn an_online_changes_carried_value_counts_over_a_new_variables() {
    let source = |added: &str| {
        format!(
            "PROGRAM Main
VAR
    Wide AT %MW0 : WORD;
    First : BOOL := TRUE;
{added}END_VAR
IF First THEN
    Wide := 16#0203;
END_IF;
First := FALSE;
END_PROGRAM
"
        )
    };
    let mut harness = built(&source(""), Dialect::Iec);
    scan(&mut harness);
    harness
        .reload_source(&source("    Low AT %MB0 : BYTE := 16#FF;\n"))
        .expect("the online change");
    harness.assert_eq("Low", Value::Byte(3));
    scan(&mut harness);
    harness.assert_eq("Wide", Value::Word(0x0203));
    assert_eq!(at(&harness, "%MW0"), Value::Word(0x0203));
}

/// A `TIME` at an address is its whole milliseconds in a double word. 1500 there is T#1.5s; T#2s is 2000. A
/// `TIME` that the address cannot hold gives the double word nothing, so it keeps 2000. T#1ms500us is 1 there, and a byte
/// of the double word that is written as it was leaves the 500 us in place. Catches the variable's own nanoseconds taken for
/// the address's bytes, and a part of a millisecond lost through a write that changed nothing.
#[test]
fn a_time_shares_its_milliseconds() {
    let harness = after_one_scan(
        "",
        "Delay AT %MD0 : TIME; Raw AT %MD0 : UDINT; Low AT %MB0 : BYTE;
FromRaw : TIME; FromTime : UDINT; Refused : UDINT; Part : UDINT; Kept : TIME;",
        "Raw := 1500;
FromRaw := Delay;
Delay := T#2s;
FromTime := Raw;
Delay := T#-5s;
Refused := Raw;
Delay := T#1ms500us;
Part := Raw;
Low := 16#01;
Kept := Delay;",
        Dialect::Iec,
    );
    harness.assert_eq("FromRaw", Value::Time(Duration::from_millis(1500)));
    harness.assert_eq("FromTime", Value::UDInt(2000));
    harness.assert_eq("Refused", Value::UDInt(2000));
    harness.assert_eq("Part", Value::UDInt(1));
    harness.assert_eq("Kept", Value::Time(Duration::from_nanos(1_500_000)));
}

/// Two variables at one hierarchical address, and an address that the body names beside them. Catches a
/// hierarchical address whose variables share only at the scan's end.
#[test]
fn variables_at_one_hierarchical_address_hold_one_value() {
    let harness = after_one_scan(
        "",
        "First AT %QW2.5.7 : WORD; Second AT %QW2.5.7 : INT; Seen : INT; ByAddress : WORD;",
        "First := 16#0005;
Seen := Second;
%QW2.5.7 := 16#0006;
ByAddress := First;",
        Dialect::Iec,
    );
    harness.assert_eq("Seen", Value::Int(5));
    harness.assert_eq("ByAddress", Value::Word(6));
    assert_eq!(at(&harness, "%QW2.5.7"), Value::Word(6));
}

/// Writes from outside the program, between two scans: one by name at `Status`, one at an address that lies inside it.
/// Each is read in the other variables at once and by the next scan. Catches a tool's write that only
/// its own variable takes, which the next scan's sample would undo.
#[test]
fn a_write_from_outside_is_shared_at_once() {
    let mut harness = after_one_scan(
        "",
        "Status AT %MW0 : WORD; Fault AT %MX0.3 : BOOL; Seen : BOOL;",
        "Seen := Fault;",
        Dialect::Iec,
    );
    harness
        .runtime_mut()
        .write_variable("Main.Status", &Value::Word(0x0109))
        .expect("the write by name");
    harness.assert_eq("Fault", Value::Bool(true));
    scan(&mut harness);
    harness.assert_eq("Seen", Value::Bool(true));
    harness.assert_eq("Status", Value::Word(0x0109));
    let low = IoAddress::parse("%MB0").expect("an address");
    harness
        .runtime_mut()
        .write_io(&low, Value::Byte(0x01))
        .expect("the write at the address");
    harness.assert_eq("Status", Value::Word(0x0101));
    harness.assert_eq("Fault", Value::Bool(false));
    scan(&mut harness);
    harness.assert_eq("Seen", Value::Bool(false));
    assert_eq!(at(&harness, "%MW0"), Value::Word(0x0101));
}

/// An enumeration at an address passes through a number that it does not declare while two statements put its value
/// together, and holds the declared one at the end: `Low` 2 over 16#0100 is 16#0102, which no value has, then
/// `High` 0 makes 16#0002, `Green`. Catches a check that stops the program in between.
#[test]
fn an_enumeration_may_pass_through_a_number_that_it_does_not_declare() {
    let harness = after_one_scan(
        "TYPE Colour : UINT (Red := 16#0100, Green := 16#0002); END_TYPE",
        "Lamp AT %MW0 : Colour; Low AT %MB0 : BYTE; High AT %MB1 : BYTE; Between : WORD; IsGreen : BOOL;",
        "Lamp := Red;
Low := 16#02;
Between := %MW0;
High := 16#00;
IsGreen := Lamp = Green;",
        Dialect::Iec,
    );
    harness.assert_eq("Between", Value::Word(0x0102));
    harness.assert_eq("IsGreen", Value::Bool(true));
}
