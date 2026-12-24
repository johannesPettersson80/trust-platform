//! A Rust POU calls Structured Text (specification 48 §8, RU-38 to RU-42).
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

mod rust_pous_support;

use std::path::PathBuf;

use rust_pous_support::{build_error, built, custom_project, manifest, sources};
use trust_runtime::error::{ExecutionLimitKind, RuntimeError};
use trust_runtime::native::{build_project, load, NoHooks, Options, Target, Toolchain};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::{Duration, Value};

/// A crate whose function TWICE calls `st::{call}` at line 9 of its root.
fn caller(call: &str) -> String {
    format!(
        "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_function(name = \"TWICE\")]
#[budget(\"1us\")]
pub fn twice(cx: &mut Cx, x: f64) -> Result<f64, Fault> {{
    st::{call}(cx, x, 2.0)
}}
"
    )
}

/// A program that calls the Rust function TWICE, after the Structured Text `declarations`.
fn program(declarations: &str) -> String {
    format!(
        "{declarations}
PROGRAM Line
VAR
    doubled : LREAL;
END_VAR
doubled := TWICE(x := 1.5);
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
"
    )
}

/// The Structured Text function SCALE, which multiplies `x` by `factor`.
const SCALE: &str = "FUNCTION SCALE : LREAL
VAR_INPUT
    x : LREAL;
    factor : LREAL;
END_VAR
SCALE := x * factor;
END_FUNCTION
";

/// A project whose crate calls `st::{call}` and whose Structured Text is `declarations` with the
/// program.
fn project(name: &str, call: &str, declarations: &str) -> PathBuf {
    let crate_root = caller(call);
    custom_project(
        name,
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", &crate_root),
        ],
        &program(declarations),
    )
}

/// The error of building [`project`].
fn refusal(name: &str, call: &str, declarations: &str) -> String {
    build_error(&project(name, call, declarations)).0
}

#[test]
fn a_rust_function_calls_a_structured_text_function() {
    // RU-38, RU-39: the Rust function TWICE returns `st::SCALE(cx, x, 2.0)`, the Structured Text
    // function SCALE := x * factor; the program's call TWICE(x := 1.5) gives 1.5 × 2.0 = 3.0 at the
    // task's first call at 0 ms, its start (specification 10 §4.3). The build writes layer 1 into the
    // project's build/trust_st, where the crate's manifest names it. Catches a binding that passes
    // the arguments in another order or loses the result, and layer 1 written where the crate does
    // not find it.
    let root = project("rust-pous-structured-text", "SCALE", SCALE);
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3): the scan at 0 ms is its activation.
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.DOUBLED"), Some(Value::LReal(3.0)));
    let library =
        std::fs::read_to_string(root.join("build/trust_st/src/lib.rs")).expect("layer 1's library");
    assert!(library.contains("pub fn SCALE(cx: &mut trust_plc::Cx, x: f64, factor: f64)"));
    // The folder keeps itself out of version control.
    assert_eq!(
        std::fs::read_to_string(root.join("build/trust_st/.gitignore")).ok(),
        Some("*\n".to_string())
    );
}

