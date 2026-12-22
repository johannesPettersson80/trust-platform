//! The module's rules for Rust code (specification 48 RU-13, RU-17, RU-18, RU-45) on call graphs
//! written by hand; the end-to-end refusals of a built project are
//! `tests/native_rust_module_rules.rs`'s.

use super::super::call_graph::{CallGraph, Function};
use super::{is_inexact_math, refusals, rust_cycles, target_math, wasm_changing_static};

/// A graph of the functions `names`, at consecutive addresses, with the calls `edges`.
fn graph(names: &[(&str, &str)], edges: &[(usize, usize)]) -> CallGraph {
    CallGraph {
        functions: names
            .iter()
            .zip(0_u64..)
            .map(|((raw, name), index)| Function {
                start: index * 16,
                end: index * 16 + 16,
                raw: (*raw).to_string(),
                name: (*name).to_string(),
                thumb: false,
            })
            .collect(),
        edges: edges.to_vec(),
        ..CallGraph::default()
    }
}

#[test]
fn only_the_targets_inexact_functions_are_target_math() {
    // RU-17: the target's elementary functions differ from library to library; IEEE 754 fixes the
    // results of `sqrt`, `fma`, `floor` and `fmod`, so they compute alike everywhere. Catches a
    // check that refuses an exact operation, or lets `sin` through.
    for name in ["sin", "sinf", "exp", "log10", "pow", "atan2f", "tanh"] {
        assert!(is_inexact_math(name), "{name}");
    }
    for name in [
        "sqrt",
        "sqrtf",
        "fma",
        "floor",
        "fmod",
        "fabs",
        "sinus",
        "trust_plc_lib::sin",
    ] {
        assert!(!is_inexact_math(name), "{name}");
    }
}

#[test]
fn a_cycle_through_rust_is_named_and_structured_texts_own_is_not() {
    // RU-18: a cycle through a Rust function is refused with its functions; a cycle of the
    // generated code alone is Structured Text's bounded recursion (specification 44 §6.4). Catches
    // a check that misses a function calling itself or two calling each other, that refuses
    // Structured Text's recursion, or that takes a crate for the entry points because its name
    // begins like theirs.
    let found = rust_cycles(&graph(
        &[
            ("trust_entry_p0", "trust_entry_p0"),
            ("a", "trust_module::f_FACT"),
            ("b", "rules::fib"),
            ("c", "rules::ping"),
            ("d", "rules::pong"),
            ("e", "rules::leaf"),
            ("f", "trust_entry_rules::fib"),
        ],
        &[
            (0, 1),
            (1, 1),
            (0, 2),
            (2, 2),
            (0, 3),
            (3, 4),
            (4, 3),
            (3, 5),
            (6, 6),
        ],
    ));
    assert_eq!(
        found,
        [
            (vec!["rules::fib".to_string()], vec![]),
            (
                vec!["rules::ping".to_string(), "rules::pong".to_string()],
                vec![]
            ),
            (vec!["trust_entry_rules::fib".to_string()], vec![]),
        ]
    );
}

#[test]
fn a_recursion_through_a_pointer_is_named_with_its_calls() {
    // RU-18: `rule` calls `apply`, which calls through a pointer what may be `rule`; `apply` also
    // reaches `leaf` that way, which is no part of the cycle, as `rule` and `other` do. The refusal names
    // the cycle's functions and `apply`, whose call it is, and says what a call through a pointer
    // counts as. Catches a refusal that leaves the user to look for a call that names no function,
    // or that blames a function outside the cycle.
    let mut graph = graph(
        &[
            ("a", "rules::apply"),
            ("b", "rules::rule"),
            ("c", "rules::leaf"),
            ("d", "rules::other"),
        ],
        &[(1, 0), (0, 1), (0, 2), (1, 2), (3, 2)],
    );
    graph.through_pointers = vec![(0, 1), (0, 2), (1, 2), (3, 2)];
    assert_eq!(
        refusals(Vec::new(), &graph),
        [
            "rules::apply, rules::rule call each other: a Rust POU's code calls nothing that calls \
             it again (specification 48 RU-18). A call through a function pointer, here in \
             rules::apply, counts as a call of every function of its types: name the function that \
             is meant by a `match` or a generic parameter"
        ]
    );
}

#[test]
fn target_math_is_named_outside_the_program_library() {
    // RU-17: the program library computes with its own pure-Rust `libm`; any other caller of the
    // target's `sin` is named, with the function it calls. Catches a caller the check misses and
    // the program library refused.
    let found = target_math(&graph(
        &[
            ("a", "rules::wave"),
            ("b", "trust_plc_lib::math::sin"),
            ("sin", "sin"),
            ("sqrt", "sqrt"),
        ],
        &[(0, 2), (1, 2), (0, 3)],
    ));
    assert_eq!(found, [("rules::wave".to_string(), "sin".to_string())]);
}

#[test]
fn a_webassembly_modules_writable_segments_name_their_statics() {
    // RU-13 on the WebAssembly target (specification 44 §4.4): the linker's map names each piece of
    // the module's data after its section and its symbol, so a piece of `.data`, `.bss`, `.tdata` or
    // `.tbss`, and `.data.rel.ro`, which a CPU's module places in `.data`, is a `static` that
    // changes, named without its hash; read-only data is none. Catches a check that lets a
    // zero-initialized `static` (`.bss`) or one in a section of its own name through, or refuses a
    // constant table (`.rodata`).
    let calls = "_ZN5rules5CALLS17h0123456789abcdefE";
    for (segment, section) in [
        (format!(".bss.{calls}"), ".bss"),
        (format!(".data.{calls}"), ".data"),
        (format!(".data.rel.ro.{calls}"), ".data"),
        (format!(".tdata.{calls}"), ".tdata"),
        (format!(".tbss.{calls}"), ".tbss"),
    ] {
        assert_eq!(
            wasm_changing_static(&segment),
            Some(("rules::CALLS".to_string(), section.to_string())),
            "{segment}"
        );
    }
    for whole in [".tdata", ".counters"] {
        assert_eq!(
            wasm_changing_static(whole),
            Some((whole.to_string(), whole.to_string()))
        );
    }
    for segment in [
        format!(".rodata.{calls}"),
        ".rodata".to_string(),
        ".rodata..Lanon.1".to_string(),
    ] {
        assert_eq!(wasm_changing_static(&segment), None, "{segment}");
    }
}
