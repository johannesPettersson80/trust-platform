//! Bundle build command (specification 44 §4.1, §8.8): the project compiled into this computer's
//! program image `program.tpi`, or a device's image with `--target`.

use std::path::{Path, PathBuf};

use serde::Serialize;
use trust_runtime::bundle::detect_bundle_path;
use trust_runtime::bundle_builder::{
    adapter_name, build_program_image, build_wasm, BundleBuildReport,
};
use trust_runtime::native::wasm::Adapter;

use crate::check::{compile_issues, rust_issue, CheckIssue};
use crate::{ci, style};

/// `trust-runtime build` (specification 44 §8.8, NX-15): this computer's program image, or a
/// device's with `--target`, with the toolchain, installed on the first build that needs it (§4.6).
pub fn run_build_command(
    bundle: Option<PathBuf>,
    sources: Vec<PathBuf>,
    ci: bool,
    json: bool,
    target: Option<String>,
    adapter: Option<String>,
    emit_source: bool,
) -> anyhow::Result<()> {
    let output = Output { ci, json };
    if target.as_deref() == Some("wasm") {
        let adapter = wasm_adapter(adapter.as_deref())?;
        return run_wasm_build(bundle, sources, adapter, emit_source, output);
    }
    if adapter.is_some() {
        anyhow::bail!("--adapter is only for --target wasm");
    }
    match target {
        Some(target) => run_native_build(bundle, sources, &target, emit_source, output, false),
        None => run_native_build(bundle, sources, "host", emit_source, output, true),
    }
}

/// The controller interface `--adapter` names for `--target wasm` (specification 44 §4.1.1):
/// `oip` for the Open Industry Project interface v1, and `portable` for the default.
fn wasm_adapter(name: Option<&str>) -> anyhow::Result<Adapter> {
    match name {
        None | Some("portable") => Ok(Adapter::Portable),
        Some("oip") => Ok(Adapter::Oip),
        Some(other) => anyhow::bail!(
            "unknown adapter '{other}' for --target wasm (expected 'portable' or 'oip')"
        ),
    }
}

/// How a build reports: `--ci` and `--json` print JSON, and `--ci` exits with the failure's
/// class (specification 11 §6.8.1d).
#[derive(Debug, Clone, Copy)]
pub struct Output {
    pub ci: bool,
    pub json: bool,
}

impl Output {
    fn machine_readable(self) -> bool {
        self.ci || self.json
    }
}

/// A failed build as `--json` and `--ci` print it (specification 11 §6.8.1d): the sources'
/// diagnostics, one per diagnostic, with the failure's exit class; `error` itself when it carries
/// no source diagnostics. Native and WebAssembly builds share it.
fn build_failure(bundle_root: &Path, error: anyhow::Error, output: Output) -> anyhow::Result<()> {
    let issues = if output.machine_readable() {
        compile_issues(&error)
    } else {
        None
    };
    let Some(issues) = issues else {
        return Err(error);
    };
    let errors = issues.iter().filter(|issue| issue.is_error()).count();
    let failure = BuildFailure {
        version: 1,
        command: "build",
        ok: false,
        status: "failed",
        project: bundle_root.display().to_string(),
        errors,
        warnings: issues.len() - errors,
        issues,
    };
    outln!("{}", serde_json::to_string_pretty(&failure)?);
    // The exit code a failure has without the JSON (specification 11 §6.8.1d).
    std::process::exit(if output.ci { ci::EXIT_BUILD_FAILED } else { 1 });
}

/// `trust-runtime build --target wasm`: the project's module, description and source map in one
/// immutable generation, or `--adapter oip` for the Open Industry Project interface
/// (specification 44 §4.1.1).
fn run_wasm_build(
    bundle: Option<PathBuf>,
    sources: Vec<PathBuf>,
    adapter: Adapter,
    emit_source: bool,
    output: Output,
) -> anyhow::Result<()> {
    let bundle_root = match bundle {
        Some(path) => path,
        None => detect_bundle_path(None).unwrap_or(std::env::current_dir()?),
    };
    let toolchain = match crate::toolchain::build_toolchain() {
        Ok(toolchain) => toolchain,
        Err(error) => return build_failure(&bundle_root, error.into(), output),
    };
    let built = match build_wasm(&bundle_root, &sources, &toolchain, adapter, emit_source) {
        Ok(built) => built,
        Err(error) => return build_failure(&bundle_root, error, output),
    };
    if output.machine_readable() {
        outln!("{}", serde_json::to_string_pretty(&built.json)?);
        return Ok(());
    }
    outln!(
        "{}",
        style::success(format!("Wrote {}", built.module.path.display()))
    );
    outln!("Wrote {}", built.description.path.display());
    outln!("Wrote {}", built.source_map.path.display());
    if let Some(source) = &built.source {
        outln!("Wrote {}", source.path.display());
    }
    outln!(
        "Generation {}: adapter {}, {} bytes, {} warning(s)",
        built.generation,
        adapter_name(built.adapter),
        built.module.bytes,
        built.warnings.len()
    );
    for warning in &built.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}

