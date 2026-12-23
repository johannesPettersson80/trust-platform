//! The build refuses a project whose Rust POUs break the rules of the module (specification 48
//! §9.4), naming each POU or function and what it breaks: code that can panic (RU-14, RU-45), a
//! `static` that changes (RU-13) and a recursion through Rust (RU-18), on each computer's CPU and on
//! the WebAssembly target (specification 44 §4.4, specification 48 RU-82), and a recursion through
//! function pointers on every target. The rules on call graphs written by hand are the unit tests
//! of `module_rules`.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`. A toolchain without
//! cargo and the SDK's sources, as a release's bundle is until specification 48 §16, refuses the
//! build with that reason.

mod rust_pous_support;

use rust_pous_support::{build_error, custom_project, manifest, sources};
use trust_runtime::native::{build_project, Build, NativeError, Options, Target, Toolchain};
use trust_runtime::stdlib::conversions::ConversionProfile;

/// A block that divides by its input and a function that indexes a table by its input.
const PANICKING: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_fb(name = \"RATIO\")]
#[budget(\"1us\")]
pub struct Ratio {
    #[input]
    pub num: i32,
    #[input]
    pub den: i32,
    #[output]
    pub q: i32,
}

impl Body for Ratio {
    fn body(&mut self, _cx: &mut Cx) -> Result<(), Fault> {
        self.q = self.num / self.den;
        Ok(())
    }
}

#[trust_function(name = \"PICK\")]
#[budget(\"1us\")]
pub fn pick(_cx: &mut Cx, index: i32) -> Result<i32, Fault> {
    let table = [10, 20, 30];
    Ok(table[index as usize])
}
";

/// A program that calls RATIO and PICK with values that change at each scan, so that the link
/// cannot prove their checks away.
const PANICKING_PROGRAM: &str = "PROGRAM Line
VAR
    ratio : RATIO;
    scans : DINT;
    picked : DINT;
END_VAR
scans := scans + 1;
ratio(num := 10, den := scans);
picked := PICK(index := scans);
END_PROGRAM
";

#[test]
fn a_rust_pou_that_can_panic_is_named_with_the_form_to_use() {
    // RU-14 and RU-45: a Rust POU never panics; the build names each POU whose code can, where it is
    // declared, with what panics and the form that returns a fault instead: `/` on integers can
    // divide by zero (checked::div), an index can leave the table (`get`). This computer's CPU and
    // the WebAssembly target alike (RU-82): catches a WebAssembly build that lets the panic through
    // or names the module instead of the POU.
    let root = custom_project(
        "rust-pous-panics",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", PANICKING)],
        PANICKING_PROGRAM,
    );
    let (error, toolchain) = build_error(&root);
    if toolchain.cargo.is_none() || toolchain.sdk.is_none() {
        assert!(error.contains("no cargo and SDK sources"), "{error}");
        return;
    }
    let wasm = build_project(
        &root,
        &sources(&root),
        &[],
        &Options {
            target: Target::Wasm,
            hooks: true,
        },
        ConversionProfile::Iec,
        &toolchain,
        &root.join("build/native-wasm"),
    )
    .err()
    .expect("the WebAssembly build is refused")
    .to_string();
    for error in [error, wasm] {
        assert!(error.contains("the module can panic"), "{error}");
        let named = |pou: &str, operation: &str, form: &str| {
            error.lines().any(|line| {
                line.contains(&format!("{pou} can panic: {operation}")) && line.contains(form)
            })
        };
        assert!(
            named(
                "the Rust POU RATIO (rust/src/lib.rs:8)",
                "an integer division by zero",
                "trust_plc::checked::div"
            ),
            "{error}"
        );
        assert!(
            named(
                "the Rust POU PICK (rust/src/lib.rs:26)",
                "an index outside an array or a slice",
                "`get(index)`"
            ),
            "{error}"
        );
    }
}

/// A function that counts its calls in a `static` beside two constant tables, and one that recurses,
/// neither of which can panic.
const RULE_BREAKING: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicU32, Ordering};
use trust_plc::prelude::*;

static CALLS: AtomicU32 = AtomicU32::new(0);

