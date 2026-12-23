//! The rules of Rust in the scan that the build checks on the linked module (specification 48
//! §9.4, RU-45): no `static` that changes (RU-13), no recursion through Rust (RU-18) and no
//! function of the target's library whose results differ from device to device (RU-17). Each
//! refusal names the `static` or the functions; the panic machinery has its own check
//! (`panics`). A CPU's module is an ELF file, whose symbols name the statics; a WebAssembly
//! module names them by its data segments (`wasm`), and the call graph is read from either.

use object::{Object, ObjectSection, ObjectSymbol};

use super::call_graph::{demangled, CallGraph, Function};
use super::pointer_calls::PointerCalls;
use super::NativeError;

/// The writable data sections, where only a `static` that changes lies: the generated code keeps
/// every value in the program's areas (specification 44 §7.1).
const WRITABLE: [&str; 4] = [".data", ".bss", ".tdata", ".tbss"];

/// The functions of a target's C library whose results IEEE 754 does not fix, so that they differ
/// between libraries and devices (RU-17). Those it rounds exactly (`sqrt`, `fma`, `floor`, `fmod`
/// and the rest) give one result everywhere and are not among them.
const INEXACT: [&str; 54] = [
    "acos", "acosf", "acosh", "acoshf", "asin", "asinf", "asinh", "asinhf", "atan", "atanf",
    "atan2", "atan2f", "atanh", "atanhf", "cbrt", "cbrtf", "cos", "cosf", "cosh", "coshf", "erf",
    "erff", "erfc", "erfcf", "exp", "expf", "exp2", "exp2f", "expm1", "expm1f", "hypot", "hypotf",
    "lgamma", "lgammaf", "log", "logf", "log10", "log10f", "log1p", "log1pf", "log2", "log2f",
    "pow", "powf", "sin", "sinf", "sinh", "sinhf", "tan", "tanf", "tanh", "tanhf", "tgamma",
    "tgammaf",
];

/// Whether `raw`, a symbol of the module, is a function of the target's library that RU-17 refuses.
pub(super) fn is_inexact_math(raw: &str) -> bool {
    INEXACT.contains(&raw)
}

/// Whether `function` is the program's generated code, whose recursion is Structured Text's own
/// (specification 44 §6.4): the generated crate's functions and its entry points, whose symbols are
/// no Rust names.
pub(super) fn is_generated(function: &Function) -> bool {
    function.name.starts_with("trust_module::") || function.raw.starts_with("trust_entry")
}

/// What a linked module whose changing statics are `statics` (each its name and section) and
/// whose call graph is `graph` breaks of RU-13, RU-17 and RU-18, each a line that names the
/// `static` or the functions; none for a module that keeps them.
pub(super) fn refusals(statics: Vec<(String, String)>, graph: &CallGraph) -> Vec<String> {
    let mut lines = statics
        .into_iter()
        .map(|(name, section)| {
            format!(
                "the `static` {name} changes (it lies in {section}): a Rust POU keeps its state in \
                 the program's areas, its instance's variables (specification 48 RU-13)"
            )
        })
        .collect::<Vec<_>>();
    for (cycle, by_pointer) in rust_cycles(graph) {
        let calls = match cycle.as_slice() {
            [one] => format!("{one} calls itself"),
            many => format!("{} call each other", many.join(", ")),
        };
        let pointers = if by_pointer.is_empty() {
            String::new()
        } else {
            format!(
                ". A call through a function pointer, here in {}, counts as a call of every \
                 function of its types: name the function that is meant by a `match` or a generic \
                 parameter",
                by_pointer.join(", ")
            )
        };
        lines.push(format!(
            "{calls}: a Rust POU's code calls nothing that calls it again (specification 48 \
             RU-18){pointers}"
        ));
    }
    for (caller, callee) in target_math(graph) {
        lines.push(format!(
            "{caller} calls the target's `{callee}`, whose results differ from device to device: \
             use `trust_plc::math`, which gives one result everywhere (specification 48 RU-17)"
        ));
    }
    lines
}

/// Check the final CPU module before it can be written to a program image (48 RU-45).
pub(super) fn check_elf(
    elf: &[u8],
    target: super::Target,
    pointer_calls: Option<&PointerCalls>,
    krate: &super::rust_pous::RustCrate,
) -> Result<(), NativeError> {
    let graph = super::call_graph::read(elf, target, pointer_calls)?;
    check(changing_statics(elf)?, &graph, krate)
}

