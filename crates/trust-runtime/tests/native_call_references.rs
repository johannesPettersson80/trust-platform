//! References to a call's own variables (specification 44 §7.3): a `VAR_IN_OUT` of a function block
//! given a `VAR_TEMP` or a variable of a function or a method (IEC 61131-3 §6.6.1.4.1), `ADR`,
//! `REF=` and a `REFERENCE TO` input name such a variable while its call runs, and a dereference
//! after the call has ended is the fault `ReferenceLifetime`.
//!
//! Each program runs as a debug image and as a release image, which hold a call's variables
//! differently (specification 44 §13.2). The tests need the toolchain of specification 44 §4.6 at
//! `TRUST_TOOLCHAIN`.

use trust_hir::Dialect;
use trust_plc_abi::FaultCode;
use trust_runtime::harness::SourceFile;
use trust_runtime::native::{
    build_with_language, load, Build, Device, HostCode, NativeProgram, NoHooks, Options, Target,
    Toolchain,
};
use trust_runtime::value::{Duration, Value};

#[path = "native_call_references/codesys_forms.rs"]
mod codesys_forms;
#[path = "native_call_references/lifetime.rs"]
mod lifetime;

type Program = NativeProgram<'static, HostCode>;

/// `source` built for this computer under the rules of `dialect`: a debug image with `hooks`, a
/// release image without (specification 44 §13.2).
fn built(source: &str, name: &str, dialect: Dialect, hooks: bool) -> (Build, Device) {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let target = Target::this_cpu().expect("a computer target");
    let work = trust_test_support::unique_temp_path(&format!("trust-native-{name}-{hooks}"));
    let built = build_with_language(
        &[SourceFile::new(source)],
        &[],
        &Options { target, hooks },
        dialect,
        &toolchain,
        &work,
    )
    .unwrap_or_else(|error| panic!("{name} builds: {error}"));
    let _ = std::fs::remove_dir_all(&work);
    let device = Device {
        target,
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 10_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    };
    (built, device)
}

