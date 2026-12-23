//! The call graph of a linked module (specification 44 §8.5, §8.6; specification 48 RU-45): its
//! functions, each with its raw and its demangled name, and the calls between them: the direct ones,
//! read from the call relocations the link keeps (`--emit-relocs`), and those through pointers, which
//! the module's LLVM code gives (`pointer_calls`). The stack bound (`stack`) and the checks of a
//! module with Rust code read it: where it can panic, where it recurses, and what it calls of the
//! target's library.

use std::collections::{BTreeSet, HashMap};

use object::{Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget};
use trust_runtime_core::native::image::Target;

use super::pointer_calls::PointerCalls;
use super::NativeError;

/// A function of the module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Function {
    /// Its first address.
    pub(super) start: u64,
    /// The address after its last.
    pub(super) end: u64,
    /// Its symbol as the module names it.
    pub(super) raw: String,
    /// Its name as Rust writes it, without the hash of its crate.
    pub(super) name: String,
    /// Whether it is Thumb code, which its symbol's lowest bit says on an ARM target.
    pub(super) thumb: bool,
}

impl Function {
    /// Whether it is an instance of the interface crate's `recurse`, through which every turn of a
    /// recursion of Structured Text passes (specification 44 §6.4).
    pub(super) fn takes_call_depth(&self) -> bool {
        self.name.starts_with("trust_plc_abi::module::recurse")
    }

    /// Whether it is a function of Rust's standard library, or of a type of it.
    fn is_standard(&self) -> bool {
        let name = self.name.trim_start_matches('<');
        name.starts_with("core::") || name.starts_with("alloc::")
    }
}

/// The functions of a module, by their addresses, and the calls between them, each once.
#[derive(Clone, Debug, Default)]
pub(super) struct CallGraph {
    pub(super) functions: Vec<Function>,
    /// The position in `functions` of each name that a function has: in the module, where several
    /// that the link folded into one have one place, and in its LLVM code, by whose names the
    /// compiler's remarks give the frames.
    pub(super) names: HashMap<String, usize>,
    /// The calls: the caller's and the callee's positions in `functions`.
    pub(super) edges: Vec<(usize, usize)>,
    /// Those of `edges` that a call through a pointer can take and no direct call does.
    pub(super) through_pointers: Vec<(usize, usize)>,
}

impl CallGraph {
    /// The functions outside the standard library that are in `marked`, and those that call one of it that
    /// is, directly or through others of it, by their positions: whose code it is that a function of the
    /// standard library stands for.
    pub(super) fn outside_the_standard_library(
        &self,
        marked: impl IntoIterator<Item = usize>,
    ) -> BTreeSet<usize> {
        let standard = |function: usize| self.functions[function].is_standard();
        let (mut inside, mut outside): (BTreeSet<usize>, BTreeSet<usize>) =
            marked.into_iter().partition(|&function| standard(function));
        let mut new: Vec<usize> = inside.iter().copied().collect();
        while let Some(called) = new.pop() {
            for &(caller, _) in self.edges.iter().filter(|(_, callee)| *callee == called) {
                if !standard(caller) {
                    outside.insert(caller);
                } else if inside.insert(caller) {
                    new.push(caller);
                }
            }
        }
        outside
    }

    /// Adds the calls of the module's LLVM code, `calls`, and the names that it alone gives the
    /// module's functions. The link leaves a function out that nothing uses, and so its calls.
    ///
    /// # Errors
    ///
    /// [`NativeError::Module`] when the module holds a function that its LLVM code does not, other
    /// than the target's builtins, which take no part in the link-time optimization and call
    /// nothing through a pointer: what that function calls is not known.
    pub(super) fn add_calls(&mut self, calls: &PointerCalls) -> Result<(), NativeError> {
        if let Some(unknown) = self.functions.iter().find(|function| {
            // The builtins that Rust code does not hold and the linker's own functions have names
            // that are not Rust's, as only the generated code's entry points have in the module.
            let builtin = function.name.starts_with("compiler_builtins::")
                || (function.name == function.raw && !super::module_rules::is_generated(function));
            !builtin && !calls.defined.contains_key(&function.raw)
        }) {
            return Err(NativeError::Module(format!(
                "the module holds {}, which its LLVM code does not, so the build does not know \
                 what it calls (specification 44 §8.5)",
                unknown.name
            )));
        }
        for (name, own) in &calls.defined {
            if let Some(&position) = self.names.get(name) {
                self.names.entry(own.clone()).or_insert(position);
            }
        }
        let position = |name: &String| self.names.get(name).copied();
        for (made, through_pointers) in [(&calls.direct, false), (&calls.reached, true)] {
            for (caller, callees) in made {
                let Some(caller) = position(caller) else {
                    continue;
                };
                for callee in callees.iter().filter_map(position) {
                    if self.edges.contains(&(caller, callee)) {
                        continue;
                    }
                    self.edges.push((caller, callee));
                    if through_pointers {
                        self.through_pointers.push((caller, callee));
                    }
                }
            }
        }
        Ok(())
    }
}

