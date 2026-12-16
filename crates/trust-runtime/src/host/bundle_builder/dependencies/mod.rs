//! A project's `[dependencies]`, resolved by one resolver for the language server and the build
//! (specification 14, "Intended usage split" and "Dependency graph, trust, and lock integrity").
//!
//! The language server resolves online: it clones and fetches a `git` dependency into the
//! project's `.trust-lsp/deps/git` cache, checks out the commit that it resolves to, and records
//! every resolved source in the lock file (`trust-lsp.lock`). `trust-runtime build`, `check` and
//! `trust-dev test --project` resolve the same graph offline: they take a `git` dependency from
//! that cache at its pinned or locked commit, and never clone, fetch, check out or write the lock.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

mod git;
mod lock;
mod resolve;
#[cfg(test)]
pub(super) mod tests;

pub use git::{extract_git_host, validate_git_source_policy};
use git::{resolve_git_revision, rev_parse_commit, run_git_command};
pub use lock::{
    dependency_lock_path, dependency_lock_version, load_dependency_lock, sanitize_for_path,
    stable_hash_hex, write_dependency_lock, DependencyLockEntry, DependencyLockFile,
};
pub use resolve::{parse_project_dependencies, resolve_manifest_dependencies};

/// The lock file of a project whose `[build]` names none.
pub const DEFAULT_DEPENDENCY_LOCKFILE: &str = "trust-lsp.lock";

/// One `[dependencies]` entry as a settings file writes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ManifestDependencyEntry {
    /// `Name = "path"`: the package's folder.
    Path(String),
    /// `Name = { ... }`: a folder or a git repository, with its version and pin.
    Detailed(ManifestDependencySection),
}

/// A `[dependencies]` entry written as a table.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ManifestDependencySection {
    /// The package's folder, relative to the settings file's folder.
    pub path: Option<String>,
    /// The package's git repository: a URL or a local repository.
    pub git: Option<String>,
    /// The `[package] version` that the package must have.
    pub version: Option<String>,
    /// The git commit to use.
    pub rev: Option<String>,
    /// The git tag to use.
    pub tag: Option<String>,
    /// The git branch to use.
    pub branch: Option<String>,
}

/// A package's settings file as the resolver reads it.
#[derive(Debug, Default, Deserialize)]
pub struct DependencyManifestFile {
    /// The package's own `[package]` section.
    #[serde(default)]
    pub package: PackageSection,
    /// The packages that the package uses.
    #[serde(default)]
    pub dependencies: BTreeMap<String, ManifestDependencyEntry>,
}

/// A settings file's `[package]` section.
#[derive(Debug, Default, Deserialize)]
pub struct PackageSection {
    /// The package's version, which a dependency's `version` must match.
    pub version: Option<String>,
}

/// How a resolution runs: a project's `[build]` dependency settings.
#[derive(Debug, Clone)]
pub struct DependencySettings {
    /// Whether the resolution stays off the network and leaves the git cache and the lock file
    /// as they are.
    pub dependencies_offline: bool,
    /// Whether every dependency must match the lock file.
    pub dependencies_locked: bool,
    /// The lock file, relative to the project's folder unless absolute.
    pub dependency_lockfile: PathBuf,
}

impl DependencySettings {
    /// The settings that a project's `[build]` section writes: `lockfile` trimmed, the default
    /// lock file when it is absent or blank.
    #[must_use]
    pub fn new(lockfile: Option<&str>, locked: bool, offline: bool) -> Self {
        let lockfile = lockfile
            .map(str::trim)
            .filter(|lockfile| !lockfile.is_empty())
            .unwrap_or(DEFAULT_DEPENDENCY_LOCKFILE);
        Self {
            dependencies_offline: offline,
            dependencies_locked: locked,
            dependency_lockfile: PathBuf::from(lockfile),
        }
    }
}