/// `source` built as [`built`] builds it, loaded and started.
fn started(source: &str, name: &str, dialect: Dialect, hooks: bool) -> Program {
    let (built, device) = built(source, name, dialect, hooks);
    let image: &'static [u8] = Box::leak(built.image.into_boxed_slice());
    let mut program = load(image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    program
}

/// Runs `check` on the debug image of `source` and on its release image, naming the image.
fn in_both_images(source: &str, name: &str, dialect: Dialect, check: impl Fn(&mut Program, &str)) {
    for (hooks, image) in [(true, "debug image"), (false, "release image")] {
        check(&mut started(source, name, dialect, hooks), image);
    }
}

/// One scan, which must not fault.
fn scan(program: &mut Program, image: &str) {
    program
        .scan(Duration::from_millis(10), &mut NoHooks)
        .unwrap_or_else(|error| panic!("{image}: the scan runs: {error}"));
}

/// The value of the `DINT` at `name`.
fn number(program: &Program, name: &str) -> i32 {
    match program.value(name) {
        Some(Value::DInt(value)) => value,
        other => panic!("{name} is {other:?}"),
    }
}

/// Checks the `DINT` variables of `program` against `expected`.
fn assert_numbers(program: &Program, image: &str, expected: &[(&str, i32)]) {
    for (name, value) in expected {
        assert_eq!(number(program, name), *value, "{image}: {name}");
    }
}

/// `Adder` adds to its in-out, which is given each kind of a call's own variable that IEC 61131-3
/// §6.6.1.4.1 lists: a method's and a function's `VAR`, output and result, an element and a member
/// of one, and a program's `VAR_TEMP`.
const IN_OUTS: &str = "
TYPE TwoNumbers : STRUCT
    first : DINT;
    second : DINT;
END_STRUCT
END_TYPE

FUNCTION_BLOCK Adder
VAR_IN_OUT
    sum : DINT;
END_VAR
VAR_INPUT
    amount : DINT;
END_VAR
sum := sum + amount;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Owner
VAR
    plus : Adder;
END_VAR
METHOD PUBLIC OfMethod : DINT
VAR_INPUT
    start : DINT;
END_VAR
VAR_OUTPUT
    out : DINT;
END_VAR
VAR
    own : DINT;
    list : ARRAY[1..3] OF DINT;
    pair : TwoNumbers;
END_VAR
own := start;
plus(sum := own, amount := 1);
list[2] := own;
plus(sum := list[2], amount := 2);
pair.second := list[2];
plus(sum := pair.second, amount := 3);
out := pair.second;
plus(sum := out, amount := 4);
OfMethod := own + list[2] + pair.second;
plus(sum := OfMethod, amount := 5);
END_METHOD
END_FUNCTION_BLOCK

FUNCTION OfFunction : DINT
VAR_IN_OUT
    plus : Adder;
END_VAR
VAR_OUTPUT
    out : DINT;
END_VAR
VAR
    own : DINT := 7;
END_VAR
plus(sum := own, amount := 1);
out := own;
plus(sum := out, amount := 2);
OfFunction := out;
plus(sum := OfFunction, amount := 3);
END_FUNCTION

PROGRAM Main
VAR
    owner : Owner;
    plus : Adder;
    method_out : DINT;
    method_result : DINT;
    function_out : DINT;
    function_result : DINT;
    temp_result : DINT;
    scans : DINT;
END_VAR
VAR_TEMP
    temp : DINT;
END_VAR
method_result := owner.OfMethod(start := 10, out => method_out);
function_result := OfFunction(plus := plus, out => function_out);
scans := scans + 1;
temp := scans * 100;
plus(sum := temp, amount := 7);
temp_result := temp;
END_PROGRAM
";

/// IEC 61131-3 §6.6.1.4.1 and specification 44 §7.3: the block's writes reach the variable that the
/// call gives it. In `OfMethod`, `own` is 10 + 1 = 11, `list[2]` 11 + 2 = 13, `pair.second` 13 + 3 =
/// 16, `out` 16 + 4 = 20 and the result 11 + 13 + 16 + 5 = 45; in `OfFunction`, `own` is 7 + 1 = 8,
/// `out` 8 + 2 = 10 and the result 10 + 3 = 13; in the second scan `temp` is 200 + 7 = 207. Catches
/// a scan that ends with `ReferenceLifetime` at the first such call, as every release to 0.47.1
/// did, a block that adds to a copy, and an output or a result that the caller gets as it was
/// before the block's call.
#[test]
fn a_blocks_in_out_is_the_callers_own_variable() {
    in_both_images(IN_OUTS, "call-in-outs", Dialect::Iec, |program, image| {
        scan(program, image);
        scan(program, image);
        assert_numbers(
            program,
            image,
            &[
                ("MAIN.METHOD_OUT", 20),
                ("MAIN.METHOD_RESULT", 45),
                ("MAIN.FUNCTION_OUT", 10),
                ("MAIN.FUNCTION_RESULT", 13),
                ("MAIN.TEMP_RESULT", 207),
            ],
        );
    });
}

/// `Put` writes through a pointer that `PassOn` passes on to it: the address of each kind of a
/// function's own variable, of an element and a member of one, and of a block's `VAR_TEMP`.
const ADDRESSES: &str = "
TYPE TwoNumbers : STRUCT
    first : DINT;
    second : DINT;
END_STRUCT
END_TYPE

FUNCTION Put : BOOL
VAR_INPUT
    place : POINTER TO DINT;
    value : DINT;
END_VAR
place^ := value;
Put := TRUE;
END_FUNCTION

FUNCTION PassOn : BOOL
VAR_INPUT
    place : POINTER TO DINT;
    value : DINT;
END_VAR
PassOn := Put(place := place, value := value);
END_FUNCTION

FUNCTION EachKind : DINT
VAR_INPUT
    given : DINT;
END_VAR
VAR_OUTPUT
    out : DINT;
END_VAR
VAR
    own : DINT;
    list : ARRAY[0..3] OF DINT;
    pair : TwoNumbers;
    done : BOOL;
END_VAR
done := PassOn(place := ADR(given), value := given + 1);
done := PassOn(place := ADR(own), value := given * 10);
done := PassOn(place := ADR(list[2]), value := own + 1);
done := PassOn(place := ADR(pair.second), value := list[2] + 1);
done := PassOn(place := ADR(out), value := pair.second + 1);
EachKind := 0;
done := PassOn(place := ADR(EachKind), value := given + own + list[2] + pair.second);
END_FUNCTION

FUNCTION_BLOCK InBody
VAR_OUTPUT
    seen : DINT;
END_VAR
VAR_TEMP
    temp : DINT;
    done : BOOL;
END_VAR
temp := 5;
done := PassOn(place := ADR(temp), value := temp * 3);
seen := temp;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    block : InBody;
    out : DINT;
    result : DINT;
    seen : DINT;
END_VAR
result := EachKind(given := 1, out => out);
block();
seen := block.seen;
END_PROGRAM
";

/// Specification 02 §4.4 and 44 §7.3: the address of a call's own variable holds in every call it
/// makes, here two deep. `given` is 1 + 1 = 2, `own` 2 x 10 = 20, `list[2]` 21, `pair.second` 22,
/// `out` 23 and the result 2 + 20 + 21 + 22 = 65; the block's `temp` is 5 x 3 = 15. Catches an
/// address looked for in the innermost call alone, a write that reaches another variable of the
/// call than the one named, and an output or a result written after the caller took it.
#[test]
fn the_address_of_each_own_variable_holds_in_the_calls_the_call_makes() {
    in_both_images(
        ADDRESSES,
        "call-addresses",
        Dialect::Iec,
        |program, image| {
            scan(program, image);
            assert_numbers(
                program,
                image,
                &[("MAIN.OUT", 23), ("MAIN.RESULT", 65), ("MAIN.SEEN", 15)],
            );
        },
    );
}

/// Functions that return the address of what their caller gave them by reference, which the caller
/// uses after they have returned.
const CALLERS_VARIABLES: &str = "
FUNCTION_BLOCK Holder
VAR_OUTPUT
    count : DINT := 3;
END_VAR
END_FUNCTION_BLOCK

FUNCTION AddressOf : POINTER TO DINT
VAR_IN_OUT
    given : DINT;
END_VAR
AddressOf := ADR(given);
END_FUNCTION

FUNCTION AddressOfFirst : POINTER TO DINT
VAR_IN_OUT
    given : ARRAY[*] OF DINT;
END_VAR
AddressOfFirst := ADR(given[1]);
END_FUNCTION

FUNCTION AddressOfCount : POINTER TO DINT
VAR_INPUT
    given : Holder;
END_VAR
AddressOfCount := ADR(given.count);
END_FUNCTION

FUNCTION Caller : DINT
VAR
    own : DINT := 4;
    list : ARRAY[1..3] OF DINT := [10, 20, 30];
    held : Holder;
    place : POINTER TO DINT;
END_VAR
place := AddressOf(given := own);
place^ := place^ + 1;
place := AddressOfFirst(given := list);
place[1] := place[1] + own;
place := AddressOfCount(given := held);
Caller := own + list[2] + place^;
END_FUNCTION

PROGRAM Main
VAR
    result : DINT;
END_VAR
result := Caller();
END_PROGRAM
";

/// Specification 44 §7.3: what a call gets by reference stays the caller's variable, so its address
/// holds when the call has returned: `own` is 4 + 1 = 5, `list[2]` 20 + 5 = 25 and the instance's
/// `count` 3, together 33. Catches an in-out, an array of variable length or an instance that the
/// called function takes for a variable of its own, whose address would be the fault
/// `ReferenceLifetime` after its return.
#[test]
fn what_a_call_gets_by_reference_stays_the_callers_variable() {
    in_both_images(
        CALLERS_VARIABLES,
        "callers-variables",
        Dialect::Iec,
        |program, image| {
            scan(program, image);
            assert_numbers(program, image, &[("MAIN.RESULT", 33)]);
        },
    );
}

/// `Down` calls itself three deep. Each call writes its digit through the address that the first
/// caller gave, and adds its own variable to that of the call before it.
const RECURSION: &str = "
FUNCTION Down : DINT
VAR_INPUT
    n : DINT;
    digits : POINTER TO DINT;
    up : POINTER TO DINT;
END_VAR
VAR
    own : DINT;
    below : DINT;
END_VAR
own := n;
digits^ := digits^ * 10 + n;
IF n > 1 THEN
    below := Down(n := n - 1, digits := digits, up := ADR(own));
END_IF;
up^ := up^ + own;
Down := own;
END_FUNCTION

FUNCTION Begin : DINT
VAR
    digits : DINT;
    sum : DINT;
    below : DINT;
END_VAR
below := Down(n := 3, digits := ADR(digits), up := ADR(sum));
Begin := digits * 100 + sum;
END_FUNCTION

PROGRAM Main
VAR
    result : DINT;
END_VAR
result := Begin();
END_PROGRAM
";

/// Specification 44 §7.3: each call has variables of its own, also when a function calls itself. The
/// calls write the digits 3, 2 and 1, so 321; the third adds its 1 to the second's 2, the second
/// its 3 to the first's 3, and the first its 6 to `sum`, so 321 x 100 + 6 = 32106. Catches an
/// address looked for in the innermost calls only, and two calls of one function whose variables
/// have the same numbers.
#[test]
fn each_call_of_a_recursion_has_variables_of_its_own() {
    in_both_images(
        RECURSION,
        "call-recursion",
        Dialect::Iec,
        |program, image| {
            scan(program, image);
            assert_numbers(program, image, &[("MAIN.RESULT", 32_106)]);
        },
    );
}

/// A function's own instance, whose methods take the address of its variable.
const INSTANCE: &str = "
FUNCTION_BLOCK Holder
VAR
    count : DINT := 3;
END_VAR
METHOD PUBLIC Where : POINTER TO DINT
Where := ADR(count);
END_METHOD
METHOD PUBLIC Bump
VAR
    place : POINTER TO DINT;
END_VAR
place := Where();
place^ := place^ + 1;
END_METHOD
METHOD PUBLIC Read : DINT
Read := count;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION WithInstance : DINT
VAR
    own : Holder;
    place : POINTER TO DINT;
END_VAR
own.Bump();
place := own.Where();
place^ := place^ * 10;
WithInstance := own.Read();
END_FUNCTION

PROGRAM Main
VAR
    result : DINT;
END_VAR
result := WithInstance();
END_PROGRAM
";

/// Specification 44 §7.3: a variable of an instance that is a function's own is the function's own
/// variable too: `count` starts at 3, `Bump` makes it 4 through its address, and the function 4 x 10
/// = 40. Catches a method that finds its instance in no area and ends the scan, and an instance
/// that a method changes as a copy.
#[test]
fn an_instance_in_a_function_gives_the_address_of_its_variable() {
    in_both_images(INSTANCE, "call-instance", Dialect::Iec, |program, image| {
        scan(program, image);
        assert_numbers(program, image, &[("MAIN.RESULT", 40)]);
    });
}

/// Loops whose body adds one to the control variable, the program's or a function's, through a
/// pointer's element or through `^`.
const LOOPS: &str = "
FUNCTION LocalLoop : DINT
VAR
    i : DINT;
    place : POINTER TO DINT;
    passes : DINT;
END_VAR
place := ADR(i);
FOR i := 1 TO 10 DO
    passes := passes + 1;
    place[0] := place[0] + 1;
END_FOR;
LocalLoop := passes;
END_FUNCTION

PROGRAM Main
VAR
    i : DINT;
    place : POINTER TO DINT;
    by_index : DINT;
    by_dereference : DINT;
    in_function : DINT;
END_VAR
place := ADR(i);
by_index := 0;
FOR i := 1 TO 10 DO
    by_index := by_index + 1;
    place[0] := place[0] + 1;
END_FOR;
by_dereference := 0;
FOR i := 1 TO 10 DO
    by_dereference := by_dereference + 1;
    place^ := place^ + 1;
END_FOR;
in_function := LocalLoop();
END_PROGRAM
";

/// Specification 44 §6.6: a release image holds a loop's control variable in a local only when the
/// body dereferences nothing, as a pointer may name the variable. Each pass adds one to it and the
/// step another, so the passes are those of 1, 3, 5, 7 and 9: 5. Catches a release image that takes
/// `place[0]` for no dereference and counts 10 passes where the debug image counts 5.
#[test]
fn a_loop_sees_what_its_body_writes_to_the_control_through_a_pointer() {
    in_both_images(LOOPS, "call-loops", Dialect::Iec, |program, image| {
        scan(program, image);
        assert_numbers(
            program,
            image,
            &[
                ("MAIN.BY_INDEX", 5),
                ("MAIN.BY_DEREFERENCE", 5),
                ("MAIN.IN_FUNCTION", 5),
            ],
        );
    });
}

/// `Plain` has variables that nothing refers to, `Named` one that `ADR` names.
const ONE_REFERRED: &str = "
FUNCTION Plain : DINT
VAR_INPUT
    given : DINT;
END_VAR
VAR
    own : DINT;
END_VAR
own := given * 2;
Plain := own;
END_FUNCTION

FUNCTION Named : DINT
VAR
    own : DINT;
    place : POINTER TO DINT;
END_VAR
place := ADR(own);
place^ := 3;
Named := own;
END_FUNCTION

PROGRAM Main
VAR
    result : DINT;
END_VAR
result := Plain(given := 2) * 10 + Named();
END_PROGRAM
";

/// Specification 44 §7.3: in a release image only a call whose own variables something refers to
/// links a record, here `Named`'s, and `Plain`'s and the program's cost nothing more; a debug image
/// links one for every call (§13.2). The result is 2 x 2 x 10 + 3 = 43. Catches a release image that
/// holds every function's variables in memory, which would make each call slower.
#[test]
fn only_a_call_with_referred_variables_links_a_record_in_a_release_image() {
    for (hooks, image, records) in [(true, "debug image", 3), (false, "release image", 1)] {
        let (built, _) = built(ONE_REFERRED, "one-referred", Dialect::Iec, hooks);
        let calls = built.source.matches("abi::module::call").count();
        assert_eq!(calls, records, "{image}");
    }
    in_both_images(
        ONE_REFERRED,
        "one-referred",
        Dialect::Iec,
        |program, image| {
            scan(program, image);
            assert_numbers(program, image, &[("MAIN.RESULT", 43)]);
        },
    );
}