/// The call graph of the linked module `elf` built for `target`, with the calls `pointer_calls` of its
/// LLVM code, which the build of a module without Rust code of a project does not read; an empty graph
/// for a module without code.
///
/// # Errors
///
/// [`NativeError::Module`] for a module whose symbols or relocations do not read, or whose LLVM
/// code is not its own.
pub(super) fn read(
    elf: &[u8],
    target: Target,
    pointer_calls: Option<&PointerCalls>,
) -> Result<CallGraph, NativeError> {
    let file = object::File::parse(elf).map_err(|error| NativeError::Module(error.to_string()))?;
    let Some(text) = file.section_by_name(".text") else {
        return Ok(CallGraph::default());
    };
    let mut functions: Vec<Function> = file
        .symbols()
        .filter(|symbol| symbol.kind() == object::SymbolKind::Text && symbol.size() > 0)
        .filter_map(|symbol| {
            let start = symbol.address() & !1;
            let raw = symbol.name().ok()?.to_string();
            let name = demangled(&raw);
            Some(Function {
                start,
                end: start + symbol.size(),
                raw,
                name,
                thumb: symbol.address() & 1 == 1,
            })
        })
        .collect();
    functions.sort_by_key(|function| function.start);
    functions.dedup_by_key(|function| function.start);
    let containing = |address: u64| {
        let index = functions.partition_point(|function| function.start <= address);
        index
            .checked_sub(1)
            .filter(|index| address < functions[*index].end)
    };
    let code = text
        .data()
        .map_err(|error| NativeError::Module(error.to_string()))?;
    let base = text.address();
    // The calls between the functions, from the call relocations as the stack bound reads them.
    let (kinds, displacement) = super::stack::calls(target);
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (offset, relocation) in text.relocations() {
        let RelocationFlags::Elf { r_type } = relocation.flags() else {
            continue;
        };
        if !kinds.contains(&r_type) {
            continue;
        }
        let (Some(caller), RelocationTarget::Symbol(index)) =
            (containing(offset), relocation.target())
        else {
            continue;
        };
        let Ok(symbol) = file.symbol_by_index(index) else {
            continue;
        };
        let place = if symbol.kind() == object::SymbolKind::Section {
            u64::try_from(
                i64::try_from(symbol.address()).unwrap_or(i64::MAX)
                    + relocation.addend()
                    + displacement,
            )
            .ok()
        } else if symbol.is_undefined() {
            None
        } else {
            Some(symbol.address() & !1)
        };
        let Some(callee) = place.and_then(containing) else {
            continue;
        };
        // The LLVM code says what becomes of the address of a function that it holds. Of any other
        // function, and without that code, who loads the address counts as the caller.
        if target == Target::X86_64
            && loads_an_address(code, offset.saturating_sub(base))
            && pointer_calls.is_some_and(|calls| calls.defined.contains_key(&functions[callee].raw))
        {
            continue;
        }
        if !edges.contains(&(caller, callee)) {
            edges.push((caller, callee));
        }
    }
    // A function's direct call of itself within its own section leaves no relocation, which the
    // assembler resolves; its call instruction shows it.
    for (index, function) in functions.iter().enumerate() {
        let bytes = usize::try_from(function.start.saturating_sub(base))
            .ok()
            .zip(usize::try_from(function.end.saturating_sub(base)).ok())
            .and_then(|(first, end)| code.get(first..end));
        if bytes.is_some_and(|bytes| super::self_calls::calls_itself(bytes, target, function.thumb))
            && !edges.contains(&(index, index))
        {
            edges.push((index, index));
        }
    }
    let names = file
        .symbols()
        .filter(|symbol| symbol.kind() == object::SymbolKind::Text)
        .filter_map(|symbol| {
            let function = containing(symbol.address() & !1)?;
            Some((symbol.name().ok()?.to_string(), function))
        })
        .collect();
    let mut graph = CallGraph {
        functions,
        names,
        edges,
        through_pointers: Vec::new(),
    };
    if let Some(calls) = pointer_calls {
        graph.add_calls(calls)?;
    }
    Ok(graph)
}

/// Whether the x86-64 instruction of `code` whose relocation lies at `at` puts an address into a
/// register, as `lea` does and `mov` from the global offset table: its opcode and a byte that says
/// that a distance from the instruction follows stand before the distance. Its relocation is one that
/// a call can have too.
fn loads_an_address(code: &[u8], at: u64) -> bool {
    let before = usize::try_from(at)
        .ok()
        .and_then(|at| code.get(at.checked_sub(2)?..at));
    matches!(before, Some([0x8B | 0x8D, operand]) if operand & 0xC7 == 0x05)
}

/// The cycles of `graph`: each group of functions that call one another, a function that calls
/// itself among them, as their positions in `graph.functions` in their addresses' order, the cycles
/// in the order of their first functions.
pub(super) fn cycles(graph: &CallGraph) -> Vec<Vec<usize>> {
    let mut callees: Vec<Vec<usize>> = vec![Vec::new(); graph.functions.len()];
    for &(caller, callee) in &graph.edges {
        callees[caller].push(callee);
    }
    let (group, groups) = super::stack::cycle_groups(&callees);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); groups];
    for (function, of) in group.iter().enumerate() {
        members[*of].push(function);
    }
    let mut cycles: Vec<Vec<usize>> = members
        .into_iter()
        .filter(|cycle| {
            // A group of one is a cycle only when its function calls itself.
            cycle.len() > 1
                || cycle
                    .first()
                    .is_some_and(|function| callees[*function].contains(function))
        })
        .collect();
    cycles.sort_by_key(|cycle| cycle.first().copied());
    cycles
}

/// `name` as Rust writes it, without the hash of its crate.
pub(super) fn demangled(name: &str) -> String {
    format!("{:#}", rustc_demangle::demangle(name))
}

#[cfg(test)]
#[path = "call_graph_tests.rs"]
mod tests;