const SPEEDS: [i32; 9] = [5, 17, 3, 99, 41, 7, 12, 63, 8];
const LETTERS: [u8; 11] = *b\"conveyor-01\";

#[trust_function(name = \"COUNTED\")]
#[budget(\"1us\")]
pub fn counted(_cx: &mut Cx, a: u32) -> Result<i32, Fault> {
    CALLS.fetch_add(1, Ordering::Relaxed);
    let speed = SPEEDS.get(a as usize).copied().unwrap_or(0);
    let letter = LETTERS.get(a as usize).copied().unwrap_or(0);
    Ok(speed.wrapping_add(i32::from(letter)))
}

#[inline(never)]
fn fib(n: u32) -> u32 {
    if n < 2 {
        n
    } else {
        fib(n.saturating_sub(1)).wrapping_add(fib(n.saturating_sub(2)))
    }
}

#[trust_function(name = \"FIBONACCI\")]
#[budget(\"1us\")]
pub fn fibonacci(_cx: &mut Cx, n: u32) -> Result<u32, Fault> {
    Ok(fib(n))
}

#[inline(never)]
fn even(n: u32) -> u32 {
    if n == 0 { 0 } else { odd(n - 1).wrapping_add(1) }
}

#[inline(never)]
fn odd(n: u32) -> u32 {
    if n == 0 { 1 } else { even(n - 1).wrapping_add(1) }
}

#[trust_function(name = \"PARITY\")]
#[budget(\"1us\")]
pub fn parity(_cx: &mut Cx, n: u32) -> Result<u32, Fault> {
    Ok(even(n))
}
";

#[test]
fn a_changing_static_and_a_recursion_through_rust_are_named() {
    // RU-13, RU-18, RU-45: the build refuses a module with a `static` that changes, which keeps
    // state outside the program's areas, and with a recursion through Rust, which the stack bound
    // and the call levels do not cover, naming the `static` and the function; for each computer's
    // CPU and the WebAssembly target (specification 44 §4.4), whatever this computer's is. The
    // linker's map names the `static` of a WebAssembly module, whose data, the constant tables beside
    // it included, is one segment: catches a check that reads a CPU's symbols only, or names that
    // segment, `.data`, instead of the `static`. Catches a check that lets them
    // through, a refusal that names neither, an AArch64 module whose atomics call the C library's
    // `getauxval` (the compiler's outline atomics), which failed its link before the rules (macOS,
    // 15 November 2026), and a call graph that does not read a target's calls from one function to
    // another, such as the ARMv7 module's `R_ARM_CALL`, so that `even` and `odd`, which call each
    // other, go unseen: a function's call of itself, `fib`'s, its call instruction shows.
    let root = custom_project(
        "rust-pous-module-rules",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", RULE_BREAKING)],
        "PROGRAM Line\nVAR\n    a : DINT;\n    n : UDINT;\n    p : UDINT;\nEND_VAR\n\
         a := COUNTED(a := n);\nn := FIBONACCI(n := 10);\np := PARITY(n := 10);\nEND_PROGRAM\n",
    );
    let (error, toolchain) = build_error(&root);
    if toolchain.cargo.is_none() || toolchain.sdk.is_none() {
        assert!(error.contains("no cargo and SDK sources"), "{error}");
        return;
    }
    for target in [Target::X86_64, Target::Aarch64, Target::Armv7, Target::Wasm] {
        let error = build_project(
            &root,
            &sources(&root),
            &[],
            &Options {
                target,
                hooks: true,
            },
            ConversionProfile::Iec,
            &toolchain,
            &root.join(format!(
                "build/native-{}",
                trust_runtime::native::triple(target)
            )),
        )
        .err()
        .expect("the build is refused")
        .to_string();
        assert!(
            error.contains("the `static` rules::CALLS changes")
                && error.contains("specification 48 RU-13"),
            "{target:?}: {error}"
        );
        assert!(
            error.contains("rules::fib calls itself") && error.contains("specification 48 RU-18"),
            "{target:?}: {error}"
        );
        // The cycle's functions in their addresses' order, which the link chooses.
        assert!(
            error.contains("rules::even, rules::odd call each other")
                || error.contains("rules::odd, rules::even call each other"),
            "{target:?}: {error}"
        );
    }
}