#[test]
fn a_rust_function_calls_structured_text_that_calls_itself() {
    // RU-18, specification 44 §6.4: a recursion of Structured Text is Structured Text's own, also when a
    // Rust POU calls the function. SUM_UP(x, n) is x + SUM_UP(x, n - 1) until n is 0, so the program's
    // TWICE(x := 1.5), which calls it with n = 2.0, gives 1.5 + 1.5 = 3.0. Catches the recursion taken for one
    // of Rust code, which refuses the project.
    let declarations = "NAMESPACE Demo
FUNCTION SUM_UP : LREAL
VAR_INPUT
    x : LREAL;
    n : LREAL;
END_VAR
IF n > 0.0 THEN
    SUM_UP := x + Demo.SUM_UP(x := x, n := n - 1.0);
END_IF;
END_FUNCTION
END_NAMESPACE
";
    let root = project(
        "rust-pous-structured-text-recursion",
        "Demo::SUM_UP",
        declarations,
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.DOUBLED"), Some(Value::LReal(3.0)));
}

#[test]
fn structured_text_that_rust_calls_spends_the_scans_budget() {
    // RU-39, specification 44 §8.4: the statements of the Structured Text that a Rust POU calls
    // count against the scan's budget as any statement does: a loop of a million turns in SUM,
    // which TWICE calls, ends the scan with the work limit of the device's 1,000 statements, as
    // the same loop in a program does. Catches Structured Text run on a context whose statements
    // the kernel never counts.
    let declarations = "FUNCTION SUM : LREAL
VAR_INPUT
    x : LREAL;
    factor : LREAL;
END_VAR
VAR
    i : DINT;
END_VAR
SUM := 0.0;
FOR i := 1 TO 1000000 DO
    SUM := SUM + x * factor;
END_FOR;
END_FUNCTION
";
    let root = project("rust-pous-structured-text-budget", "SUM", declarations);
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3): the first scan runs it.
    let error = program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect_err("the loop ends the scan");
    assert!(
        matches!(
            error,
            RuntimeError::ExecutionLimit {
                kind: ExecutionLimitKind::Work,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn a_call_that_passes_what_rust_does_not_pass_yet_is_refused() {
    // RU-38 as built so far (checklist G186): a function with an input of a reference to a
    // function block is refused at the call, naming it, until the bindings pass one. Catches a
    // binding that passes an instance's reference as the address it holds.
    let declarations = "FUNCTION SCALE : LREAL
VAR_INPUT
    x : LREAL;
    target : REF_TO TON;
END_VAR
SCALE := x;
END_FUNCTION
";
    let error = refusal("rust-pous-structured-text-reference", "SCALE", declarations);
    assert!(
        error.contains("st::SCALE at rust/src/lib.rs:9: SCALE has the parameter target of type")
            && error.contains("which a call from Rust does not pass yet"),
        "{error}"
    );
}

#[test]
fn structured_text_that_rust_calls_cannot_call_rust() {
    // RU-40: the crate's TWICE calls the Structured Text SCALE, which calls HALF, which calls
    // TWICE back: layer 1 would call the crate it is compiled before. The build refuses it,
    // naming the call and every POU on the way. Catches a cycle found only by the compiler, and a
    // chain without the POU between.
    let declarations = "FUNCTION SCALE : LREAL
VAR_INPUT
    x : LREAL;
    factor : LREAL;
END_VAR
SCALE := HALF(x := x) * factor;
END_FUNCTION

FUNCTION HALF : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
HALF := TWICE(x := x) / 4.0;
END_FUNCTION
";
    let error = refusal("rust-pous-structured-text-cycle", "SCALE", declarations);
    assert!(
        error.contains(
            "st::SCALE at rust/src/lib.rs:9 calls SCALE, which calls HALF, which calls TWICE \
             (Rust): Structured Text that Rust calls is compiled before the crate, so it cannot \
             call Rust (specification 48 RU-40)"
        ),
        "{error}"
    );
}

#[test]
fn a_call_of_what_is_no_structured_text_function_is_refused() {
    // RU-40: `st::` names the project's Structured Text functions, function blocks, classes,
    // interfaces and data types. A name of none of them, and the name of a Rust POU, are refused
    // at the call, the refusal naming what `st::` names; a function block, which a field holds
    // (RU-39), is refused where no field holds it; a structure with a variable the bindings do not
    // pass yet is refused, naming the variable. Catches a call
    // that reaches the compiler as an unknown item, a Rust POU called through `st::`, a block
    // called as a function, and a binding the compiler finds missing.
    let block = "FUNCTION_BLOCK HOLD
VAR_INPUT
    x : LREAL;
END_VAR
END_FUNCTION_BLOCK
";
    let holder = "TYPE HOLDER :
STRUCT
    R : REF_TO TON;
END_STRUCT
END_TYPE
";
    for (call, declarations, expected) in [
        (
            "NOPE",
            SCALE,
            "st::NOPE at rust/src/lib.rs:9 names no Structured Text function, function block, \
             class, interface, structure, enumeration or type with named values of the project \
             (specification 48 RU-40)",
        ),
        (
            "TWICE",
            SCALE,
            "st::TWICE at rust/src/lib.rs:9 names a Rust POU, which the crate calls as Rust \
             (specification 48 RU-38)",
        ),
        (
            "HOLD",
            block,
            "st::HOLD at rust/src/lib.rs:9 names the Structured Text function block HOLD, which \
             a Rust function block or program holds as a field, `name: st::HOLD`, and no field \
             holds (specification 48 RU-38)",
        ),
        (
            "HOLDER",
            holder,
            "st::HOLDER at rust/src/lib.rs:9 names the structure HOLDER, which has the variable R, \
             of a type the bindings do not pass yet (specification 48 RU-39, milestone R3)",
        ),
    ] {
        let error = refusal("rust-pous-structured-text-names", call, declarations);
        assert!(error.contains(expected), "{call}: {error}");
    }
}

#[test]
fn a_crate_that_calls_structured_text_passes_its_structures_in_place() {
    // RU-29 beside RU-39: the crate calls SCALE and passes its structure S_POINT, which lies in
    // layer 1 then, to SHIFT as an in-out; layer 3's own `Places` reads and writes it there. SHIFT
    // moves the point (0, 0) by (1, 2) and returns 1 + 2 = 3, and TWICE(1.5) = 3.0, at the task's
    // first call at 0 ms. Catches a structure's place that only compiles beside the generated
    // structure, which the orphan rule refuses once layer 1 holds it.
    let crate_root = format!(
        "{}
/// A point of the plane.
#[trust_struct(name = \"S_POINT\")]
#[derive(Clone, Copy)]
pub struct Point {{
    pub x: f64,
    pub y: f64,
}}

/// Moves the point by (dx, dy) and returns its new x + y.
#[trust_function(name = \"SHIFT\")]
#[budget(\"1us\")]
pub fn shift(_cx: &mut Cx, point: InOut<'_, Point>, dx: f64, dy: f64) -> Result<f64, Fault> {{
    let mut moved = point.get();
    moved.x += dx;
    moved.y += dy;
    point.set(moved);
    Ok(moved.x + moved.y)
}}
",
        caller("SCALE")
    );
    let root = custom_project(
        "rust-pous-structured-text-places",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", &crate_root),
        ],
        &format!(
            "{SCALE}
PROGRAM Line
VAR
    doubled : LREAL;
    point : S_POINT;
    sum : LREAL;
END_VAR
doubled := TWICE(x := 1.5);
sum := SHIFT(point := point, dx := 1.0, dy := 2.0);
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
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.DOUBLED"), Some(Value::LReal(3.0)));
    assert_eq!(program.value("MAIN.SUM"), Some(Value::LReal(3.0)));
    assert_eq!(program.value("MAIN.POINT.X"), Some(Value::LReal(1.0)));
    assert_eq!(program.value("MAIN.POINT.Y"), Some(Value::LReal(2.0)));
}

/// RU-38's example: a Rust function block that holds the Structured Text block HYSTERESIS.
const GUARD: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

/// Raises its alarm above the high level and drops it below the low one.
#[trust_fb(name = \"TANK_GUARD\")]
#[budget(\"2us\")]
pub struct TankGuard {
    #[input] pub level: f64,
    #[output] pub alarm: bool,
    hysteresis: st::HYSTERESIS,
}

impl Body for TankGuard {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.hysteresis.input.IN = self.level;
        self.hysteresis.input.HIGH = 10.0;
        self.hysteresis.input.LOW = 8.0;
        self.hysteresis.call(cx)?;
        self.alarm = self.hysteresis.output.Q;
        Ok(())
    }
}
";

#[test]
fn a_rust_block_holds_and_calls_a_structured_text_block() {
    // RU-38, RU-39: TANK_GUARD holds the Structured Text block HYSTERESIS as its field, which lies
    // inside TANK_GUARD's instance in the area, and calls it each call with IN := level, HIGH :=
    // 10, LOW := 8. The levels 5, 12, 9 and 7 at the task's calls at 0, 10, 20 and 30 ms give Q
    // FALSE (5 < 10), TRUE (12 > 10), TRUE (9 lies between 8 and 10: the block keeps its state)
    // and FALSE (7 < 8). The instance's own variables are the program's, IN the last level and Q
    // the alarm. Catches a held block that keeps no state from call to call, inputs that do not
    // reach it, and an instance outside the area.
    let root = custom_project(
        "rust-pous-structured-text-held",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", GUARD),
        ],
        "FUNCTION_BLOCK HYSTERESIS
VAR_INPUT
    IN : LREAL;
    HIGH : LREAL;
    LOW : LREAL;
END_VAR
VAR_OUTPUT
    Q : BOOL;
END_VAR
IF IN > HIGH THEN
    Q := TRUE;
ELSIF IN < LOW THEN
    Q := FALSE;
END_IF;
END_FUNCTION_BLOCK

PROGRAM Line
VAR
    guard : TANK_GUARD;
    levels : ARRAY[1..4] OF LREAL := [5.0, 12.0, 9.0, 7.0];
    turn : INT;
    alarm : BOOL;
END_VAR
turn := turn + 1;
guard(level := levels[turn]);
alarm := guard.alarm;
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
",
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3): its four activations, at 0, 10, 20 and
    // 30 ms, read the four levels.
    for (time, expected) in [(0, false), (10, true), (20, true), (30, false)] {
        program
            .scan(Duration::from_millis(time), &mut NoHooks)
            .expect("the scan runs");
        assert_eq!(
            program.value("MAIN.ALARM"),
            Some(Value::Bool(expected)),
            "at {time} ms"
        );
    }
    assert_eq!(
        program.value("MAIN.GUARD.HYSTERESIS.IN"),
        Some(Value::LReal(7.0))
    );
    assert_eq!(
        program.value("MAIN.GUARD.HYSTERESIS.Q"),
        Some(Value::Bool(false))
    );
}

/// A crate whose functions call SCALE and ADDRESS_BYTES.
#[test]
fn a_rust_block_that_no_program_uses_may_hold_a_structured_text_block() {
    // RU-38: the crate is compiled as a whole, so what TANK_GUARD holds is there although no program
    // has a TANK_GUARD: the project builds, and its program counts one scan. Catches a build that
    // refuses the crate because "no field holds" the block, as it did until 24 December 2026.
    let root = custom_project(
        "rust-pous-structured-text-held-unused",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", GUARD),
        ],
        "FUNCTION_BLOCK HYSTERESIS
VAR_INPUT
    IN : LREAL;
    HIGH : LREAL;
    LOW : LREAL;
END_VAR
VAR_OUTPUT
    Q : BOOL;
END_VAR
Q := IN > HIGH;
END_FUNCTION_BLOCK

PROGRAM Line
VAR
    turn : INT;
END_VAR
turn := turn + 1;
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
",
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.TURN"), Some(Value::Int(1)));
}

const IMAGES: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_function(name = \"TWICE\")]
#[budget(\"1us\")]
pub fn twice(cx: &mut Cx, x: f64) -> Result<f64, Fault> {
    st::SCALE(cx, x, 2.0)
}

#[trust_function(name = \"WIDTH\")]
#[budget(\"1us\")]
pub fn width(cx: &mut Cx) -> Result<i32, Fault> {
    st::ADDRESS_BYTES(cx)
}
";

/// The program that calls TWICE and WIDTH, after SCALE and ADDRESS_BYTES.
const IMAGES_PROGRAM: &str = "FUNCTION SCALE : LREAL
VAR_INPUT
    x : LREAL;
    factor : LREAL;
END_VAR
SCALE := x * factor;
END_FUNCTION

FUNCTION ADDRESS_BYTES : DINT
VAR
    r : REF_TO INT;
END_VAR
ADDRESS_BYTES := SIZEOF(r);
END_FUNCTION

PROGRAM Line
VAR
    doubled : LREAL;
    bytes : DINT;
END_VAR
doubled := TWICE(x := 1.5);
bytes := WIDTH();
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

#[test]
fn layer_one_is_one_text_for_every_image() {
    // RU-39: layer 1 is the same text for every target and image: a debug image's build and a
    // release image's build of one project write the same library, which holds both images'
    // modules, the debug one chosen by the cargo feature `hooks`, and SIZEOF of an address chosen
    // by the target's pointer width, 8 bytes on this 64-bit computer. Each image runs: TWICE(1.5) =
    // 3.0 and WIDTH() = 8 at the task's first call at 0 ms. Catches a layer 1 that changes with
    // the image or the target, which a build of another one or the editor's command would rewrite
    // under a running build.
    let root = custom_project(
        "rust-pous-structured-text-images",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", IMAGES),
        ],
        IMAGES_PROGRAM,
    );
    let library = || {
        std::fs::read_to_string(root.join("build/trust_st/src/lib.rs")).expect("layer 1's library")
    };
    let Some((debug, device)) = built(&root) else {
        return;
    };
    let after_debug = library();
    let toolchain = Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain");
    let release = build_project(
        &root,
        &sources(&root),
        &[],
        &Options {
            target: Target::this_cpu().expect("a computer target"),
            hooks: false,
        },
        ConversionProfile::Iec,
        &toolchain,
        &root.join("build/native"),
    )
    .expect("the release image builds");
    assert_eq!(library(), after_debug, "one layer 1 for both images");
    assert!(after_debug.contains("#[cfg(feature = \"hooks\")]"));
    assert!(after_debug.contains("#[cfg(not(feature = \"hooks\"))]"));
    for image in [&debug.image, &release.image] {
        let mut program = load(image, &device).expect("the image loads");
        program.cold_start(Duration::ZERO).expect("the cold start");
        // The task is due at its start (specification 10 §4.3): the scan at 0 ms is its activation.
        program
            .scan(Duration::ZERO, &mut NoHooks)
            .expect("the scan runs");
        assert_eq!(program.value("MAIN.DOUBLED"), Some(Value::LReal(3.0)));
        assert_eq!(program.value("MAIN.BYTES"), Some(Value::DInt(8)));
    }
}

/// A crate whose block holds a meter and calls its methods.
const METHODS: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_fb(name = \"WEIGHER\")]
#[budget(\"2us\")]
pub struct Weigher {
    #[output] pub total: f64,
    #[output] pub last: f64,
    #[output] pub tare: f64,
    meter: st::METER,
}

impl Body for Weigher {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.meter.input.SCALE = 2.0;
        self.meter.ADD(cx, 1.5)?;
        self.total = self.meter.ADD(cx, 2.0)?;
        self.last = self.meter.output.LAST;
        self.tare = self.meter.TARE(cx)?;
        Ok(())
    }
}
";

#[test]
fn a_held_blocks_public_methods_are_methods_of_its_binding() {
    // RU-39, IEC §6.6.5.4: a held block's `PUBLIC` methods, its own and those it inherits, are
    // methods of its binding: each call gives METER its input SCALE = 2.0 first, so ADD(1.5) makes
    // the total 1.5 x 2.0 = 3.0 and ADD(2.0) 3.0 + 4.0 = 7.0, and takes the output LAST = 2.0;
    // TARE, which METER inherits from SCALE_BASE, gives 0.25; the `PROTECTED` HIDDEN, a method's
    // default access, has no binding, at the task's first call at 0 ms. Catches a method that runs
    // without the inputs given (total 0.0), an output not taken (LAST 0.0), an inherited method
    // missed, and a `PROTECTED` method bound.
    let root = custom_project(
        "rust-pous-structured-text-methods",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", METHODS),
        ],
        "FUNCTION_BLOCK SCALE_BASE
VAR
    offset : LREAL := 0.25;
END_VAR

METHOD PUBLIC TARE : LREAL
TARE := offset;
END_METHOD

END_FUNCTION_BLOCK

FUNCTION_BLOCK METER EXTENDS SCALE_BASE
VAR_INPUT
    SCALE : LREAL;
END_VAR
VAR_OUTPUT
    LAST : LREAL;
END_VAR
VAR
    total : LREAL;
END_VAR

METHOD PUBLIC ADD : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
total := total + x * SCALE;
LAST := x;
ADD := total;
END_METHOD

METHOD HIDDEN : LREAL
HIDDEN := total;
END_METHOD

END_FUNCTION_BLOCK

PROGRAM Line
VAR
    weigher : WEIGHER;
END_VAR
weigher();
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
",
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let library =
        std::fs::read_to_string(root.join("build/trust_st/src/lib.rs")).expect("layer 1's library");
    assert!(library.contains("pub fn ADD"), "{library}");
    assert!(library.contains("pub fn TARE"), "{library}");
    assert!(!library.contains("pub fn HIDDEN"), "{library}");
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3): the scan at 0 ms is its activation.
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.WEIGHER.TOTAL"), Some(Value::LReal(7.0)));
    assert_eq!(program.value("MAIN.WEIGHER.LAST"), Some(Value::LReal(2.0)));
    assert_eq!(program.value("MAIN.WEIGHER.TARE"), Some(Value::LReal(0.25)));
    assert_eq!(
        program.value("MAIN.WEIGHER.METER.SCALE"),
        Some(Value::LReal(2.0))
    );
}

/// A crate whose block holds an odometer of the namespace Motion and calls its method.
const NAMESPACED_BLOCK: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_fb(name = \"TRIP\")]
#[budget(\"2us\")]
pub struct Trip {
    #[input] pub stride: f64,
    #[output] pub distance: f64,
    #[output] pub doubled: f64,
    odometer: st::Motion::ODOMETER,
}

impl Body for Trip {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.odometer.input.DELTA = self.stride;
        self.odometer.call(cx)?;
        self.distance = self.odometer.output.TOTAL;
        self.doubled = self.odometer.DOUBLED(cx)?;
        Ok(())
    }
}
";

#[test]
fn a_rust_block_holds_a_block_of_a_namespace() {
    // RU-39, IEC §6.9: a field `st::Motion::ODOMETER` holds the block ODOMETER of the namespace
    // Motion, declared `odometer : Motion.ODOMETER;`, whose binding lies in the module
    // `st::Motion` and has the block's `PUBLIC` method DOUBLED: TRIP gives it DELTA = 1.5 and takes
    // TOTAL = 0.0 + 1.5 = 1.5 and DOUBLED = 1.5 x 2 = 3.0, at the task's first call at 0 ms.
    // Catches a namespaced block's field refused or declared by its last name, a binding outside its
    // module, and a namespaced block's methods left out of its binding, as the block's name was
    // compared without its namespace (G441).
    let root = custom_project(
        "rust-pous-structured-text-namespaced-block",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", NAMESPACED_BLOCK),
        ],
        "NAMESPACE Motion
FUNCTION_BLOCK ODOMETER
VAR_INPUT
    DELTA : LREAL;
END_VAR
VAR_OUTPUT
    TOTAL : LREAL;
END_VAR
TOTAL := TOTAL + DELTA;
METHOD PUBLIC DOUBLED : LREAL
DOUBLED := TOTAL * 2.0;
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE

PROGRAM Line
VAR
    trip : TRIP;
END_VAR
trip(stride := 1.5);
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
",
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3): the scan at 0 ms is its activation.
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.TRIP.DISTANCE"), Some(Value::LReal(1.5)));
    assert_eq!(program.value("MAIN.TRIP.DOUBLED"), Some(Value::LReal(3.0)));
    assert_eq!(
        program.value("MAIN.TRIP.ODOMETER.TOTAL"),
        Some(Value::LReal(1.5))
    );
}

