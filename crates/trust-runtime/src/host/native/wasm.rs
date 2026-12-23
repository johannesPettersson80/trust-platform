//! The WebAssembly program in a compiled image (specification 44 §4.4).
//! Only the link and extraction of the call graph differ from the CPU build.
use std::{collections::HashMap, fmt::Write as _, ops::Range};

use trust_runtime_core::native::{
    image::{CodeImage, Target},
    wasm_module,
};
use wasmparser::{ExternalKind, KnownCustom, Name, Operator, Parser, Payload, TypeRef};

use super::{
    assembly::Linked,
    call_graph::{demangled, CallGraph, Function},
    code_owners::SizedFunction,
    library_layer::RECORDS_SECTION,
    module::Module,
    module_rules::{self, RustCode},
    panics,
    pointer_calls::PointerCalls,
    stack::Chains,
    stack_frames, NativeError,
};

/// An entry name is independent of the program's spelling and the linker's function order.
pub(super) fn export_entries(source: &mut String, entries: &[String]) {
    for (i, entry) in entries.iter().enumerate() {
        let _ = writeln!(
            source,
            "#[allow(unsafe_code)] #[unsafe(no_mangle)] pub extern \"C\" fn trust_entry_{i}(cx: *mut Cx) -> u32 {{ {entry}(cx.cast()) }}"
        );
    }
}

/// The linked module of a program as the image's code, with what the image says of it. A module that
/// holds the Rust code `rust`, given with the linker's map of the module, keeps the rules of Rust in
/// the scan, checked as on a CPU (specification 48 §9.4).
pub(super) fn linked(
    mut bytes: Vec<u8>,
    symbols: &[String],
    remarks: &str,
    pointer_calls: Option<&PointerCalls>,
    rust: Option<(RustCode<'_>, &str)>,
) -> Result<Linked, NativeError> {
    let Read {
        mut graph,
        exports,
        names,
        records,
        data,
        sizes,
    } = read(&bytes)?;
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
        Some((rust, map)) => {
            let statics = data_pieces(map, data)?
                .into_iter()
                .filter_map(module_rules::wasm_changing_static)
                .collect();
            module_rules::check(statics, &graph, rust)?;
        }
        None if !panics::panic_calls(&graph).is_empty() => {
            return Err(NativeError::Module(
                "the WebAssembly program can panic".into(),
            ));
        }
        None => {}
    }

    let mut entered = Vec::new();
    for (i, symbol) in symbols.iter().enumerate() {
        let entry = format!("trust_entry_{i}");
        let index = exports
            .get(&entry)
            .ok_or_else(|| NativeError::Module(format!("missing WebAssembly export {entry}")))?;
        entered.push((symbol, *index as usize));
    }
    let functions = graph.functions.iter().zip(sizes);
    let functions = functions.map(|(function, bytes)| SizedFunction {
        name: function.name.clone(),
        bytes,
    });
    let functions = functions.collect();
    let mut chains = Chains::of_graph(graph, Target::Wasm, &stack_frames(remarks))?;
    // The kernel calls the exported function, which calls the entry.
    for (symbol, function) in entered {
        chains.name(symbol, function);
    }
    let (section, content) = records.unwrap_or_default();
    let records = bytes[content].to_vec();
    // The program carries the image's symbol tables, and its tables the sizes of the records. Remove the
    // linker's sections only after the same panic, recursion and budget checks as on a computer, the
    // later one first.
    let (first, second) = if section.start < names.start {
        (section, names)
    } else {
        (names, section)
    };
    bytes.drain(second);
    bytes.drain(first);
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
    Ok(Linked {
        module: Module { code, entries },
        chains,
        records,
        functions,
    })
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
struct Read {
    /// Its direct calls between its functions, named by its name section.
    graph: CallGraph,
    /// Its exported functions by name.
    exports: HashMap<String, u32>,
    /// The bytes of its name section, which the image leaves out.
    names: Range<usize>,
    /// The bytes of its section [`RECORDS_SECTION`], which the image leaves out too, and those of the
    /// section's content; none for a module without library code.
    records: Option<(Range<usize>, Range<usize>)>,
    /// Whether it has data.
    data: bool,
    /// The bytes of each function's code, by its index.
    sizes: Vec<u64>,
}

fn read(bytes: &[u8]) -> Result<Read, NativeError> {
    let mut graph = CallGraph::default();
    let mut exports = HashMap::new();
    let mut previous_end = 8;
    let mut symbols = None;
    let mut records = None;
    let mut sizes = Vec::new();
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
                        graph.edges.push((sizes.len(), function_index as usize));
                    }
                }
                sizes.push(body.range().len() as u64);
            }
            Payload::CustomSection(custom) if custom.name() == RECORDS_SECTION => {
                records = Some((start..previous_end, custom.data_offset()..previous_end));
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
    let count = sizes.len();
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
    Ok(Read {
        graph,
        exports,
        names: symbols,
        records,
        data,
        sizes,
    })
}

#[cfg(test)]
#[path = "wasm_tests.rs"]
mod tests;
