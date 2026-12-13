//! Host-driven WebAssembly controllers built from the same program as a native image
//! (specification 44 §4.1.1 and §4.1.2).

use std::path::Path;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::{
    front, front_of, prepare, prepare::Generation, rust_pous, sources_hash, tables, NativeError,
    Toolchain,
};
use crate::harness::SourceFile;
use crate::stdlib::conversions::ConversionProfile;

pub mod host;
mod layout;
mod link;
mod manifest;

/// The host that calls the generated program.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Adapter {
    /// A caller that brackets its own cycle and selects the tasks to run.
    Portable,
    /// The Open Industry Project v1 simulation worker.
    Oip,
}

/// The artifacts of a linked build before publication.
pub struct Compiled {
    /// Final linked bytes, including only this adapter.
    pub module: Vec<u8>,
    /// The module's description, with absolute offsets in its linear memory.
    pub description: Value,
    /// Local statement locations for diagnostics and replay.
    pub source_map: Value,
    /// Generated program for inspection on explicit request.
    pub source: String,
    /// The configured resource, checked before publication.
    pub resource: Option<smol_str::SmolStr>,
    /// Host timing and visibility differences.
    pub warnings: Vec<String>,
}

/// Link a project as a WebAssembly controller. The caller owns the work directory and project lock.
///
/// # Errors
///
/// Refuses invalid sources, host capabilities that cannot be provided, and incomplete or
/// incompatible toolchains. No deployed image or current generation is modified.
pub fn compile(
    project: &Path,
    sources: &[SourceFile],
    conversions: ConversionProfile,
    hooks: bool,
    toolchain: &Toolchain,
    work: &Path,
    adapter: Adapter,
) -> Result<Compiled, NativeError> {
    let layout = rust_pous::layout(project).map_err(NativeError::Compile)?;
    rust_pous::check_services(project, &layout).map_err(NativeError::Compile)?;
    if !rust_pous::service_writes(project)
        .map_err(NativeError::Compile)?
        .is_empty()
    {
        return Err(NativeError::unsupported(
            "WebAssembly host services for this project".into(),
        ));
    }
    let input = front_of(sources, &[], conversions, None)?;
    let mut prepared = prepare::generate(
        &input,
        &[],
        conversions,
        Generation {
            entry_abi: "C",
            needs_mem: false,
        },
        hooks,
    )?;
    if prepared.model.wall_clock {
        return Err(NativeError::unsupported(
            "CURRENT_DT requires a wall clock in the WebAssembly host".into(),
        ));
    }
    let initial = prepared.starting_memory()?;
    let mut symbols = tables::collect_symbols(&mut prepared.model, &input, &[], &[])?;
    manifest::directions(&input, &prepared.model, &mut symbols);
    let layout = layout::Storage::new(&prepared.model, &symbols, adapter)?;
    let guest = layout.source(&prepared, &initial, adapter)?;
    let mut module = link::link(toolchain, work, &prepared.generated.source, &guest)?;
    let source_hash = hex::encode(sources_hash(sources));
    let mut warnings = Vec::new();
    let (base, size) = host::inspect(&module, adapter)?;
    let mut description = manifest::describe(
        &layout,
        &prepared.model,
        &symbols,
        adapter,
        base,
        size,
        &mut warnings,
    )?;
    description["source"] = json!({"sha256": source_hash});
    description["producer"] = json!(concat!("truST ", env!("CARGO_PKG_VERSION")));
    if adapter == Adapter::Portable {
        module.extend(manifest::layout_section(&description));
        if module.len() > 16 * 1024 * 1024 {
            return Err(NativeError::Module("controller exceeds 16 MiB".into()));
        }
    }
    let module_hash = hex::encode(Sha256::digest(&module));
    description["module"] = json!(module_hash);
    let statements: Vec<_> = prepared.ids.order.iter().enumerate().map(|(id, (file,node))| {
        let source = &input.sources[*file];
        let (line, column) = source.position(front::first_token_start(node));
        let (end_line, end_column) = source.position(front::last_token_end(node));
        json!({"id":id,"file":source.label,"line":line,"column":column,"endLine":end_line,"endColumn":end_column})
    }).collect();
    let instances: Vec<_> = prepared
        .model
        .instances
        .iter()
        .map(|instance| {
            let program = &prepared.model.program_types[instance.program].def.name;
            json!({"name": instance.name.as_str(), "program": program.as_str()})
        })
        .collect();
    Ok(Compiled {
        module,
        description,
        source: prepared.generated.source,
        resource: input
            .lowered
            .configuration
            .as_ref()
            .and_then(|c| c.resource_name.clone()),
        source_map: json!({"version":1,"module":module_hash, "source":source_hash, "statements":statements, "instances":instances}),
        warnings,
    })
}
