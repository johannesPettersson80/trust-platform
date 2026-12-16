//! The sidebar's gates (specification 25 §6.6): whether Start, Update and Debug may run, from the
//! errors VS Code shows in Problems and the last Compile.
//!
//! An error in a Structured Text source (`.st`, `.pou`) blocks with `Fix N errors to <verb>.`; an
//! error in a configuration file, one whose text the runtime checks or the project's settings file,
//! blocks with `Fix <file> to <verb>.`, which names each such file in error. Without errors in
//! Problems, a failed Compile blocks the same way, by the kind of its error issues. Debug is also
//! unavailable while the target is unreachable or starting.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use super::decode;
use crate::config::CONFIG_FILES;
use crate::config_documents::{checked_by_runtime_names, is_hmi_path};

#[derive(Deserialize)]
struct Args {
    /// The error count of every file VS Code shows diagnostics for.
    #[serde(default)]
    diagnostics: Vec<DiagnosticCount>,
    /// The last Compile, when the extension knows one.
    #[serde(default)]
    compile: Option<CompileArgs>,
    /// The selected target, for Debug.
    #[serde(default)]
    target: Option<TargetArgs>,
}

#[derive(Deserialize)]
struct DiagnosticCount {
    path: String,
    errors: usize,
}

#[derive(Deserialize)]
struct CompileArgs {
    /// `unknown`, `dirty`, `clean` or `failed`.
    state: String,
    /// The report of `trust-runtime check --json`, for a failed Compile.
    #[serde(default)]
    report: Option<CheckReport>,
}

#[derive(Deserialize)]
struct CheckReport {
    #[serde(default)]
    errors: Option<usize>,
    #[serde(default)]
    issues: Vec<CheckIssue>,
}

#[derive(Deserialize)]
struct CheckIssue {
    #[serde(default)]
    severity: String,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    code: Option<String>,
}

#[derive(Deserialize)]
struct TargetArgs {
    /// The target's status: `running`, `stopped`, `starting`, `unreachable`, …
    #[serde(default)]
    status: String,
}

/// The errors Problems shows, split by kind, and the configuration files in error.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ErrorCounts {
    source: usize,
    config: usize,
    /// The configuration files with an error, by their place among [`configuration_files`].
    config_files: BTreeSet<usize>,
}

impl ErrorCounts {
    fn total(&self) -> usize {
        self.source + self.config
    }
}

/// The verbs a gate names.
const VERBS: [&str; 3] = ["start", "update", "debug"];

/// `{ ok, validity, compile, reasons, debug }`.
pub(super) fn answer(argument: Value) -> Result<Value, String> {
    let args: Args = decode(argument)?;
    let problems = problem_counts(&args.diagnostics);
    let failed_compile = args
        .compile
        .as_ref()
        .filter(|compile| compile.state == "failed")
        .map(|compile| compile_counts(compile.report.as_ref()));
    let reasons: serde_json::Map<String, Value> = VERBS
        .iter()
        .map(|verb| {
            (
                (*verb).to_owned(),
                json!(gate_reason(&problems, failed_compile.as_ref(), verb)),
            )
        })
        .collect();
    let debug_reason = gate_reason(&problems, failed_compile.as_ref(), "debug");
    let target_status = args
        .target
        .as_ref()
        .map_or("", |target| target.status.as_str());
    let debug_enabled =
        debug_reason.is_none() && !matches!(target_status, "unreachable" | "starting");
    let debug_title = debug_reason.clone().unwrap_or_else(|| {
        if debug_enabled {
            "Start debugging".to_owned()
        } else {
            "Debug is unavailable until the target is reachable.".to_owned()
        }
    });
    Ok(json!({
        "ok": true,
        "validity": {
            "ok": problems.total() == 0,
            "label": validity_label(problems.total()),
            "errors": problems.total(),
            "sourceErrors": problems.source,
            "configErrors": problems.config,
        },
        "compile": failed_compile.as_ref().map(|(errors, counts)| json!({
            "errors": errors,
            "sourceErrors": counts.source,
            "configErrors": counts.config,
        })),
        "reasons": reasons,
        "debug": { "enabled": debug_enabled, "title": debug_title },
    }))
}

