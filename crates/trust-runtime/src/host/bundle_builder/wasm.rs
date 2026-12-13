//! WebAssembly output of a project's build (specification 44 §4.1.1): the module, its description
//! and the local source map, published as one immutable generation below the adapter's folder.
//!
//! The project lock, the source selection, the vendor conversions and the resource check are the
//! native build's ([`super::build_program_image`]). The compiler in `crate::native::wasm` writes
//! the module and the two JSON documents; this module stages them beside the generation, verifies
//! every digest, publishes the folder whole and writes the adapter's `build.json` last.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use sha2::{Digest, Sha256};

use crate::native::wasm::{Adapter, Compiled};

/// One file a WebAssembly build published (specification 44 §4.1.1).
#[derive(Debug, Clone)]
pub struct WasmArtifact {
    /// The published file.
    pub path: PathBuf,
    /// Its SHA-256 digest, in lowercase hexadecimal.
    pub sha256: String,
    /// Its size in bytes.
    pub bytes: usize,
}

/// What a WebAssembly build published (specification 44 §4.1.1): one generation below
/// `build/wasm/<adapter>`, and the adapter's `build.json` that selects it.
#[derive(Debug, Clone)]
pub struct WasmBuildReport {
    /// The interface the module exports.
    pub adapter: Adapter,
    /// The generation's identity, the name of its folder.
    pub generation: String,
    /// The published generation folder.
    pub directory: PathBuf,
    /// The module, `program.wasm`.
    pub module: WasmArtifact,
    /// The description, `program.trust.json` or `program.oip.json`.
    pub description: WasmArtifact,
    /// The local source map, `program.map.json`.
    pub source_map: WasmArtifact,
    /// The generated Rust, `module.rs`, only with `--emit-source`.
    pub source: Option<WasmArtifact>,
    /// The adapter's `build.json`, which names this generation.
    pub build_json: PathBuf,
    /// What the compile warns of.
    pub warnings: Vec<String>,
    /// The report, also written as `build.json`.
    pub json: serde_json::Value,
}

/// The name of `adapter` in a path and in the report: `portable` or `oip`.
#[must_use]
pub fn adapter_name(adapter: Adapter) -> &'static str {
    match adapter {
        Adapter::Portable => "portable",
        Adapter::Oip => "oip",
    }
}

/// Builds the project's WebAssembly module for `adapter` with `toolchain` (specification 44
/// §4.1.1): the module, its description and the local source map in one immutable generation,
/// then the adapter's `build.json`. The generated Rust stays in the generation only with
/// `emit_source`. A failed build leaves the previously published generation selected.
///
/// # Errors
///
/// The project cannot be locked, read or compiled, its configured resource is not the program's,
/// the description does not bind the module, or a file cannot be staged, verified or published.
pub fn build_wasm(
    bundle_root: &Path,
    sources: &[PathBuf],
    toolchain: &crate::native::Toolchain,
    adapter: Adapter,
    emit_source: bool,
) -> anyhow::Result<WasmBuildReport> {
    // Held to the end of the build: another build of the project waits (specification 11 §6.8.1d).
    let _lock = crate::native::lock_project_build(bundle_root)
        .with_context(|| format!("lock the build of {}", bundle_root.display()))?;
    let layout = super::inspect_project_layout(bundle_root, sources)?;
    let files = super::collect_project_sources_labelled(bundle_root, sources)?;
    if files.is_empty() {
        anyhow::bail!(
            "no source files found in {} (expected .st/.pou files)",
            super::folder_list(&layout.sources_roots)
        );
    }
    let hooks = crate::native::debug_hooks(bundle_root)?;
    let conversions = crate::native::conversion_profile(bundle_root)?;
    let build_folder = bundle_root.join("build");
    fs::create_dir_all(&build_folder)
        .with_context(|| format!("create {}", build_folder.display()))?;
    // The compiler works in a folder of its own, beside the generations, which is removed on every
    // path out of this build.
    let work = tempfile::Builder::new()
        .prefix(".wasm-")
        .tempdir_in(&build_folder)?;
    let compiled = crate::native::wasm::compile(
        bundle_root,
        &files,
        conversions,
        hooks,
        toolchain,
        work.path(),
        adapter,
    )?;
    drop(work);
    super::check_configured_resource(bundle_root, compiled.resource.as_deref())?;
    let Compiled {
        module,
        description,
        source_map,
        source,
        resource: _,
        warnings,
    } = compiled;
    check_description_binds_module(&description, &module)?;

    let description_name = match adapter {
        Adapter::Portable => "program.trust.json",
        Adapter::Oip => "program.oip.json",
    };
    let description_bytes = json_bytes(&description)?;
    let source_map_bytes = json_bytes(&source_map)?;
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("program.wasm", &module),
        (description_name, &description_bytes),
        ("program.map.json", &source_map_bytes),
    ];
    let source_bytes = emit_source.then(|| source.into_bytes());
    if let Some(source) = source_bytes.as_deref() {
        entries.push(("module.rs", source));
    }

    let name = adapter_name(adapter);
    let generation = generation_identity(name, emit_source, &entries);
    let directory = build_folder.join("wasm").join(name).join(&generation);
    let module_artifact = artifact(&directory, "program.wasm", &module);
    let description_artifact = artifact(&directory, description_name, &description_bytes);
    let source_map_artifact = artifact(&directory, "program.map.json", &source_map_bytes);
    let source_artifact = source_bytes
        .as_deref()
        .map(|bytes| artifact(&directory, "module.rs", bytes));

    publish_generation(&build_folder.join("wasm").join(name), &generation, &entries)?;

    let mut json = serde_json::json!({
        "version": 1,
        "command": "build",
        "ok": true,
        "status": "ok",
        "target": "wasm",
        "adapter": name,
        "project": bundle_root.display().to_string(),
        "generation": generation.clone(),
        "emit_source": emit_source,
        "module": artifact_json(&module_artifact),
        "description": artifact_json(&description_artifact),
        "source_map": artifact_json(&source_map_artifact),
        "warnings": warnings.clone(),
    });
    if let Some(source) = &source_artifact {
        json["source"] = artifact_json(source);
    }
    let build_json = build_folder.join("wasm").join(name).join("build.json");
    let mut report_bytes = serde_json::to_vec_pretty(&json)?;
    report_bytes.push(b'\n');
    super::write_replacing(&build_json, &report_bytes)?;

    Ok(WasmBuildReport {
        adapter,
        generation,
        directory,
        module: module_artifact,
        description: description_artifact,
        source_map: source_map_artifact,
        source: source_artifact,
        build_json,
        warnings,
        json,
    })
}