/// A build whose sources have errors, as `--json` and `--ci` print it (specification 11 §6.8.1d):
/// the issues of `trust-runtime check`, one per diagnostic.
#[derive(Debug, Serialize)]
struct BuildFailure {
    version: u32,
    command: &'static str,
    ok: bool,
    status: &'static str,
    project: String,
    errors: usize,
    warnings: usize,
    issues: Vec<CheckIssue>,
}

/// The target `name` names: a device, a CPU, a Rust target triple or `host` (specification 44 §4.4).
pub(crate) fn native_target(name: &str) -> anyhow::Result<trust_runtime::native::Target> {
    trust_runtime::native::target_named(name)
        .ok_or_else(|| anyhow::anyhow!("unknown target '{name}'"))
}

/// Builds the project's program for this computer as `trust-runtime build` does without options
/// (specification 44 NX-15).
pub(crate) fn build_project_program(bundle_root: &Path) -> anyhow::Result<()> {
    write_native_image(bundle_root, &[], native_target("host")?, false, true).map(drop)
}

/// `trust-runtime build --target`: the project compiled into a program image in its build folder,
/// with the memory figure in `build.json` (specification 44 §4.1). The image of the computer that
/// runs the project, `for_this_computer`, is the project's program instead: `program.tpi` with
/// `deployment-record.bin` (NX-15).
pub fn run_native_build(
    bundle: Option<PathBuf>,
    sources: Vec<PathBuf>,
    target: &str,
    emit_source: bool,
    output: Output,
    for_this_computer: bool,
) -> anyhow::Result<()> {
    let bundle_root = match bundle {
        Some(path) => path,
        None => detect_bundle_path(None).unwrap_or(std::env::current_dir()?),
    };
    let built = match write_native_image(
        &bundle_root,
        &sources,
        native_target(target)?,
        emit_source,
        for_this_computer,
    ) {
        Ok(built) => built,
        Err(error) => return build_failure(&bundle_root, error, output),
    };
    if output.machine_readable() {
        // The warnings of the project's Rust crate, each an issue where it is (specification 48
        // RU-44).
        let issues: Vec<CheckIssue> = built.crate_warnings.iter().map(rust_issue).collect();
        let mut json = built.json.clone();
        json["warnings"] = issues.len().into();
        json["issues"] = serde_json::to_value(&issues)?;
        outln!("{}", serde_json::to_string_pretty(&json)?);
        return Ok(());
    }
    let figure = built.figure;
    outln!(
        "{}",
        style::success(format!("Wrote {}", built.image.display()))
    );
    outln!(
        "Wrote {} for trust-runtime ctl install",
        built.install.display()
    );
    outln!(
        "{} {} bytes: code {}, read-only data {}, starting memory {}",
        if built.debug {
            "Debug image"
        } else {
            "Release image (no debug hooks)"
        },
        built.image_bytes,
        figure.code,
        figure.rodata,
        figure.init
    );
    outln!(
        "Memory figure: {} bytes (areas {}, stack {}, bookkeeping {}, retain capture {})",
        figure.total,
        figure.areas,
        figure.stack,
        figure.bookkeeping,
        figure.retain_capture
    );
    // The public key a device must trust to run the image (specification 44 §5.11).
    outln!("Signed by the key {}", built.signer);
    // A task whose Rust POUs may outlast its interval (specification 48 RU-47).
    for warning in &built.warnings {
        eprintln!("warning: {warning}");
    }
    // The compiler's warnings of the project's Rust crate, as it writes them (RU-44).
    for warning in &built.crate_warnings {
        eprintln!("{}", warning.rendered.trim_end());
    }
    outln!("Sources: {} file(s)", built.sources.len());
    for path in built.sources.iter().take(5) {
        outln!(" - {}", path.display());
    }
    if built.sources.len() > 5 {
        outln!(" - ... +{}", built.sources.len() - 5);
    }
    Ok(())
}

/// The build of [`run_native_build`], without its output.
fn write_native_image(
    bundle_root: &Path,
    sources: &[PathBuf],
    target: trust_runtime::native::Target,
    emit_source: bool,
    for_this_computer: bool,
) -> anyhow::Result<BundleBuildReport> {
    let toolchain = crate::toolchain::build_toolchain()?;
    build_program_image(
        bundle_root,
        sources,
        target,
        &toolchain,
        emit_source,
        for_this_computer,
    )
}