/// The errors of the Structured Text sources and of the configuration files among `diagnostics`;
/// other files do not gate.
fn problem_counts(diagnostics: &[DiagnosticCount]) -> ErrorCounts {
    let mut counts = ErrorCounts::default();
    for diagnostic in diagnostics {
        if let Some(place) = configuration_file(&diagnostic.path) {
            counts.config += diagnostic.errors;
            // A file with warnings alone comes with no error.
            if diagnostic.errors > 0 {
                counts.config_files.insert(place);
            }
        } else if is_source_file(&diagnostic.path) {
            counts.source += diagnostic.errors;
        }
    }
    counts
}

/// The error count of a failed Compile and its error issues by kind. An issue about a
/// configuration file, or whose code names the configuration, is a settings error: of its file,
/// else of `runtime.toml`, the project's configuration.
fn compile_counts(report: Option<&CheckReport>) -> (usize, ErrorCounts) {
    let Some(report) = report else {
        return (1, ErrorCounts::default());
    };
    let mut counts = ErrorCounts::default();
    for issue in &report.issues {
        if !issue.severity.eq_ignore_ascii_case("error") {
            continue;
        }
        let names_configuration = issue
            .code
            .as_deref()
            .is_some_and(|code| code.to_ascii_lowercase().contains("config"));
        let file = issue
            .file
            .as_deref()
            .and_then(configuration_file)
            .or_else(|| {
                if names_configuration {
                    place_of("runtime.toml")
                } else {
                    None
                }
            });
        match file {
            Some(place) => {
                counts.config += 1;
                counts.config_files.insert(place);
            }
            None => counts.source += 1,
        }
    }
    let errors = report.errors.unwrap_or(report.issues.len());
    (errors, counts)
}

/// Why `verb` may not run, or `None`. Problems decide first; a failed Compile decides when Problems
/// shows no error.
fn gate_reason(
    problems: &ErrorCounts,
    failed_compile: Option<&(usize, ErrorCounts)>,
    verb: &str,
) -> Option<String> {
    if problems.total() > 0 {
        return Some(if problems.config > 0 {
            settings_reason(&problems.config_files, verb)
        } else {
            source_reason(problems.source, verb)
        });
    }
    let (errors, counts) = failed_compile?;
    Some(if counts.config > 0 {
        settings_reason(&counts.config_files, verb)
    } else {
        source_reason(*errors, verb)
    })
}

/// `Fix runtime.toml and io.toml to <verb>.`: the configuration files in error, in the order of
/// [`configuration_files`].
fn settings_reason(files: &BTreeSet<usize>, verb: &str) -> String {
    let names: Vec<&str> = configuration_files()
        .enumerate()
        .filter(|(place, _)| files.contains(place))
        .map(|(_, name)| name)
        .collect();
    format!("Fix {} to {verb}.", listed(&names))
}

/// `names` as a sentence lists them: `a`, `a and b`, `a, b and c`.
fn listed(names: &[&str]) -> String {
    match names {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

fn source_reason(errors: usize, verb: &str) -> String {
    let count = errors.max(1);
    format!("Fix {count} {} to {verb}.", plural(count, "error"))
}

fn validity_label(errors: usize) -> String {
    if errors == 0 {
        "No known errors".to_owned()
    } else {
        format!("{errors} {} — see Problems", plural(errors, "error"))
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
    }
}

/// The configuration files whose errors gate, in the order in which a reason names them: those
/// whose text the runtime checks, `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` and
/// `opcua_client.toml`, then the project's settings file by each of its names, `trust-lsp.toml`,
/// `.trust-lsp.toml` and `trustlsp.toml`.
fn configuration_files() -> impl Iterator<Item = &'static str> {
    checked_by_runtime_names().chain(CONFIG_FILES.iter().copied())
}

/// The place among [`configuration_files`] of the file that `path` names, in any letter case,
/// unless it lies in a folder of the HMI, whose pages may have such names (`hmi/pages/io.toml`).
fn configuration_file(path: &str) -> Option<usize> {
    if is_hmi_path(path.split(['/', '\\'])) {
        return None;
    }
    place_of(file_name(path)?)
}

/// The place of the file `name` among [`configuration_files`], in any letter case.
fn place_of(name: &str) -> Option<usize> {
    configuration_files().position(|file| file.eq_ignore_ascii_case(name))
}

/// A Structured Text source: `.st` or `.pou`, in any letter case.
fn is_source_file(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("st") || extension.eq_ignore_ascii_case("pou")
        })
}

/// The last part of `path`, with either separator.
fn file_name(path: &str) -> Option<&str> {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
#[path = "compile_gate_tests.rs"]
mod tests;
