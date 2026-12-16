//! The lock file (`trust-lsp.lock`, schema version 1) and the names of the git cache's
//! checkouts (specification 14, "Dependency graph, trust, and lock integrity").

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The source that one dependency resolved to, as the lock file records it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum DependencyLockEntry {
    /// A `path` dependency's canonical folder.
    Path {
        /// The canonical folder.
        path: String,
    },
    /// A `git` dependency's exact URL and full commit.
    Git {
        /// The repository's URL as the entry writes it.
        url: String,
        /// The full commit that it resolved to.
        rev: String,
    },
}

/// The lock file's contents.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyLockFile {
    /// The schema version, 1.
    #[serde(default = "dependency_lock_version")]
    pub version: u32,
    /// Each resolved dependency by its name.
    #[serde(default)]
    pub dependencies: BTreeMap<String, DependencyLockEntry>,
}

impl Default for DependencyLockFile {
    fn default() -> Self {
        Self {
            version: dependency_lock_version(),
            dependencies: BTreeMap::new(),
        }
    }
}

/// The lock file of the project in `root`: `build`'s lock file, relative to `root` unless absolute.
pub fn dependency_lock_path(root: &Path, build: &super::DependencySettings) -> PathBuf {
    if build.dependency_lockfile.is_absolute() {
        build.dependency_lockfile.clone()
    } else {
        root.join(&build.dependency_lockfile)
    }
}

/// The lock file at `path`, empty when there is none.
///
/// # Errors
///
/// The file cannot be read or parsed, or has another schema version.
pub fn load_dependency_lock(path: &Path) -> Result<DependencyLockFile, String> {
    if !path.is_file() {
        return Ok(DependencyLockFile::default());
    }
    let content = std::fs::read_to_string(path).map_err(|err| {
        format!(
            "failed to read dependency lock file {}: {err}",
            path.display()
        )
    })?;
    let lock: DependencyLockFile = toml::from_str(&content).map_err(|err| {
        format!(
            "failed to parse dependency lock file {}: {err}",
            path.display()
        )
    })?;
    if lock.version != dependency_lock_version() {
        return Err(format!(
            "unsupported dependency lock file version {} in {} (expected {})",
            lock.version,
            path.display(),
            dependency_lock_version()
        ));
    }
    Ok(lock)
}

/// Writes the lock file at `path` with `dependencies`: a temporary file beside it, synced and
/// renamed over it, so that the lock is either the previous one or the whole new one.
///
/// # Errors
///
/// The lock cannot be encoded or written; the previous lock is then unchanged.
pub fn write_dependency_lock(
    path: &Path,
    dependencies: BTreeMap<String, DependencyLockEntry>,
) -> Result<(), String> {
    let lock = DependencyLockFile {
        version: dependency_lock_version(),
        dependencies,
    };
    let content = toml::to_string_pretty(&lock)
        .map_err(|err| format!("failed to encode dependency lock file: {err}"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            format!(
                "failed to create dependency lock parent {}: {err}",
                parent.display()
            )
        })?;
    }
    // A sibling temporary file, synced and renamed over the lock, so that a failed or interrupted
    // write leaves the previous lock as it was (specification 14).
    crate::deployment::program_store::write_atomic(path, content.as_bytes()).map_err(|err| {
        format!(
            "failed to write dependency lock file {}: {err}",
            path.display()
        )
    })
}

/// The lock file's schema version.
#[must_use]
pub fn dependency_lock_version() -> u32 {
    1
}

/// `value` as a part of a cache folder's name: ASCII letters and digits lowercase, every other
/// character `-`, without leading or trailing `-`.
#[must_use]
pub fn sanitize_for_path(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// The 16 hexadecimal digits that tell apart the cache folders of one name: the 64-bit FNV-1a hash
/// of `value`'s bytes, which is the same in every release (specification 14: "Cache directory
/// names are stable across processes"; std's `DefaultHasher` may change between Rust releases).
#[must_use]
pub fn stable_hash_hex(value: &str) -> String {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let hash = value.bytes().fold(OFFSET_BASIS, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    });
    format!("{hash:016x}")
}