/// The digest `identity` names for `adapter` and `files`, with `emit_source`: the generation's
/// folder name, so that the same artifacts publish once and a changed one gets a new generation.
fn generation_identity(adapter: &str, emit_source: bool, files: &[(&str, &[u8])]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"truST wasm generation 1\0");
    hasher.update(adapter.as_bytes());
    hasher.update([u8::from(emit_source)]);
    for (name, bytes) in files {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        hasher.update(Sha256::digest(bytes));
    }
    hex::encode(hasher.finalize())
}

/// The SHA-256 digest of `bytes`, in lowercase hexadecimal.
fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// `bytes` as the JSON document a build publishes: pretty, with a final line end.
fn json_bytes(value: &serde_json::Value) -> anyhow::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// The artifact report of the file `name` at `directory`, for `bytes`.
fn artifact(directory: &Path, name: &str, bytes: &[u8]) -> WasmArtifact {
    WasmArtifact {
        path: directory.join(name),
        sha256: sha256_hex(bytes),
        bytes: bytes.len(),
    }
}

/// An artifact report as `build.json` writes it.
fn artifact_json(artifact: &WasmArtifact) -> serde_json::Value {
    serde_json::json!({
        "path": artifact.path.display().to_string(),
        "sha256": artifact.sha256,
        "bytes": artifact.bytes,
    })
}

/// Checks that `description` binds `module` by its SHA-256, as the description of a WebAssembly
/// module does (specification 44 §4.1.1): a description of other bytes is refused.
fn check_description_binds_module(
    description: &serde_json::Value,
    module: &[u8],
) -> anyhow::Result<()> {
    let named = description["module"]
        .as_str()
        .or_else(|| description["module"]["sha256"].as_str())
        .or_else(|| description["module_sha256"].as_str())
        .or_else(|| description["sha256"].as_str())
        .ok_or_else(|| anyhow::anyhow!("the description does not bind the module by SHA-256"))?;
    let expected = sha256_hex(module);
    anyhow::ensure!(
        named.eq_ignore_ascii_case(&expected),
        "the description binds module {named}, but the module is {expected}"
    );
    Ok(())
}

/// Publishes `files` as the generation `generation` below `adapter_root`: staged in a new folder
/// beside it, verified, then renamed whole. An existing generation must hold exactly these bytes:
/// a corrupted one is refused, never overwritten.
fn publish_generation(
    adapter_root: &Path,
    generation: &str,
    files: &[(&str, &[u8])],
) -> anyhow::Result<()> {
    fs::create_dir_all(adapter_root)
        .with_context(|| format!("create {}", adapter_root.display()))?;
    let final_dir = adapter_root.join(generation);
    if final_dir.exists() {
        verify_generation(&final_dir, files).with_context(|| {
            format!(
                "the existing generation {} does not match; refusing to overwrite it",
                final_dir.display()
            )
        })?;
        return Ok(());
    }
    let staged = tempfile::Builder::new()
        .prefix(".staging-")
        .tempdir_in(adapter_root)?;
    let stage = staged.path();
    for (name, bytes) in files {
        let path = stage.join(name);
        anyhow::ensure!(!path.exists(), "artifact {name} is listed twice");
        fs::write(&path, bytes).with_context(|| format!("write {}", path.display()))?;
        let written = fs::read(&path).with_context(|| format!("read back {}", path.display()))?;
        anyhow::ensure!(
            written == *bytes,
            "staged artifact {} does not match its bytes",
            path.display()
        );
    }
    fs::rename(stage, &final_dir)
        .with_context(|| format!("publish {} as {}", stage.display(), final_dir.display()))?;
    let _ = staged.keep();
    verify_generation(&final_dir, files)?;
    Ok(())
}

/// Verifies that `directory` holds exactly `files`, each with its bytes.
fn verify_generation(directory: &Path, files: &[(&str, &[u8])]) -> anyhow::Result<()> {
    anyhow::ensure!(
        directory.is_dir(),
        "{} is not a generation folder",
        directory.display()
    );
    for (name, bytes) in files {
        let path = directory.join(name);
        let found = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        anyhow::ensure!(found == *bytes, "{} holds different bytes", path.display());
    }
    let mut found: Vec<String> = fs::read_dir(directory)
        .with_context(|| format!("read {}", directory.display()))?
        .map(|entry| {
            entry
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .with_context(|| format!("read {}", directory.display()))
        })
        .collect::<anyhow::Result<_>>()?;
    let mut expected: Vec<String> = files.iter().map(|(name, _)| (*name).to_string()).collect();
    found.sort();
    expected.sort();
    anyhow::ensure!(
        found == expected,
        "{} holds files {found:?}, not {expected:?}",
        directory.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