/// The targets, whose calls the build reads each in its own way: the relocations of five CPUs, a
/// WebAssembly module's instructions, and the calls through pointers in the LLVM code of each.
const TARGETS: [Target; 6] = [
    Target::X86_64,
    Target::Aarch64,
    Target::Armv7,
    Target::Rv32imac,
    Target::ThumbV8mMainHf,
    Target::Wasm,
];

/// The project at `root` built for `target`; `None` for a toolchain without cargo and the SDK's
/// sources, which refuses the build with that reason.
fn build_for(root: &std::path::Path, target: Target) -> Option<Result<Build, NativeError>> {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    (toolchain.cargo.is_some() && toolchain.sdk.is_some()).then(|| {
        build_project(
            root,
            &sources(root),
            &[],
            &Options {
                target,
                hooks: true,
            },
            ConversionProfile::Iec,
            &toolchain,
            &root.join(format!(
                "build/native-{}",
                trust_runtime::native::triple(target)
            )),
        )
    })
}

/// A program that calls the function `name` with a number that changes at each scan.
fn program_with(name: &str) -> String {
    format!(
        "PROGRAM Line\nVAR\n    scans : UDINT;\n    got : DINT;\nEND_VAR\nscans := scans + 1;\n\
         got := {name}(n := scans);\nEND_PROGRAM\n"
    )
}