/// The source of a `git` dependency.
#[derive(Debug, Clone)]
pub struct GitDependency {
    /// The repository's URL or local path, trimmed.
    pub url: String,
    /// The commit that the entry pins.
    pub rev: Option<String>,
    /// The tag that the entry pins.
    pub tag: Option<String>,
    /// The branch that the entry follows.
    pub branch: Option<String>,
}

/// A package dependency declared in `[dependencies]`.
#[derive(Debug, Clone)]
pub struct ProjectDependency {
    /// The name that the entry gives the package.
    pub name: String,
    /// The package's folder, for a `path` dependency.
    pub path: Option<PathBuf>,
    /// The package's repository, for a `git` dependency.
    pub git: Option<GitDependency>,
    /// The version that the package must have.
    pub version: Option<String>,
}

/// A reason why a dependency does not resolve, with its stable code (`L001` to `L007`).
#[derive(Debug, Clone)]
pub struct DependencyResolutionIssue {
    /// The stable code of specification 14.
    pub code: &'static str,
    /// The dependency that the issue is about, or `lockfile`.
    pub dependency: String,
    /// What is wrong, naming the dependency.
    pub message: String,
}

/// The supply-chain policy of `[dependency_policy]`.
#[derive(Debug, Clone, Default)]
pub struct DependencyPolicy {
    /// The git hosts that a dependency may come from, lowercase; empty for any.
    pub allowed_git_hosts: Vec<String>,
    /// Whether a dependency may come over plain HTTP.
    pub allow_http: bool,
    /// Whether a dependency may come over SSH.
    pub allow_ssh: bool,
}

impl DependencyPolicy {
    /// The policy that a `[dependency_policy]` section writes: each host trimmed and lowercase,
    /// blank and repeated hosts left out.
    #[must_use]
    pub fn new(allowed_git_hosts: Vec<String>, allow_http: bool, allow_ssh: bool) -> Self {
        let mut hosts: Vec<String> = Vec::new();
        for host in allowed_git_hosts {
            let host = host.trim().to_ascii_lowercase();
            if !host.is_empty() && !hosts.contains(&host) {
                hosts.push(host);
            }
        }
        Self {
            allowed_git_hosts: hosts,
            allow_http,
            allow_ssh,
        }
    }
}

/// A dependency that resolved: a package's folder and what it declares.
#[derive(Debug, Clone)]
pub struct ResolvedPackage {
    /// The name that the declaring entry gives the package.
    pub name: String,
    /// The package's folder: its canonical path, or its checkout in the git cache.
    pub path: PathBuf,
    /// The package's own `[package] version`.
    pub version: Option<String>,
    /// The packages that it declares in turn.
    pub dependencies: Vec<PackageRequirement>,
}

/// A package that a resolved package declares.
#[derive(Debug, Clone)]
pub struct PackageRequirement {
    /// The declared name.
    pub name: String,
    /// The declared version.
    pub version: Option<String>,
}

#[derive(Debug, Clone)]
struct ResolvedGitDependency {
    path: PathBuf,
    rev: String,
}

#[derive(Debug, Clone)]
enum RevisionSelector {
    Rev(String),
    Tag(String),
    Branch(String),
    DefaultHead,
}

/// The settings file of the folder `root`, by the names that it may have.
fn find_manifest(root: &Path) -> Option<PathBuf> {
    super::PROJECT_SETTINGS_FILES
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())
}

fn normalize_optional_string(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

fn resolve_optional_path(root: &Path, entry: &str) -> Option<PathBuf> {
    let entry = entry.trim();
    if entry.is_empty() {
        return None;
    }
    let path = PathBuf::from(entry);
    Some(normalize_path(if path.is_absolute() {
        path
    } else {
        root.join(path)
    }))
}

fn normalize_path(path: PathBuf) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(component.as_os_str());
                }
            }
            Component::Normal(value) => normalized.push(value),
            Component::RootDir | Component::Prefix(_) => normalized.push(component.as_os_str()),
        }
    }
    normalized
}
