//! The module's rules for Rust code (specification 48 RU-13, RU-17, RU-18, RU-45) on call graphs
//! written by hand; the end-to-end refusals of a built project are
//! `tests/native_rust_module_rules.rs`'s.

use super::super::call_graph::{CallGraph, Function};
use super::super::library_crates::LibraryCrate;
use super::super::pointer_calls::PointerCalls;
use super::{
    address_refusal, check, is_inexact_math, refusals, rust_cycles, target_math, wasm_writable,
    RustCode, WritableData,
};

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
        names: names
            .iter()
            .zip(0..)
            .map(|((raw, _), index)| ((*raw).to_string(), index))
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
    // generated code and of `recurse`, through which its calls of itself pass, is Structured Text's
    // bounded recursion (specification 44 §6.4). Catches a check that misses a function calling
    // itself or two calling each other, that refuses Structured Text's recursion, that takes a Rust
    // function's for one because it counts its depth too, or that takes a crate for the entry
    // points because its name begins like theirs.
    let found = rust_cycles(&graph(
        &[
            ("trust_entry_p0", "trust_entry_p0"),
            ("a", "trust_module::f_FACT"),
            ("b", "rules::fib"),
            ("c", "rules::ping"),
            ("d", "rules::pong"),
            ("e", "rules::leaf"),
            ("f", "trust_entry_rules::fib"),
            ("g", "trust_plc_abi::module::recurse::<i32>"),
            ("h", "rules::deep"),
            ("i", "trust_plc_abi::module::recurse::<u8>"),
        ],
        &[
            (0, 1),
            (1, 7),
            (7, 1),
            (8, 9),
            (9, 8),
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
            (
                vec![
                    "rules::deep".to_string(),
                    "trust_plc_abi::module::recurse::<u8>".to_string()
                ],
                vec![]
            ),
        ]
    );
}

#[test]
fn a_recursion_through_a_pointer_is_named_with_its_calls() {
    // RU-18: `rule` calls `apply`, which calls through a pointer what may be `rule`; `apply` also
    // reaches `leaf` that way, which is no part of the cycle, as `rule` and `other` do. The refusal names
    // the cycle's functions and `apply`, whose call it is, and says what a call through a pointer
    // counts as. Every function is named with its library (RU-45). Catches a refusal that leaves the user
    // to look for a call that names no function, or that blames a function outside the cycle.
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
        refusals(Vec::new(), &graph, |name| format!("{name} of the library Press")),
        [
            "rules::apply of the library Press, rules::rule of the library Press call each other: a \
             program's Rust code calls nothing that calls it again (specification 48 RU-18). A call \
             through a function pointer, here in rules::apply of the library Press, counts as a call of \
             every function of its types: name the function that is meant by a `match` or a generic \
             parameter"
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
        assert_eq!(wasm_writable(&segment), Some((calls, section)), "{segment}");
    }
    for whole in [".tdata", ".counters"] {
        assert_eq!(wasm_writable(whole), Some((whole, whole)));
    }
    for segment in [
        format!(".rodata.{calls}"),
        ".rodata".to_string(),
        ".rodata..Lanon.1".to_string(),
    ] {
        assert_eq!(wasm_writable(&segment), None, "{segment}");
    }
}

#[test]
fn a_constant_with_addresses_is_no_static_that_changes() {
    // RU-13: in a writable section lie the statics that change and the constants that hold addresses, a
    // `static` of texts among them, which changes as little as a `const`: the compiler names it as a
    // constant, `.L…`, or its LLVM code says that it is one. Catches the words "the `static` … changes"
    // for a table that nothing changes (checklist G900).
    let calls = PointerCalls {
        address_constants: ["_ZN5rules5NAMES17h0123456789abcdefE".to_string()].into(),
        ..PointerCalls::default()
    };
    let mut written = WritableData::default();
    written.note(".Lanon.5f3a.2", ".data", None);
    assert!(written.addresses && written.statics.is_empty());

    let mut written = WritableData::default();
    written.note("_ZN5rules5NAMES17h0123456789abcdefE", ".data", Some(&calls));
    assert!(written.addresses && written.statics.is_empty());

    let mut written = WritableData::default();
    written.note("_ZN5rules5CALLS17h0123456789abcdefE", ".data", Some(&calls));
    assert!(!written.addresses);
    let changing = ("rules::CALLS".to_string(), ".data".to_string());
    assert_eq!(written.statics, [changing]);
}