/// Refuses a linked module, with the statics `statics` that change and the call graph `graph`,
/// that can panic or breaks RU-13, RU-17 or RU-18, before it can be written to a program image
/// (48 RU-45): the CPU's module and the WebAssembly target's alike.
pub(super) fn check(
    statics: Vec<(String, String)>,
    graph: &CallGraph,
    krate: &super::rust_pous::RustCrate,
) -> Result<(), NativeError> {
    let calls = super::panics::panic_calls(graph);
    if !calls.is_empty() {
        return Err(NativeError::Module(super::rust_pous::panic_refusal(
            krate, &calls,
        )));
    }
    let broken = refusals(statics, graph);
    if !broken.is_empty() {
        return Err(NativeError::Module(format!(
            "the module breaks the rules of Rust in the scan (specification 48 §9.4):\n  - {}",
            broken.join("\n  - ")
        )));
    }
    Ok(())
}

/// The `static` and the section of a WebAssembly data segment named `segment`, when it is a
/// writable one: the build links each `static` into a segment of its own, named after its section
/// and its symbol (`.bss._ZN…E`), and places `.data.rel.ro` in `.data` as a CPU's module does.
pub(super) fn wasm_changing_static(segment: &str) -> Option<(String, String)> {
    let (section, symbol) = [
        (".data.rel.ro.", ".data"),
        (".data.", ".data"),
        (".bss.", ".bss"),
        (".tdata.", ".tdata"),
        (".tbss.", ".tbss"),
    ]
    .into_iter()
    .find_map(|(prefix, section)| Some((section, segment.strip_prefix(prefix)?)))
    .or_else(|| WRITABLE.contains(&segment).then_some((segment, segment)))?;
    Some((demangled(symbol), section.to_string()))
}

/// The symbols that lie in a writable data section, each with its section, demangled.
fn changing_statics(elf: &[u8]) -> Result<Vec<(String, String)>, NativeError> {
    let file = object::File::parse(elf).map_err(|error| NativeError::Module(error.to_string()))?;
    let mut found: Vec<(String, String)> = Vec::new();
    for symbol in file.symbols() {
        // A `static`'s symbol has its size; the linker's own markers (`__bss_start`) have none.
        if !matches!(
            symbol.kind(),
            object::SymbolKind::Data | object::SymbolKind::Tls
        ) || symbol.size() == 0
        {
            continue;
        }
        let Some(section) = symbol
            .section_index()
            .and_then(|index| file.section_by_index(index).ok())
        else {
            continue;
        };
        let Ok(section) = section.name() else {
            continue;
        };
        if !WRITABLE.contains(&section) {
            continue;
        }
        let Ok(raw) = symbol.name() else { continue };
        if raw.is_empty() {
            continue;
        }
        let entry = (demangled(raw), section.to_string());
        if !found.contains(&entry) {
            found.push(entry);
        }
    }
    Ok(found)
}

/// The cycles of `graph` that pass through a function that is not the generated code's, each as
/// its functions' names in their addresses' order, the cycles in the order of their first
/// functions; and the names of those that call another one of the cycle only through a pointer.
fn rust_cycles(graph: &CallGraph) -> Vec<(Vec<String>, Vec<String>)> {
    let names = |functions: &[usize]| {
        functions
            .iter()
            .map(|function| graph.functions[*function].name.clone())
            .collect::<Vec<_>>()
    };
    super::call_graph::cycles(graph)
        .into_iter()
        .filter(|cycle| {
            cycle
                .iter()
                .any(|function| !is_generated(&graph.functions[*function]))
        })
        .map(|cycle| {
            let by_pointer: Vec<usize> = cycle
                .iter()
                .copied()
                .filter(|function| {
                    graph
                        .through_pointers
                        .iter()
                        .any(|(caller, callee)| caller == function && cycle.contains(callee))
                })
                .collect();
            (names(&cycle), names(&by_pointer))
        })
        .collect()
}

/// The calls of the target library's inexact functions from outside the program library, which
/// computes with its own pure-Rust `libm`: each caller's name and the function it calls.
fn target_math(graph: &CallGraph) -> Vec<(String, String)> {
    let mut calls: Vec<(String, String)> = Vec::new();
    for &(caller, callee) in &graph.edges {
        let (caller, callee) = (&graph.functions[caller], &graph.functions[callee]);
        if !is_inexact_math(&callee.raw) || caller.name.starts_with("trust_plc_lib::") {
            continue;
        }
        let call = (caller.name.clone(), callee.raw.clone());
        if !calls.contains(&call) {
            calls.push(call);
        }
    }
    calls
}

#[cfg(test)]
#[path = "module_rules_tests.rs"]
mod tests;
