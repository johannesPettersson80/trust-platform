//! The settings that the language server reads from the project's settings file, `trust-lsp.toml`
//! (also named `.trust-lsp.toml` or `trustlsp.toml`), section by section, each beside its
//! description, which the hover on the file shows (specification 14 §6.6.12). A key whose value is
//! of another kind than its setting takes fails the whole file (`C001`); a key that no section
//! names is ignored.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct ConfigFile {
    /// The truST packages that this project uses, each under a name that you choose: a folder,
    /// such as `MyLib = "../my_lib"`, or a table, such as
    /// `MyLib = { path = "../my_lib", version = "1.0.0" }` or
    /// `MyLib = { git = "https://example.com/my_lib.git", tag = "v1.0.0" }`.
    /// The editor indexes each package, and the packages that it uses, as a library, and
    /// `trust-runtime build` compiles the sources of a package given by `path` with the project's.
    #[serde(default)]
    pub(super) dependencies: BTreeMap<String, ManifestDependencyEntry>,
    /// Which git servers a `git` dependency may come from, and over which protocols. The language
    /// server refuses a dependency that the policy does not allow (`L005`) before it clones or
    /// fetches anything.
    #[serde(default)]
    pub(super) dependency_policy: DependencyPolicySection,
    /// The project's sources, its library folders, the PLC dialect that it follows and the
    /// standard functions that the editor offers.
    #[serde(default)]
    pub(super) project: ProjectSection,
    /// How this project takes part in a workspace of several projects: its order among them, and
    /// whether the workspace symbol search shows its symbols.
    #[serde(default)]
    pub(super) workspace: WorkspaceSection,
    /// How the language server resolves the project's dependencies, and build settings that the
    /// `trust-lsp.projectInfo` command reports to tools.
    #[serde(default)]
    pub(super) build: BuildSection,
    /// Named target profiles, which the `trust-lsp.projectInfo` command reports with the `[build]`
    /// settings, for a tool to choose a toolchain. truST's own build does not use them.
    #[serde(default)]
    pub(super) targets: Vec<TargetSection>,
    /// Limits and pacing of the language server's reading of the project's files in the
    /// background: how many files, how long, its cache, the memory for files that are not open,
    /// and the pause after each file.
    #[serde(default)]
    pub(super) indexing: IndexingSection,
    /// Which warnings the editor and `trust-lsp check` report and at which severity, and the
    /// diagnostics of other tools to show with them.
    #[serde(default)]
    pub(super) diagnostics: DiagnosticSection,
    /// Folders of Structured Text that the editor indexes as libraries, such as a vendor's stubs,
    /// with documentation to add to their hover. `trust-runtime build` does not compile them, as
    /// it compiles the packages of `[dependencies]`.
    #[serde(default)]
    pub(super) libraries: Vec<LibrarySection>,
    /// The running runtime that the editor reads values from, to show them beside the code while
    /// a program runs.
    #[serde(default)]
    pub(super) runtime: RuntimeSection,
    /// A log, on this computer, of how often the language server's features are used and how long
    /// they take: event names and times only, never file names or text. Off unless `enabled`.
    #[serde(default)]
    pub(super) telemetry: TelemetrySection,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct ProjectSection {
    /// The project's own source folders, relative to this file's folder. Given, they replace the
    /// project folder: only their `.st` and `.pou` files are the project's sources. Absent: the
    /// project folder.
    #[serde(default)]
    pub(super) include_paths: Vec<String>,
    /// Folders that the editor indexes as libraries, each as a `[[libraries]]` entry named after
    /// its folder, relative to this file's folder. The editor reports no unused-symbol warnings
    /// (`W001`, `W002`, `W009`) for a library's files.
    #[serde(default)]
    pub(super) library_paths: Vec<String>,
    /// The standard functions and function blocks that the editor offers in completion and hover:
    /// `"full"`, all of them; `"iec"`, those of IEC 61131-3; `"none"`, none; or a list of names,
    /// such as `["TON", "CTU"]`. It changes no check: the program may call every standard
    /// function.
    ///
    /// Absent, or `"full"`, while `vendor_profile` names a vendor, such as `codesys` or `siemens`:
    /// the IEC ones. An unknown name warns (`C002`) and counts as `"full"`.
    #[serde(default)]
    pub(super) stdlib: StdlibSelection,
    /// The PLC whose dialect the project follows: `codesys`, `beckhoff`, `twincat`, `siemens`,
    /// `mitsubishi`, `gxworks3` or `iec`, in any case. `codesys`, `beckhoff` and `twincat` choose
    /// CODESYS's language rules for the editor's checks and its conversion rules for the program
    /// that `trust-runtime` compiles; the others, IEC 61131-3's. The name also chooses the
    /// formatter's style, the default warnings (`siemens` switches `W004` and `W005` off) and the
    /// standard functions offered (`stdlib`).
    ///
    /// Absent: IEC 61131-3, with no style or warnings of a vendor. An unknown name warns (`C006`),
    /// and `trust-runtime`, `trust-dev test` and `trust-harness` refuse the project.
    pub(super) vendor_profile: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct WorkspaceSection {
    /// The project's order among the workspace's projects, highest first: in the workspace symbol
    /// search, and to choose the main project, whose `vendor_profile` gives the language rules of
    /// every project and whose `[indexing]` memory settings hold for all. Absent: 0.
    pub(super) priority: Option<i32>,
    /// Whether the workspace symbol search shows this project's symbols: `public`, always;
    /// `private`, only for a search with a query; `hidden`, never. Absent: `public`. Another value
    /// warns (`C004`) and counts as `public`.
    pub(super) visibility: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct IndexingSection {
    /// The most files that one reading of the project's files reads, in the order of their paths;
    /// a file after them is read when it opens. Absent or 0: no limit (0 warns, `C003`).
    pub(super) max_files: Option<usize>,
    /// The longest time, in milliseconds, that one reading of the project's files takes; a file
    /// after it is read when it opens. Absent or 0: no limit (0 warns, `C003`).
    pub(super) max_ms: Option<u64>,
    /// Whether the language server keeps the text of the files that it reads in `cache_dir`, and
    /// takes a file's text from there while its size, modification time and content still match.
    /// Absent: `true`.
    pub(super) cache: Option<bool>,
    /// The folder of the cache (`cache`), relative to the project folder. Absent:
    /// `.trust-lsp/index-cache`.
    pub(super) cache_dir: Option<String>,
    /// The most memory, in megabytes, for the text of the files that are not open. Above it, the
    /// language server forgets the text of the files used longest ago, down to `evict_to_percent`
    /// of the budget, and reads a file again when it needs it. Only the main project's value
    /// holds (`[workspace] priority`). Absent or 0: no limit (0 warns, `C003`).
    pub(super) memory_budget_mb: Option<usize>,
    /// The share of `memory_budget_mb`, in percent, that the memory for the files that are not
    /// open is brought down to when it exceeds the budget: 1 to 100; a value outside warns
    /// (`C003`) and counts as the nearest of them. Only the main project's value holds. Absent:
    /// 80.
    pub(super) evict_to_percent: Option<i64>,
    /// The pause, in milliseconds, after each file that the language server reads while you are
    /// not editing. The pauses must keep `throttle_idle_ms` ≤ `throttle_active_ms` ≤
    /// `throttle_max_ms`; otherwise all four pacing settings take their defaults, with a warning
    /// (`C003`). Absent: 0.
    pub(super) throttle_idle_ms: Option<u64>,
    /// The pause, in milliseconds, after each file that the language server reads while you edit:
    /// within `throttle_active_window_ms` of your last opening, change, saving or closing of a
    /// file. Absent: 8.
    pub(super) throttle_active_ms: Option<u64>,
    /// The longest pause, in milliseconds, after a file: a pause grows with the time that the
    /// recent files took to read, up to this. Absent: 50.
    pub(super) throttle_max_ms: Option<u64>,
    /// How long, in milliseconds, after your last opening, change, saving or closing of a file
    /// the language server counts you as editing (`throttle_active_ms`). Absent: 250. 0 warns
    /// (`C003`), and all four pacing settings take their defaults.
    pub(super) throttle_active_window_ms: Option<u64>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct DiagnosticSection {
    /// A set of warning settings for safety-related code: `iec-safety` (or `safety`),
    /// `siemens-safety`, `codesys-safety`, `beckhoff-safety`, `twincat-safety`,
    /// `mitsubishi-safety` or `gxworks3-safety`. It switches every warning on and makes `W004`,
    /// `W005`, `W010` and `W011` errors; `siemens-safety` then switches `W004` and `W005` off.
    /// This section's `warn_*` settings and `severity_overrides` hold over it. An unknown name is
    /// ignored.
    pub(super) rule_pack: Option<String>,
    /// Whether unused symbols are reported: a variable (`W001`), a parameter (`W002`) or a
    /// program organization unit (`W009`). A library's files never get them. Absent: `true`.
    pub(super) warn_unused: Option<bool>,
    /// Whether code that never runs is reported (`W003`). Absent: `true`.
    pub(super) warn_unreachable: Option<bool>,
    /// Whether a `CASE` without `ELSE` is reported (`W004`). Absent: `true`, or `false` with
    /// `vendor_profile = "siemens"` or `rule_pack = "siemens-safety"`.
    pub(super) warn_missing_else: Option<bool>,
    /// Whether a conversion between types that the code does not write is reported (`W005`).
    /// Absent: `true`, or `false` with `vendor_profile = "siemens"` or
    /// `rule_pack = "siemens-safety"`.
    pub(super) warn_implicit_conversion: Option<bool>,
    /// Whether a name that hides the same name of an outer scope is reported (`W006`). Absent:
    /// `true`.
    pub(super) warn_shadowed: Option<bool>,
    /// Whether the use of something deprecated is reported (`W007`). Absent: `true`.
    pub(super) warn_deprecated: Option<bool>,
    /// Whether a program organization unit whose cyclomatic complexity exceeds 15 is reported
    /// (`W008`). Absent: `true`.
    pub(super) warn_complexity: Option<bool>,
    /// Whether code that reads the time or date (`W010`), or a directly addressed variable such
    /// as `%IX0.0` (`W011`), whose values differ from run to run, is reported. Absent: `true`.
    pub(super) warn_nondeterminism: Option<bool>,
    /// Whether an equality comparison of floating-point values (`W013`) or a division by the
    /// literal zero (`W014`) is reported. Absent: `true`.
    pub(super) warn_numeric_hazards: Option<bool>,
    /// JSON files of diagnostics from other tools, relative to this file's folder, shown with the
    /// language server's: a list, or `{ "diagnostics": [...] }`, of entries with `path` or `uri`,
    /// `range` and `message`, and optional `severity`, `code`, `source` and `fix`. A file that
    /// cannot be read is ignored.
    #[serde(default)]
    pub(super) external_paths: Vec<String>,
    /// The severity of the diagnostics with a code, such as `W003 = "error"`: `error`, `warning`,
    /// `info` or `hint`. It holds for any code, after the `warn_*` settings, so it does not bring
    /// back a warning that they switch off. A blank code or an unknown severity warns (`C005`), and
    /// the entry is ignored.
    #[serde(default)]
    pub(super) severity_overrides: BTreeMap<String, String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct RuntimeSection {
    /// The control endpoint of the runtime that the editor reads values from while a program
    /// runs: `tcp://host:port`, `unix:///path/to/control.sock` or `serial:///dev/ttyUSB0`. Absent:
    /// the editor's setting `trust-lsp.runtime.controlEndpoint`, else the runtime or simulator of
    /// a debug session of the document's folder.
    pub(super) control_endpoint: Option<String>,
    /// The token that the editor sends with its requests to the runtime at `control_endpoint`.
    /// The file holds it as plain text: keep it out of a repository that others read.
    pub(super) control_auth_token: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct TelemetrySection {
    /// Whether the language server writes the telemetry log (`path`). Absent: `false`.
    pub(super) enabled: Option<bool>,
    /// The telemetry log's file, relative to the project folder. Absent:
    /// `.trust-lsp/telemetry.jsonl`.
    pub(super) path: Option<String>,
    /// After how many requests the language server adds a line of counts and times to the log;
    /// it adds one when it stops too. Absent or 0: 25 (0 warns, `C003`).
    pub(super) flush_every: Option<usize>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct DependencyPolicySection {
    /// The git servers that a `git` dependency may come from, such as `["github.com"]`: a host
    /// that is one of them or below one (`git.example.com` for `example.com`). Absent or empty:
    /// any. A local repository is always allowed.
    #[serde(default)]
    pub(super) allowed_git_hosts: Vec<String>,
    /// Whether a `git` dependency may come over `http://`, which is not encrypted. `https://` is
    /// always allowed, `git://` never. Absent: `false`.
    pub(super) allow_http: Option<bool>,
    /// Whether a `git` dependency may come over SSH: `ssh://` or `user@host:path`. Absent:
    /// `false`.
    pub(super) allow_ssh: Option<bool>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct BuildSection {
    /// A target's name, which the `trust-lsp.projectInfo` command reports for a tool to choose a
    /// toolchain. truST's own build does not use it.
    pub(super) target: Option<String>,
    /// A build profile's name, such as `debug` or `release`, which the `trust-lsp.projectInfo`
    /// command reports. truST's own build does not use it.
    pub(super) profile: Option<String>,
    /// Compiler flags, which the `trust-lsp.projectInfo` command reports for a tool's toolchain.
    /// truST's own build does not use them.
    #[serde(default)]
    pub(super) flags: Vec<String>,
    /// Defines, which the `trust-lsp.projectInfo` command reports for a tool's toolchain. truST's
    /// own build and the editor do not use them.
    #[serde(default)]
    pub(super) defines: Vec<String>,
    /// Whether the language server stays off the network for `git` dependencies: it clones and
    /// fetches nothing, and uses a dependency only when its copy in `.trust-lsp/deps/git` exists
    /// (else `L007`). Absent: `false`.
    pub(super) dependencies_offline: Option<bool>,
    /// Whether every dependency must match the lock file (`dependency_lockfile`): a `path`
    /// dependency the folder that it records, and a `git` dependency without `rev`, `tag` or
    /// `branch` the commit that it records (else `L006`). The lock file is then never written.
    /// Absent: `false`, and the language server writes the lock file each time every dependency
    /// resolves.
    pub(super) dependencies_locked: Option<bool>,
    /// The lock file, which records the folder or git commit that each dependency resolved to,
    /// relative to the project folder. Absent: `trust-lsp.lock`.
    pub(super) dependency_lockfile: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct TargetSection {
    /// The target's name. An entry whose name is blank, or one that an earlier entry has, in any
    /// case, is ignored.
    pub(super) name: String,
    /// The target's build profile's name.
    pub(super) profile: Option<String>,
    /// The target's compiler flags.
    #[serde(default)]
    pub(super) flags: Vec<String>,
    /// The target's defines.
    #[serde(default)]
    pub(super) defines: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct LibrarySection {
    /// The library's name, by which another library's `dependencies` name it. Absent: the name of
    /// its folder.
    pub(super) name: Option<String>,
    /// The library's folder, relative to this file's folder. The editor indexes its `.st` and
    /// `.pou` files and reports no unused-symbol warnings for them.
    pub(super) path: String,
    /// The library's version, which another library's `dependencies` may require (`L002`).
    pub(super) version: Option<String>,
    /// The other libraries that this one uses, by name: `"Name"`, `"Name@1.0"` or
    /// `{ name = "Name", version = "1.0" }`. Each must be a library of this file or a package of
    /// `[dependencies]` (`L001`), of that version when one is given (`L002`), and none may use
    /// itself through others (`L004`).
    #[serde(default)]
    pub(super) dependencies: Vec<LibraryDependencyEntry>,
    /// Markdown files, relative to this file's folder, whose sections are added to the hover and
    /// completion of the library's symbols that their headings name.
    #[serde(default)]
    pub(super) docs: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum LibraryDependencyEntry {
    Name(String),
    Detailed(LibraryDependencySection),
}

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct LibraryDependencySection {
    /// The name of the library that is used.
    pub(super) name: String,
    /// The version of that library that this one requires.
    pub(super) version: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct PackageSection {
    /// The package's version, which a project's `[dependencies]` entry may require: the editor
    /// reports another version (`L002`), and `trust-runtime build` refuses it.
    pub(super) version: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum ManifestDependencyEntry {
    Path(String),
    Detailed(ManifestDependencySection),
}

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct ManifestDependencySection {
    /// The package's folder, relative to this file's folder. A dependency gives `path` or `git`,
    /// not both (`L005`).
    pub(super) path: Option<String>,
    /// The package's git repository: a URL, such as `https://example.com/my_lib.git`, or a local
    /// repository. The language server clones it into `.trust-lsp/deps/git` and fetches it again
    /// each time it loads the settings, unless `[build] dependencies_offline`.
    /// `[dependency_policy]` decides which repositories are allowed.
    pub(super) git: Option<String>,
    /// The version that the package must have, its `[package] version`: the editor reports
    /// another (`L002`), and `trust-runtime build` refuses it.
    pub(super) version: Option<String>,
    /// The git commit to use, by its hash or any name that git takes. A dependency gives at most
    /// one of `rev`, `tag` and `branch` (`L005`). Absent, all three: the commit in the lock file,
    /// else the newest commit of the repository's default branch.
    pub(super) rev: Option<String>,
    /// The git tag to use.
    pub(super) tag: Option<String>,
    /// The git branch to use, at its newest commit each time the language server fetches it.
    pub(super) branch: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct DependencyManifestFile {
    /// This folder as a package, which other projects use through their `[dependencies]`.
    #[serde(default)]
    pub(super) package: PackageSection,
    #[serde(default)]
    pub(super) dependencies: BTreeMap<String, ManifestDependencyEntry>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum StdlibSelection {
    Profile(String),
    Allow(Vec<String>),
}

impl Default for StdlibSelection {
    fn default() -> Self {
        StdlibSelection::Profile("full".to_string())
    }
}

/// The JSON Schema of the settings file's settings, with their descriptions: the project's own
/// settings, which the language server reads when it loads the project, and `[package]`, which it
/// reads from a package's settings file when another project uses the package
/// (specification 14 §6.6.12).
#[must_use]
pub(crate) fn trust_lsp_toml_schema() -> Value {
    let mut schema: Value = schemars::schema_for!(ConfigFile).into();
    let manifest: Value = schemars::schema_for!(DependencyManifestFile).into();
    schema["properties"]["package"] = manifest["properties"]["package"].clone();
    if let (Some(definitions), Some(package)) = (
        schema["$defs"].as_object_mut(),
        manifest["$defs"].get("PackageSection"),
    ) {
        definitions.insert("PackageSection".to_owned(), package.clone());
    }
    schema
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