#[test]
fn a_constant_that_holds_addresses_is_refused_with_the_pous_that_use_it() {
    // RU-13, RU-45 (checklist G900): `LENGTH` reads a table of texts, `STEPPED` a `static` table of
    // functions and `WRITTEN` writes through `write!`, whose `dyn` value is a table of functions too;
    // `NAMED` chooses its text with a `match`. For each CPU the refusal names the first three with their
    // places and says what to write instead, beside the recursion that `write!` has through its pointers,
    // and never that a `static` changes; `NAMED` alone builds. A module for the browser, which has a place
    // of its own, may hold the tables. Catches the refusal of 0.48.0, "the module has writable data in
    // .data" on two targets and "the `static` .Lanon.… changes" on the others, which named nobody.
    let named = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_function(name = \"NAMED\")]
#[budget(\"1us\")]
pub fn named(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    let name = match n % 4 {
        0 => \"idle\",
        1 => \"filling\",
        2 => \"full\",
        _ => \"failed\",
    };
    Ok(name.bytes().fold(0, |sum, byte| sum + i32::from(byte)))
}
";
    let tables = "
const NAMES: [&str; 4] = [\"idle\", \"filling\", \"full\", \"failed\"];

#[trust_function(name = \"LENGTH\")]
#[budget(\"1us\")]
pub fn length(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    let name = NAMES.get((n % 4) as usize).copied().unwrap_or(\"\");
    Ok(name.bytes().fold(0, |sum, byte| sum + i32::from(byte)))
}

fn up(n: u32) -> u32 { n.wrapping_mul(3) }
fn down(n: u32) -> u32 { n ^ 7 }
fn left(n: u32) -> u32 { n.rotate_left(5) }
fn right(n: u32) -> u32 { n.count_ones() }
// The compiler makes a `match` of a shorter table of short functions.
static STEPS: [fn(u32) -> u32; 12] =
    [up, down, left, right, down, up, right, left, up, right, down, left];

#[trust_function(name = \"STEPPED\")]
#[budget(\"1us\")]
pub fn stepped(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    Ok(STEPS.get((n % 12) as usize).map_or(0, |step| step(n)) as i32)
}
";
    let writing = "
struct Count(i32);

impl core::fmt::Write for Count {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        self.0 = self.0.wrapping_add(text.len() as i32);
        Ok(())
    }
}

#[trust_function(name = \"WRITTEN\")]
#[budget(\"1us\")]
pub fn written(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    use core::fmt::Write;
    let mut count = Count(0);
    let _ = write!(count, \"level {n}\");
    Ok(count.0)
}
";
    let project = |folder: &str, code: &str, calls: &[&str]| {
        let calls = calls
            .iter()
            .map(|name| format!("got := {name}(n := scans);\n"));
        let program = format!(
            "PROGRAM Line\nVAR\n    scans : UDINT;\n    got : DINT;\nEND_VAR\n\
             scans := scans + 1;\n{}END_PROGRAM\n",
            calls.collect::<String>()
        );
        let files = [
            ("Cargo.toml", manifest("")),
            ("src/lib.rs", code.to_string()),
        ];
        let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
        custom_project(folder, &files, &program)
    };
    let all = project(
        "rust-pous-constants-with-addresses",
        &format!("{named}{tables}{writing}"),
        &["NAMED", "LENGTH", "STEPPED", "WRITTEN"],
    );
    let with_tables = project(
        "rust-pous-tables-in-the-browser",
        &format!("{named}{tables}"),
        &["NAMED", "LENGTH", "STEPPED"],
    );
    let without = project("rust-pous-constants-without-addresses", named, &["NAMED"]);
    for target in TARGETS {
        let Some(built) = build_for(&without, target) else {
            return;
        };
        built.unwrap_or_else(|error| panic!("{target:?}: {error}"));
        if target == Target::Wasm {
            let built = build_for(&with_tables, target).expect("the toolchain builds Rust POUs");
            built.unwrap_or_else(|error| panic!("{target:?}: {error}"));
            continue;
        }
        let refused = build_for(&all, target).expect("the toolchain builds Rust POUs");
        let error = refused.err().expect("the build is refused").to_string();
        assert!(
            error.contains("a constant of the module holds addresses"),
            "{target:?}: {error}"
        );
        for name in ["LENGTH", "STEPPED", "WRITTEN"] {
            let place = format!("the Rust POU {name} (rust/src/lib.rs:");
            assert!(error.contains(&place), "{target:?}: {place}: {error}");
        }
        assert!(
            !error.contains("NAMED") && !error.contains("` changes") && !error.contains(".Lanon"),
            "{target:?}: {error}"
        );
    }
}

#[test]
fn a_recursion_through_a_function_pointer_is_refused() {
    // RU-18 (checklist G903): `down` and `across` call the step that `next` chooses, which is one
    // of the two, through a pointer. Such a program was built for every target but x86-64, whose
    // address of a function reads as a call, and ended the whole runtime when `n` was large, with
    // no fault and no safe state. Catches a build that does not follow the pointer, and a refusal
    // that does not say which call it is.
    let crate_text = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

type Step = fn(u32, u32) -> u32;

#[inline(never)]
fn next(n: u32) -> Step {
    if n % 2 == 0 { down } else { across }
}

#[inline(never)]
fn down(n: u32, sum: u32) -> u32 {
    if n == 0 { return sum; }
    next(n)(n - 1, sum ^ n).wrapping_add(1)
}

#[inline(never)]
fn across(n: u32, sum: u32) -> u32 {
    if n == 0 { return sum; }
    next(n)(n - 1, sum.wrapping_add(n)).wrapping_mul(3)
}

#[trust_function(name = \"STEPS\")]
#[budget(\"1us\")]
pub fn steps(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    Ok(next(n)(n, 1) as i32)
}
";
    let root = custom_project(
        "rust-pous-pointer-recursion",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", crate_text)],
        &program_with("STEPS"),
    );
    for target in TARGETS {
        let Some(result) = build_for(&root, target) else {
            return;
        };
        let error = result.err().expect("the build is refused").to_string();
        for part in [
            "rules::down",
            "rules::across",
            "call each other",
            "specification 48 RU-18",
            "A call through a function pointer, here in",
        ] {
            assert!(error.contains(part), "{target:?}, {part}: {error}");
        }
    }
}

#[test]
fn the_stack_bound_counts_what_a_function_pointer_reaches() {
    // Specification 44 §8.5 (checklist G903): the bound is the deepest chain of frames and the
    // 4,096 bytes of the kernel's functions, and a quarter more. `deep`, which the program calls
    // only through a pointer, keeps 40,000 bytes on the stack, so the bound is at least
    // (40,000 + 4,096) x 1.25 = 55,120; the other frames of the chain take less than 3,000 bytes.
    // The bound was about 5,500: a chip gives the program that much and the scan overruns it.
    // Catches a frame that is left out or counted twice. The project's folder has a comma in its
    // name, at which the compiler ends the path of a file that it is told to write: catches a
    // build that fails in such a folder.
    let crate_text = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

type Rule = fn(i32) -> i32;

#[inline(never)]
fn plain(x: i32) -> i32 {
    x.wrapping_mul(3)
}

#[inline(never)]
fn deep(x: i32) -> i32 {
    let mut work = [0_i32; 10_000];
    for (at, value) in work.iter_mut().enumerate() {
        *value = x.wrapping_add(at as i32);
    }
    core::hint::black_box(&work).iter().fold(0, |sum, value| sum ^ value)
}

#[inline(never)]
fn twice(rule: Rule, x: i32) -> i32 {
    rule(rule(x))
}

#[trust_function(name = \"RULED\")]
#[budget(\"1ms\")]
pub fn ruled(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    let rule: Rule = if n % 2 == 0 { plain } else { deep };
    Ok(twice(rule, n as i32))
}
";
    let root = custom_project(
        "rust-pous-pointer,stack",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", crate_text)],
        &program_with("RULED"),
    );
    for target in TARGETS {
        let Some(result) = build_for(&root, target) else {
            return;
        };
        let stack = result.expect("the project builds").figure.stack;
        assert!((55_120..58_900).contains(&stack), "{target:?}: {stack}");
    }
}

#[test]
fn a_step_function_that_reaches_a_variable_or_the_clock_is_no_recursion() {
    // RU-18: the block calls its steps through a pointer. `take` reads a reference, `stamp` the
    // kernel's clock: both are calls through pointers inside the program library, with the types of
    // the steps themselves, and reach neither of them (specification 44 §8.5). Catches a program
    // refused as a recursion that it cannot make.
    let crate_text = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

type Read = fn(&mut Cx, &Ref<i32>) -> Result<i32, Fault>;
type Mark = fn(&mut Cx, &mut Dt) -> Result<(), Fault>;

#[inline(never)]
fn take(cx: &mut Cx, from: &Ref<i32>) -> Result<i32, Fault> {
    from.get(cx)
}

#[inline(never)]
fn leave(_: &mut Cx, _: &Ref<i32>) -> Result<i32, Fault> {
    Ok(-1)
}

#[inline(never)]
fn stamp(cx: &mut Cx, at: &mut Dt) -> Result<(), Fault> {
    *at = cx.wall_clock()?;
    Ok(())
}

#[inline(never)]
fn forget(_: &mut Cx, at: &mut Dt) -> Result<(), Fault> {
    *at = Dt::default();
    Ok(())
}

#[trust_fb(name = \"STATION\")]
#[budget(\"1us\")]
pub struct Station {
    #[in_out]
    pub level: Ref<i32>,
    #[in_out]
    pub other: Ref<i32>,
    #[input]
    pub n: u32,
    #[output]
    pub got: i32,
    #[output]
    pub stamped: Dt,
}

impl Body for Station {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        let read: Read = if self.n % 2 == 0 { take } else { leave };
        let mark: Mark = if self.n % 3 == 0 { stamp } else { forget };
        let from = if self.n % 5 == 0 { self.level } else { self.other };
        self.got = read(cx, &from)?;
        mark(cx, &mut self.stamped)
    }
}
";
    let root = custom_project(
        "rust-pous-pointer-steps",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", crate_text)],
        "PROGRAM Line\nVAR\n    station : STATION;\n    level : DINT;\n    other : DINT;\n    \
         scans : UDINT;\nEND_VAR\nscans := scans + 1;\n\
         station(level := level, other := other, n := scans);\nEND_PROGRAM\n",
    );
    for target in TARGETS {
        let Some(result) = build_for(&root, target) else {
            return;
        };
        if let Err(error) = result {
            panic!("{target:?}: {error}");
        }
    }
}

#[test]
fn a_structured_text_function_may_call_itself_beside_rust_code() {
    // RU-18: "Structured Text's bounded recursion stays Structured Text's". Its calls of itself pass through the
    // interface crate's `recurse`, which is Rust code but not the project's. Catches a project whose recursive
    // function no longer compiles as soon as it uses a crate.
    let crate_text = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

#[trust_function(name = \"TWICE\")]
#[budget(\"1us\")]
pub fn twice(_cx: &mut Cx, n: i32) -> Result<i32, Fault> {
    Ok(n.wrapping_mul(2))
}
";
    let root = custom_project(
        "rust-pous-beside-recursion",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", crate_text)],
        "NAMESPACE Demo\nFUNCTION SumTo : DINT\nVAR_INPUT\n    n : DINT;\nEND_VAR\nIF n > 0 THEN\n    \
         SumTo := n + Demo.SumTo(n := n - 1);\nEND_IF;\nEND_FUNCTION\nEND_NAMESPACE\n\n\
         PROGRAM Line\nVAR\n    n : DINT;\n    sum : DINT;\nEND_VAR\nn := n + 1;\n\
         sum := TWICE(n := Demo.SumTo(n := n));\nEND_PROGRAM\n",
    );
    for target in TARGETS {
        let Some(result) = build_for(&root, target) else {
            return;
        };
        match result {
            Ok(built) => assert!(built.figure.call_level > 0, "{target:?}"),
            Err(error) => panic!("{target:?}: {error}"),
        }
    }
}

#[test]
fn a_function_that_hands_on_an_address_does_not_call_it() {
    // RU-18, specification 44 §8.5: `rule` gives the address of `double` or of `triple`, and
    // `double` asks `rule` for one that it never calls. So nothing calls itself. On x86-64 an
    // instruction that takes an address has the relocation of a call, and such a program was
    // refused there alone ("rules::rule, rules::double call each other"). Catches an address that
    // counts as a call.
    let crate_text = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

type Rule = fn(u32) -> u32;

#[inline(never)]
fn rule(n: u32) -> Rule {
    if n % 3 == 0 { double } else { triple }
}

#[inline(never)]
fn double(n: u32) -> u32 {
    core::hint::black_box(rule(n / 2));
    n.wrapping_mul(2)
}

#[inline(never)]
fn triple(n: u32) -> u32 {
    n.wrapping_mul(3)
}

#[trust_function(name = \"RULED\")]
#[budget(\"1us\")]
pub fn ruled(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    Ok(rule(n)(n) as i32)
}
";
    let root = custom_project(
        "rust-pous-pointer-given",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", crate_text)],
        &program_with("RULED"),
    );
    for target in TARGETS {
        let Some(result) = build_for(&root, target) else {
            return;
        };
        if let Err(error) = result {
            panic!("{target:?}: {error}");
        }
    }
}

#[test]
fn a_function_with_the_code_of_a_kernel_call_is_followed() {
    // Specification 44 §8.5: the build leaves out the calls that the interface crate makes of the
    // kernel's functions. `run` does what the call of the wall clock does: it calls the fourth of the
    // five functions of a table with a room of 248 bytes, the size of the kernel's context, and with a
    // number of 64 bits. The compiler gives two functions with the same code one body, under the name
    // that sorts first, here the kernel's, whose modules are not as deep. Catches a recursion that goes
    // unseen because `run` became the kernel's call, as on AArch64, where both have the same calling
    // convention and sizes.
    let crate_text = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

type Room = [u64; 31];
type Step = extern \"C\" fn(*mut Room, *mut i64) -> u32;

#[repr(C)]
pub struct Table { first: [Step; 3], step: Step, last: Step }

pub mod a { pub mod b { pub mod c {
    #[inline(never)]
    pub fn run(table: &crate::Table, room: &mut crate::Room, left: &mut i64) -> u32 {
        (table.step)(room, left)
    }
} } }
use a::b::c::run;

#[inline(never)]
fn table(left: i64) -> Table {
    let step: Step = if left % 2 == 0 { down } else { across };
    Table { first: [step; 3], step, last: step }
}

#[inline(never)]
extern \"C\" fn down(_: *mut Room, left: *mut i64) -> u32 {
    let mut left = left.addr() as i64 / 2;
    if left == 0 { return 0; }
    run(&table(left), &mut [0; 31], &mut left).wrapping_add(1)
}

#[inline(never)]
extern \"C\" fn across(_: *mut Room, left: *mut i64) -> u32 {
    let mut left = left.addr() as i64 / 4;
    if left == 0 { return 1; }
    run(&table(left), &mut [0; 31], &mut left).wrapping_mul(3)
}

#[trust_function(name = \"STEPS\")]
#[budget(\"1us\")]
pub fn steps(cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    let mut left = i64::from(n);
    if cx.wall_clock()? == Dt::default() { left += 1; }
    Ok(run(&table(left), &mut [0; 31], &mut left) as i32)
}
";
    // The sizes and the place are those of the kernel's own types on a 64-bit computer.
    #[cfg(target_pointer_width = "64")]
    {
        use trust_plc_abi::{Cx, KernelApi};
        assert_eq!(size_of::<Cx>(), 31 * 8);
        assert_eq!(size_of::<KernelApi>(), 5 * 8);
        assert_eq!(std::mem::offset_of!(KernelApi, wall_clock), 3 * 8);
    }
    let root = custom_project(
        "rust-pous-kernels-code",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", crate_text)],
        &program_with("STEPS"),
    );
    for target in TARGETS {
        let Some(result) = build_for(&root, target) else {
            return;
        };
        let error = result.err().expect("the build is refused").to_string();
        assert!(
            error.contains("rules::down") && error.contains("specification 48 RU-18"),
            "{target:?}: {error}"
        );
    }
}

