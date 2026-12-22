//! The WebAssembly program in a compiled image (specification 44 §4.4).
//! Only the link and extraction of the call graph differ from the CPU build.
use std::{collections::HashMap, fmt::Write as _};

use trust_runtime_core::native::{
    image::{CodeImage, Target},
    wasm_module,
};
use wasmparser::{ExternalKind, KnownCustom, Name, Operator, Parser, Payload, TypeRef};

use super::{
    call_graph::{demangled, CallGraph, Function},
    module::Module,
    module_rules, panics,
    pointer_calls::PointerCalls,
    rust_pous::RustCrate,
    stack, stack_frames, NativeError,
};

/// An entry name is independent of the program's spelling and the linker's function order.
pub(super) fn export_entries(source: &mut String, entries: &[String]) {
    for (i, entry) in entries.iter().enumerate() {
        let _ = writeln!(
            source,
            "#[allow(unsafe_code)] #[unsafe(no_mangle)] pub extern \"C\" fn trust_entry_{i}(cx: *mut Cx) -> u32 {{ {entry}(cx) }}"
        );
    }
}

/// The linked module of a program as the image's code, and its stack bound. A module that holds the
/// project's crate, `rust` with the linker's map of the module, keeps the rules of Rust in the
/// scan, checked as on a CPU (specification 48 §9.4).
pub(super) fn linked(
    mut bytes: Vec<u8>,
    symbols: &[String],
    remarks: &str,
    pointer_calls: Option<&PointerCalls>,
    rust: Option<(&RustCrate, &str)>,
) -> Result<(Module, stack::StackFigure), NativeError> {
    let Linked {
        mut graph,
        exports,
        names,
        data,
    } = calls(&bytes)?;
    // A function's position is its index, by its own name and by those it is exported under: of two
    // entries with one body, the name section has one name.
    let named = graph
        .functions
        .iter()
        .map(|function| &function.raw)
        .zip(0..);
    let exported = exports.iter().map(|(name, index)| (name, *index as usize));
    graph.names = named
        .chain(exported)
        .map(|(name, index)| (name.clone(), index))
        .collect();
    if let Some(calls) = pointer_calls {
        graph.add_calls(calls)?;
    }
    match rust {
        Some((krate, map)) => {
            let statics = data_pieces(map, data)?
                .into_iter()
                .filter_map(module_rules::wasm_changing_static)
                .collect();
            module_rules::check(statics, &graph, krate)?;
        }
        None if !panics::panic_calls(&graph).is_empty() => {
            return Err(NativeError::Module(
                "the WebAssembly program can panic".into(),
            ));
        }
        None => {}
    }

    let entries: Vec<_> = (0..symbols.len())
        .map(|i| format!("trust_entry_{i}"))
        .collect();
    if let Some(missing) = entries.iter().find(|entry| !exports.contains_key(*entry)) {
        return Err(NativeError::Module(format!(
            "missing WebAssembly export {missing}"
        )));
    }
    let frames = stack_frames(remarks);
    let figure = stack::graph_bound(&graph, Target::Wasm, &frames, &entries)?;
    // The program carries the image's symbol tables. Remove the linker's names only after
    // the same panic, recursion and budget checks as on a computer.
    bytes.drain(names);
    // A WebAssembly host's runtime checks the module by these rules before it binds it
    // (specification 44 NX-18): the same code here, so that it never refuses an image this build
    // accepted.
    let count = u32::try_from(symbols.len())
        .map_err(|_| NativeError::Image("too many program entries".into()))?;
    wasm_module::inspect(&bytes, count).map_err(|reason| {
        NativeError::Module(format!(
            "a WebAssembly host would refuse the program: {reason}"
        ))
    })?;
    let size = u32::try_from(bytes.len())
        .ok()
        .and_then(|n| n.checked_next_multiple_of(16))
        .ok_or_else(|| NativeError::Image("WebAssembly program too large".into()))?;
    let code = CodeImage {
        code: bytes,
        rodata: Vec::new(),
        rodata_distance: size,
    };
    let entries = symbols.iter().cloned().zip(0u32..).collect();
    Ok((Module { code, entries }, figure))
}

