//! The build refuses a project whose Rust POUs break the rules of the module (specification 48
//! §9.4), naming each POU or function and what it breaks: code that can panic (RU-14, RU-45), a
//! `static` that changes (RU-13) and a recursion through Rust (RU-18), on each computer's CPU and
//! on the WebAssembly target (specification 44 §4.4, specification 48 RU-82). The rules on call
//! graphs written by hand are the unit tests of `module_rules`.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`. A toolchain without
//! cargo and the SDK's sources, as a release's bundle is until specification 48 §16, refuses the
//! build with that reason.

mod rust_pous_support;

use rust_pous_support::{build_error, custom_project, manifest, sources};
use trust_runtime::native::{build_project, Options, Target};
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

/// A function that counts its calls in a `static`, and one that recurses, neither of which can
/// panic.
const RULE_BREAKING: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicU32, Ordering};
use trust_plc::prelude::*;

static CALLS: AtomicU32 = AtomicU32::new(0);

#[trust_function(name = \"COUNTED\")]
#[budget(\"1us\")]
pub fn counted(_cx: &mut Cx, a: i32) -> Result<i32, Fault> {
    CALLS.fetch_add(1, Ordering::Relaxed);
    Ok(a)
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
    // CPU and the WebAssembly target (specification 44 §4.4), whatever this computer's is. A
    // WebAssembly module names the `static` by its data segment, which catches a check that reads
    // a CPU's symbols only. Catches a check that lets them
    // through, a refusal that names neither, an AArch64 module whose atomics call the C library's
    // `getauxval` (the compiler's outline atomics), which failed its link before the rules (macOS,
    // 15 November 2026), and a call graph that does not read a target's calls from one function to
    // another, such as the ARMv7 module's `R_ARM_CALL`, so that `even` and `odd`, which call each
    // other, go unseen: a function's call of itself, `fib`'s, its call instruction shows.
    let root = custom_project(
        "rust-pous-module-rules",
        &[("Cargo.toml", &manifest("")), ("src/lib.rs", RULE_BREAKING)],
        "PROGRAM Line\nVAR\n    a : DINT;\n    n : UDINT;\n    p : UDINT;\nEND_VAR\n\
         a := COUNTED(a := 1);\nn := FIBONACCI(n := 10);\np := PARITY(n := 10);\nEND_PROGRAM\n",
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