#[test]
fn two_functions_that_became_one_reach_the_functions_of_both() {
    // Specification 44 §8.5. The compiler gives `with_number` and `with_address` one body where
    // their code is the same, as for ARMv7: it makes no difference between an address and a number
    // of its size, and the body calls with the types of one of the two. `by_number` and `by_address`
    // each call themselves through it. Catches the recursion of one of them unseen because the body
    // has the types of the other: the refusal then names one of them alone.
    let crate_text = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

type Row = [u32; 4];
type ByNumber = fn(usize, u32) -> u32;
type ByAddress = fn(*const Row, u32) -> u32;

static ROW: Row = [3, 5, 7, 9];

#[inline(never)]
fn with_number(step: ByNumber, at: usize, n: u32) -> u32 {
    step(at, n).wrapping_mul(3).wrapping_add(n)
}

#[inline(never)]
fn with_address(step: ByAddress, at: *const Row, n: u32) -> u32 {
    step(at, n).wrapping_mul(3).wrapping_add(n)
}

#[inline(never)]
fn by_number(at: usize, n: u32) -> u32 {
    if n == 0 { return at as u32; }
    with_number(if n % 2 == 0 { by_number } else { number_end }, at, n - 1)
}

#[inline(never)]
fn number_end(at: usize, n: u32) -> u32 { (at as u32) ^ n }

#[inline(never)]
fn by_address(at: *const Row, n: u32) -> u32 {
    if n == 0 { return 7; }
    with_address(if n % 3 == 0 { by_address } else { address_end }, at, n - 1)
}

#[inline(never)]
fn address_end(at: *const Row, n: u32) -> u32 { (at.addr() as u32).wrapping_add(n) }

#[trust_function(name = \"STEPS\")]
#[budget(\"1us\")]
pub fn steps(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    let number = with_number(if n % 5 == 0 { by_number } else { number_end }, n as usize, n);
    let address = with_address(if n % 7 == 0 { by_address } else { address_end }, &raw const ROW, n);
    Ok(number.wrapping_add(address) as i32)
}
";
    let root = custom_project(
        "rust-pous-one-body",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", crate_text)],
        &program_with("STEPS"),
    );
    for target in TARGETS {
        let Some(result) = build_for(&root, target) else {
            return;
        };
        let error = result.err().expect("the build is refused").to_string();
        assert!(
            error.contains("rules::by_number") && error.contains("rules::by_address"),
            "{target:?}: {error}"
        );
    }
}
