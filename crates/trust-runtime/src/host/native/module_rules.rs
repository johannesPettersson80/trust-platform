//! The rules of Rust in the scan that the build checks on the linked module (specification 48
//! §9.4, RU-45): no `static` that changes (RU-13), no recursion through Rust (RU-18) and no
//! function of the target's library whose results differ from device to device (RU-17). Each
//! refusal names the `static` or the functions; the panic machinery has its own check
//! (`panics`). A CPU's module is an ELF file, whose symbols name the statics; a WebAssembly
//! module's are named by the linker's map (`wasm`), and the call graph is read from either.

use object::{Object, ObjectSection, ObjectSymbol};

use super::call_graph::{demangled, CallGraph, Function};
use super::library_crates::LibraryCrate;
use super::library_families::ProgramFamily;
use super::library_layer;
use super::pointer_calls::PointerCalls;
use super::rust_pous::{self, RustCrate};
use super::NativeError;

/// The Rust code that a module holds beside the generated code and the program library.
#[derive(Clone, Copy)]
pub(super) struct RustCode<'c> {
    /// The project's crate, when it declares Rust POUs.
    pub(super) project: Option<&'c RustCrate>,
    /// The libraries' crates.
    pub(super) libraries: &'c [LibraryCrate],
    /// Their block families that the program has instances of.
    pub(super) families: &'c [ProgramFamily<'c>],
}

impl RustCode<'_> {
    /// The function or `static` `name` as a message names it: with its library, when it is of a
    /// library's crate, or with each that it can be of when their crates have one name.
    pub(super) fn named(&self, name: &str) -> String {
        let krates = self
            .libraries
            .iter()
            .filter(|krate| is_of(name, &krate.name));
        let libraries: Vec<_> = krates.map(|krate| krate.library.as_str()).collect();
        if libraries.is_empty() {
            return name.to_string();
        }
        format!("{name} of the library {}", libraries.join(" or "))
    }
}

/// Whether the path `name` of a function or a `static` begins in the crate `krate`, or in a type of it
/// (`<krate::Type as …>::function`).
fn is_of(name: &str, krate: &str) -> bool {
    name.match_indices(krate).any(|(start, _)| {
        name[start + krate.len()..].starts_with("::")
            && !name[..start]
                .ends_with(|before: char| before.is_alphanumeric() || "_:".contains(before))
    })
}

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
/// `static` or the functions as `named` does; none for a module that keeps them.
fn refusals(
    statics: Vec<(String, String)>,
    graph: &CallGraph,
    named: impl Fn(&str) -> String,
) -> Vec<String> {
    let mut lines = statics
        .into_iter()
        .map(|(name, section)| {
            let name = named(&name);
            format!(
                "the `static` {name} changes (it lies in {section}): a Rust POU keeps its state in \
                 its instance's variables and a block family in its records, in the program's areas \
                 (specification 48 RU-13, RU-94)"
            )
        })
        .collect::<Vec<_>>();
    let all = |functions: &[String]| -> Vec<String> {
        let functions = functions.iter();
        functions.map(|function| named(function)).collect()
    };
    for (cycle, by_pointer) in rust_cycles(graph) {
        let (cycle, by_pointer) = (all(&cycle), all(&by_pointer));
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
            "{calls}: a program's Rust code calls nothing that calls it again (specification 48 \
             RU-18){pointers}"
        ));
    }
    for (caller, callee) in target_math(graph) {
        let caller = named(&caller);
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
    rust: RustCode<'_>,
) -> Result<(), NativeError> {
    let graph = super::call_graph::read(elf, target, pointer_calls)?;
    check(changing_statics(elf)?, &graph, rust)
}

/// Refuses a linked module, with the statics `statics` that change and the call graph `graph`,
/// that can panic or breaks RU-13, RU-17 or RU-18, before it can be written to a program image
/// (48 RU-45): the CPU's module and the WebAssembly target's alike.
pub(super) fn check(
    statics: Vec<(String, String)>,
    graph: &CallGraph,
    rust: RustCode<'_>,
) -> Result<(), NativeError> {
    let calls = super::panics::panic_calls(graph);
    if !calls.is_empty() {
        let pou = |function: &str| rust_pous::pou_named(rust.project?, function);
        let who = |function: &str| {
            library_layer::part_named(function, rust.families)
                .or_else(|| pou(function))
                .unwrap_or_else(|| format!("the function {}", rust.named(function)))
        };
        return Err(NativeError::Module(super::panics::refusal(&calls, who)));
    }
    let broken = refusals(statics, graph, |name| rust.named(name));
    if !broken.is_empty() {
        return Err(NativeError::Module(format!(
            "the module breaks the rules of Rust in the scan (specification 48 §9.4):\n  - {}",
            broken.join("\n  - ")
        )));
    }
    Ok(())
}

/// The `static` and the section of the piece `piece` of a WebAssembly module's data, named after
/// its section and its symbol (`.bss._ZN…E`), unless it is read-only. `.data.rel.ro` lies in
/// `.data`, as in a CPU's module.
pub(super) fn wasm_changing_static(piece: &str) -> Option<(String, String)> {
    if piece == ".rodata" || piece.starts_with(".rodata.") {
        return None;
    }
    let (section, symbol) = [
        (".data.rel.ro.", ".data"),
        (".data.", ".data"),
        (".bss.", ".bss"),
        (".tdata.", ".tdata"),
        (".tbss.", ".tbss"),
    ]
    .into_iter()
    .find_map(|(prefix, section)| Some((section, piece.strip_prefix(prefix)?)))
    .unwrap_or((piece, piece));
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

/// The cycles of `graph` that pass through a function that is neither the generated code's nor the
/// one that counts its call depth, each as its functions' names in their addresses' order, the cycles in the order of their first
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
            let mut functions = cycle.iter().map(|function| &graph.functions[*function]);
            functions.any(|function| !is_generated(function) && !function.takes_call_depth())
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