/// The pieces of a WebAssembly module's data as the linker's map `map` lists them, each named after
/// its section and its `static` (`.bss._ZN…E`): the linker joins the data of a
/// position-independent module into one segment, so the module itself does not name them
/// (specification 44 §4.4). A piece's line begins with its address and ends with
/// `<file>:(<name>)`; what is no data has the address `-`. A map that names nothing of a module that
/// has data, `data`, is refused, since a `static` that changes would go unseen.
fn data_pieces(map: &str, data: bool) -> Result<Vec<&str>, NativeError> {
    let pieces: Vec<&str> = map
        .lines()
        .filter(|line| !line.trim_start().starts_with('-'))
        .filter_map(|line| Some(line.strip_suffix(')')?.rsplit_once(":(")?.1))
        .collect();
    if data && pieces.is_empty() {
        return Err(NativeError::Module(
            "the linker's map names nothing of the WebAssembly module's data".into(),
        ));
    }
    Ok(pieces)
}

fn malformed(error: wasmparser::BinaryReaderError) -> NativeError {
    NativeError::Module(error.to_string())
}

/// What the build reads of a linked module.
struct Linked {
    /// Its direct calls between its functions, named by its name section.
    graph: CallGraph,
    /// Its exported functions by name.
    exports: HashMap<String, u32>,
    /// The bytes of its name section, which the image leaves out.
    names: std::ops::Range<usize>,
    /// Whether it has data.
    data: bool,
}

fn calls(bytes: &[u8]) -> Result<Linked, NativeError> {
    let mut graph = CallGraph::default();
    let mut exports = HashMap::new();
    let mut previous_end = 8;
    let mut symbols = None;
    let mut count = 0;
    let mut data = false;
    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload.map_err(malformed)?;
        let start = previous_end;
        if let Some((_, section)) = payload.as_section() {
            previous_end = section.end;
        }
        match payload {
            Payload::ImportSection(imports) => {
                for import in imports {
                    let import = import.map_err(malformed)?;
                    if matches!(import.ty, TypeRef::Func(_)) {
                        return Err(NativeError::Module(format!(
                            "unresolved WebAssembly function {}",
                            import.name
                        )));
                    }
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    let export = export.map_err(malformed)?;
                    if export.kind == ExternalKind::Func {
                        exports.insert(export.name.to_owned(), export.index);
                    }
                }
            }
            Payload::DataSection(section) => data = section.count() > 0,
            Payload::CodeSectionEntry(body) => {
                for op in body.get_operators_reader().map_err(malformed)? {
                    if let Operator::Call { function_index } = op.map_err(malformed)? {
                        graph.edges.push((count, function_index as usize));
                    }
                }
                count += 1;
            }
            Payload::CustomSection(custom) if custom.name() == "name" => {
                symbols = Some(start..previous_end);
                let KnownCustom::Name(names) = custom.as_known() else {
                    return Err(NativeError::Module("invalid WebAssembly names".into()));
                };
                for names in names {
                    if let Name::Function(map) = names.map_err(malformed)? {
                        for symbol in map {
                            let symbol = symbol.map_err(malformed)?;
                            let address = u64::from(symbol.index);
                            graph.functions.push(Function {
                                start: address,
                                end: address + 1,
                                raw: symbol.name.into(),
                                name: demangled(symbol.name),
                                thumb: false,
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let symbols =
        symbols.ok_or_else(|| NativeError::Module("missing WebAssembly name section".into()))?;
    if graph.functions.len() != count
        || graph
            .functions
            .iter()
            .enumerate()
            .any(|(i, f)| f.start != i as u64)
        || graph.edges.iter().any(|&(_, callee)| callee >= count)
    {
        return Err(NativeError::Module(
            "incomplete WebAssembly function table".into(),
        ));
    }
    Ok(Linked {
        graph,
        exports,
        names: symbols,
        data,
    })
}

#[cfg(test)]
#[path = "wasm_tests.rs"]
mod tests;
