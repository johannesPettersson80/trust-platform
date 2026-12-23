//! Bundle build command (specification 44 §4.1, §8.8): the project compiled into this computer's
//! program image `program.tpi`, or a device's image with `--target`.

use std::path::{Path, PathBuf};

use serde::Serialize;
use trust_runtime::bundle::detect_bundle_path;
use trust_runtime::bundle_builder::{build_program_image, BundleBuildReport};

use crate::check::{compile_issues, diagnostic_issue, rust_issue, CheckIssue};
use crate::{ci, style};

/// `trust-runtime build` (specification 44 §8.8, NX-15): this computer's program image, or a
/// device's with `--target`, with the toolchain, installed on the first build that needs it (§4.6).
pub fn run_build_command(
    bundle: Option<PathBuf>,
    sources: Vec<PathBuf>,
    ci: bool,
    json: bool,
    target: Option<String>,
    emit_source: bool,
) -> anyhow::Result<()> {
    let output = Output { ci, json };
    match target {
        Some(target) => run_native_build(bundle, sources, &target, emit_source, output, false),
        None => run_native_build(bundle, sources, "host", emit_source, output, true),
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
        Err(error) => {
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
    };
    if output.machine_readable() {
        // The warnings at a place in the sources (specification 49 §8 item 5) and those of the
        // project's Rust crate (specification 48 RU-44), each an issue where it is.
        let issues: Vec<CheckIssue> = built
            .source_warnings
            .iter()
            .map(diagnostic_issue)
            .chain(built.crate_warnings.iter().map(rust_issue))
            .collect();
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
    // Whose they are (specification 52 RC-61).
    for line in built.sizes.lines() {
        outln!("{line}");
    }
    outln!(
        "Memory figure: {} bytes (areas {}, stack {}, bookkeeping {}, retain capture {})",
        figure.total,
        figure.areas,
        figure.stack,
        figure.bookkeeping,
        figure.retain_capture
    );
    if built.library_area > 0 {
        outln!(
            "The libraries' Rust code needs {} bytes more",
            built.library_area
        );
    }
    // The public key a device must trust to run the image (specification 44 §5.11).
    outln!("Signed by the key {}", built.signer);
    // A task whose Rust POUs may outlast its interval (specification 48 RU-47).
    for warning in &built.warnings {
        eprintln!("warning: {warning}");
    }
    // A socket block's literal address that `runtime.toml` does not allow, at its call, on a line
    // of its own as an error of the sources is written (specification 49 §8 item 5; specification
    // 11 §6.8.1d).
    for warning in &built.source_warnings {
        eprintln!("{}", warning.report_line(warning.file.as_deref()));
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