/// A crate whose block holds a counter class and calls its methods.
const HELD_CLASS: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_fb(name = \"TALLIER\")]
#[budget(\"2us\")]
pub struct Tallier {
    #[output] pub after: i32,
    counter: st::COUNTER_C,
}

impl Body for Tallier {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.counter.RESET(cx)?;
        self.counter.BUMP(cx, 4)?;
        self.after = self.counter.BUMP(cx, 3)?;
        Ok(())
    }
}
";

#[test]
fn a_rust_block_holds_a_class_and_calls_its_methods() {
    // RU-38, RU-39, IEC §6.6.5: a field `st::COUNTER_C` holds a class instance, whose binding has
    // the class's `PUBLIC` methods and no `call`, as a class has no body: RESET sets count to 0,
    // BUMP(4) to 4 and BUMP(3) to 7, which AFTER takes and the instance keeps, at the task's first
    // call at 0 ms. Catches a class refused, a binding that calls a body the class has not, and a
    // method that runs on another instance.
    let root = custom_project(
        "rust-pous-structured-text-held-class",
        &[
            (
                "Cargo.toml",
                &manifest("trust_st = { path = \"../build/trust_st\" }\n"),
            ),
            ("src/lib.rs", HELD_CLASS),
        ],
        "CLASS COUNTER_C
VAR
    count : DINT;
END_VAR

METHOD PUBLIC BUMP : DINT
VAR_INPUT
    AMOUNT : DINT;
END_VAR
count := count + AMOUNT;
BUMP := count;
END_METHOD

METHOD PUBLIC RESET
count := 0;
END_METHOD

END_CLASS

PROGRAM Line
VAR
    tallier : TALLIER;
END_VAR
tallier();
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
",
    );
    let Some((built, device)) = built(&root) else {
        return;
    };
    let library =
        std::fs::read_to_string(root.join("build/trust_st/src/lib.rs")).expect("layer 1's library");
    assert!(library.contains("pub fn BUMP"), "{library}");
    assert!(!library.contains("pub fn call("), "{library}");
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3): the scan at 0 ms is its activation.
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.TALLIER.AFTER"), Some(Value::DInt(7)));
    assert_eq!(
        program.value("MAIN.TALLIER.COUNTER.COUNT"),
        Some(Value::DInt(7))
    );
}
