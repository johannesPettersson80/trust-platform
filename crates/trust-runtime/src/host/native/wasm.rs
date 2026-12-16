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
    panics, stack, stack_frames, NativeError,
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

/// The linked module of a Structured Text program as the image's code, and its stack bound. A
/// project with Rust POUs never reaches it: the build refuses it first (specification 48 RU-04).
pub(super) fn linked(
    mut bytes: Vec<u8>,
    symbols: &[String],
    remarks: &str,
) -> Result<(Module, stack::StackFigure), NativeError> {
    let (graph, exports, names) = calls(&bytes)?;
    if !panics::panic_calls(&graph).is_empty() {
        return Err(NativeError::Module(
            "the WebAssembly program can panic".into(),
        ));
    }

    let entries: Vec<_> = (0..symbols.len())
        .map(|i| format!("trust_entry_{i}"))
        .collect();
    let mut starts: HashMap<_, _> = graph
        .functions
        .iter()
        .map(|f| (f.raw.clone(), f.start))
        .collect();
    for entry in &entries {
        let index = exports
            .get(entry)
            .ok_or_else(|| NativeError::Module(format!("missing WebAssembly export {entry}")))?;
        starts.insert(entry.clone(), u64::from(*index));
    }
    let frames = stack_frames(remarks);
    let figure = stack::graph_bound(&graph, &starts, Target::Wasm, &frames, &entries)?;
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

fn malformed(error: wasmparser::BinaryReaderError) -> NativeError {
    NativeError::Module(error.to_string())
}

type LinkInfo = (CallGraph, HashMap<String, u32>, std::ops::Range<usize>);

fn calls(bytes: &[u8]) -> Result<LinkInfo, NativeError> {
    let mut graph = CallGraph::default();
    let mut exports = HashMap::new();
    let mut previous_end = 8;
    let mut symbols = None;
    let mut count = 0;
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
    Ok((graph, exports, symbols))
}

#[cfg(test)]
#[path = "wasm_tests.rs"]
mod tests;