#[test]
fn a_constant_with_addresses_names_whose_code_uses_it() {
    // RU-13: `f_LENGTH` reads a table of texts, and `write!` in `f_WRITTEN` has `core::fmt::write` use the
    // table of a `dyn Write`, which the compiler may put into a function that calls it. The refusal names
    // both POUs and neither the standard library nor `f_NAMED`, which uses no such constant. Catches a
    // refusal that names one of the two only, and one that blames `core`.
    let graph = graph(
        &[
            ("length", "trust_module::f_LENGTH"),
            ("written", "trust_module::f_WRITTEN"),
            ("named", "trust_module::f_NAMED"),
            ("write", "core::fmt::write"),
            ("pad", "<core::fmt::Formatter>::pad_integral"),
        ],
        &[(1, 4), (4, 3), (2, 0)],
    );
    let users = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    let rust = RustCode {
        project: None,
        libraries: &[],
        families: &[],
    };
    let refused = address_refusal(&users(&["length", "write", "left out"]), &graph, rust);
    let refused = refused.expect("a line");
    assert!(
        refused.contains(
            "Used by the function trust_module::f_LENGTH, the function trust_module::f_WRITTEN: choose"
        ),
        "{refused}"
    );
    assert_eq!(address_refusal(&users(&["left out"]), &graph, rust), None);
}

#[test]
fn a_refusal_names_the_library_whose_code_breaks_a_rule() {
    // RU-13, RU-17, RU-18 and RU-45: a function or a `static` of a library's crate, whose name in
    // Rust is `tally_native`, is named with the library, also when its path begins in a type of the
    // crate; one of the project's crate `rules` is not, whatever its own names are. Catches a refusal
    // that leaves the user to guess whose code it is, and one that blames the library for the
    // project's code.
    let libraries = [LibraryCrate {
        library: "Tally".into(),
        folder: "libraries/tally/native".into(),
        label: "libraries/tally/native".into(),
        project: "".into(),
        sources: "libraries/tally/src".into(),
        package: "tally-native".into(),
        name: "tally_native".into(),
        families: Vec::new(),
    }];
    let rust = RustCode {
        project: None,
        libraries: &libraries,
        families: &[],
    };
    let statics = [
        "<tally_native::Counters as trust_plc::family::Family>::exchange::CALLS",
        "rules::tally_native::CALLS",
        "rules_tally_native::CALLS",
        "tally_native_rules::CALLS",
    ];
    let statics = statics.map(|name| (name.to_string(), ".bss".to_string()));
    let calls = graph(
        &[
            ("fib", "tally_native::fib"),
            ("own", "rules::own"),
            ("sin", "sin"),
        ],
        &[(0, 0), (1, 1), (0, 2), (1, 2)],
    );
    let written = WritableData {
        statics: statics.to_vec(),
        addresses: false,
    };
    let refused = check(written, &calls, None, rust)
        .expect_err("the module breaks the rules")
        .to_string();
    let lines: Vec<&str> = refused.lines().skip(1).collect();
    let begins = [
        "  - the `static` <tally_native::Counters as trust_plc::family::Family>::exchange::CALLS of \
         the library Tally changes (it lies in .bss)",
        "  - the `static` rules::tally_native::CALLS changes",
        "  - the `static` rules_tally_native::CALLS changes",
        "  - the `static` tally_native_rules::CALLS changes",
        "  - tally_native::fib of the library Tally calls itself",
        "  - rules::own calls itself",
        "  - tally_native::fib of the library Tally calls the target's `sin`",
        "  - rules::own calls the target's `sin`",
    ];
    assert_eq!(lines.len(), begins.len(), "{refused}");
    for (line, begin) in lines.iter().zip(begins) {
        assert!(line.starts_with(begin), "{line}\n{begin}");
    }
}
