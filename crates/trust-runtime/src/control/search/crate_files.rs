//! The files of a project's Rust crate that an isolated run builds with (protocol annex E8.2;
//! specification 48): every file of the crate's folder except its outputs and vendored sources, with
//! the project's `trust.toml` and the cargo configurations of the project's folder and of the crate's, at
//! most [`MAX_FILES`] files and [`MAX_BYTES`] bytes. The run's build reads the crate's registry
//! dependencies where these configurations put them, its vendored sources in the project included: their
//! folders are made absolute into the project ([`write`]), and `Cargo.lock` pins those dependencies by the
//! checksums cargo checks.

use std::collections::{BTreeMap, HashSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use trust_hir::project::strip_windows_device_prefix;

use crate::native::cargo_config::{configuration_of, local_crates, sources};
use crate::native::cargo_workspace::Workspace;
use crate::native::{lock_of, Toolchain};

/// The most files the crate's copy holds.
pub(super) const MAX_FILES: usize = 256;
/// The most bytes the crate's copy holds.
pub(super) const MAX_BYTES: usize = 4 * 1024 * 1024;
/// The reason of a crate larger than the copy holds.
pub(super) const TOO_LARGE: &str =
    "the project's Rust crate holds more than 256 files or 4 MiB, which an isolated run does not copy";
/// The folders beside a crate's manifest that are not copied: outputs, vendored sources and tools' own. A
/// folder of the same name elsewhere, such as the module `src/build/`, is the crate's.
const SKIPPED: [&str; 5] = ["target", "build", "vendor", ".git", "node_modules"];
/// The dependency tables of a manifest whose entries may name a `path`.
const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Why a crate's files were not read.
#[derive(Debug)]
pub(super) enum Unread {
    /// The crate holds more than [`MAX_FILES`] files or [`MAX_BYTES`] bytes.
    TooLarge,
    /// The file or folder that cannot be read, and why.
    File(String),
}

/// One file of the crate's copy.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct CrateFile {
    /// The file's path relative to the project or its enclosing workspace, with `/`.
    pub path: String,
    /// The file's bytes, in base64: a crate may embed files that are not text.
    pub bytes: String,
}

/// The project's place in the copy and its crate files, in path order. Only a workspace
/// above the project needs a folder above it in the copy.
///
/// # Errors
///
/// [`TOO_LARGE`] for a crate past the limits, the dependency whose `path` leaves the crate's
/// folder, and a file that cannot be read.
pub(super) fn read(root: &Path) -> Result<(String, Vec<CrateFile>), String> {
    let absolute = std::path::absolute(root).map_err(|error| error.to_string())?;
    let root = absolute.as_path();
    let Some(folder) = crate_folder(root)? else {
        return Ok((String::new(), Vec::new()));
    };
    let workspace = Workspace::of(&folder);
    let (base, member) = match root.strip_prefix(&workspace.root) {
        Ok(member) => (workspace.root.as_path(), slashed(member)),
        Err(_) => (root, String::new()),
    };
    // Beside the crate the project's builds read these (specification 48 RU-75).
    let mut beside = vec![root.join("trust.toml")];
    beside.retain(|path| path.is_file());
    beside.extend([root, &folder].into_iter().filter_map(configuration_of));
    let found = contents(base, &folder, &beside).map_err(|unread| match unread {
        Unread::TooLarge => TOO_LARGE.to_owned(),
        Unread::File(message) => message,
    })?;
    let mut files = Vec::with_capacity(found.len());
    for (path, bytes) in found {
        let manifest = base.join(&path);
        if manifest.starts_with(&folder)
            && manifest
                .file_name()
                .is_some_and(|name| name == "Cargo.toml")
        {
            check_paths_inside(&manifest, &bytes, &folder)?;
        }
        files.push(CrateFile {
            path,
            bytes: base64::engine::general_purpose::STANDARD.encode(&bytes),
        });
    }
    Ok((member, files))
}

/// The folder of the crate of the project at `root`; none for a project without a crate.
fn crate_folder(root: &Path) -> Result<Option<PathBuf>, String> {
    let layout =
        crate::native::rust_pous::layout(root).map_err(|error| format!("trust.toml: {error}"))?;
    let folder = root.join(&layout.crate_folder);
    Ok(folder.join("Cargo.toml").is_file().then_some(folder))
}

/// The folders of the local crates that the cargo configurations of the project at `root` name, which a
/// build of its crate reads where they lie. One that is not there is left out: a build that needs it
/// says so.
///
/// # Errors
///
/// A configuration that does not read.
pub(super) fn configured_crates(root: &Path, libraries: bool) -> Result<Vec<PathBuf>, String> {
    let folder = crate_folder(root)?;
    if folder.is_none() && !libraries {
        return Ok(Vec::new());
    }
    let mut crates = Vec::new();
    // The build leaves out what they say of the toolchain's own crates; without a toolchain there is no build.
    let own = Toolchain::find().map(|toolchain| toolchain.own_crates());
    let own = own.unwrap_or_default();
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let extra = folder.as_deref().filter(|folder| *folder != root);
    for place in std::iter::once(root).chain(extra) {
        let Some(file) = configuration_of(place) else {
            continue;
        };
        let failed = |error: String| format!("{}: {error}", file.display());
        let text = std::fs::read_to_string(&file).map_err(|error| failed(error.to_string()))?;
        let named = local_crates(&text, place, &own).map_err(failed)?;
        crates.extend(named.iter().filter_map(|path| path.canonicalize().ok()));
    }
    crates.sort();
    crates.dedup();
    Ok(crates)
}

/// The files of the crate in `folder` without the [`SKIPPED`] folders, and those `beside` it, in the
/// order of their paths: each one's path in `root`, with `/`, and its bytes.
///
/// # Errors
///
/// [`Unread`].
pub(super) fn contents(
    root: &Path,
    folder: &Path,
    beside: &[PathBuf],
) -> Result<Vec<(String, Vec<u8>)>, Unread> {
    let mut paths = Vec::new();
    collect(folder, &mut paths, &mut HashSet::new())?;
    paths.extend_from_slice(beside);
    // Both copied and in-place crates take the manifest and lock of their workspace.
    let lock = lock_of(folder);
    if lock.starts_with(root) && !lock.starts_with(folder) {
        paths.push(lock.with_file_name("Cargo.toml"));
        if lock.is_file() {
            paths.push(lock);
        }
    }
    paths.sort();
    paths.dedup();
    if paths.len() > MAX_FILES {
        return Err(Unread::TooLarge);
    }
    let mut files = Vec::with_capacity(paths.len());
    let mut room = MAX_BYTES;
    for path in &paths {
        // No more of a file than fits, however large it is.
        let mut bytes = Vec::new();
        let file = std::fs::File::open(path).map_err(|error| unread(path, &error))?;
        let mut file = file.take(room as u64 + 1);
        file.read_to_end(&mut bytes)
            .map_err(|error| unread(path, &error))?;
        room = room.checked_sub(bytes.len()).ok_or(Unread::TooLarge)?;
        let relative = path
            .strip_prefix(root)
            .map_err(|_| Unread::File(format!("{} lies outside the project", path.display())))?;
        files.push((slashed(relative), bytes));
    }
    Ok(files)
}

fn unread(path: &Path, error: &std::io::Error) -> Unread {
    Unread::File(format!("{}: {error}", path.display()))
}

/// Writes `files` below `folder`, the project of an isolated run. A copied cargo configuration keeps what
/// a build takes of it ([`sources`]), its folders those of the project at `project`, so the run's build
/// reads the crates there. A path dependency of the crate stays in the copy. Returns the original
/// text of each changed file for RU-48.
///
/// # Errors
///
/// A path that leaves `folder`, bytes that are not base64, a configuration that does not read, and
/// a file that cannot be written.
pub(super) fn write(
    files: &[CrateFile],
    folder: &Path,
    project: &Path,
    member: &str,
) -> Result<BTreeMap<PathBuf, String>, String> {
    if Path::new(member)
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("the project leaves the workspace copy".into());
    }
    let mut manifests = Vec::new();
    for file in files {
        let relative = Path::new(&file.path);
        if relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(format!("the crate file {} leaves the project", file.path));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&file.bytes)
            .map_err(|error| format!("the crate file {}: {error}", file.path))?;
        let target = folder.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        std::fs::write(&target, &bytes)
            .map_err(|error| format!("{}: {error}", target.display()))?;
        if target.ends_with("Cargo.toml") {
            let text =
                String::from_utf8(bytes).map_err(|error| format!("{}: {error}", file.path))?;
            manifests.push((target, text));
        }
    }
    let folder = &folder.join(member);
    let layout =
        crate::native::rust_pous::layout(folder).map_err(|error| format!("trust.toml: {error}"))?;
    let mut originals = rebase_manifests(
        manifests,
        &project.join(&layout.crate_folder),
        &folder.join(&layout.crate_folder),
    )?;
    for place in ["", &layout.crate_folder] {
        let Some(copied) = configuration_of(&folder.join(place)) else {
            continue;
        };
        if originals.contains_key(&copied) {
            continue;
        }
        let name = copied.strip_prefix(folder).unwrap_or(&copied);
        let failed = |error: String| format!("{}: {error}", name.display());
        let text = std::fs::read_to_string(&copied).map_err(|error| failed(error.to_string()))?;
        let taken = sources(&text, &project.join(place)).map_err(failed)?;
        let taken = toml::to_string(&taken).map_err(|error| failed(error.to_string()))?;
        std::fs::write(&copied, taken).map_err(|error| failed(error.to_string()))?;
        originals.insert(copied, text);
    }
    Ok(originals)
}

/// A member may inherit a path from another manifest. Resolve membership in the captured
/// workspace and change only the shared entries that its members actually use. Of a package beside
/// the crate, which is no part of the run, only the paths that lead into the crate change.
fn rebase_manifests(
    manifests: Vec<(PathBuf, String)>,
    original: &Path,
    copy: &Path,
) -> Result<BTreeMap<PathBuf, String>, String> {
    let folder =
        strip_windows_device_prefix(std::path::absolute(copy).map_err(|error| error.to_string())?);
    let rebase = |dependency: &mut toml::Value| -> Result<bool, String> {
        let Some(value) = dependency.get_mut("path") else {
            return Ok(false);
        };
        let Some(path) = value.as_str().filter(|path| Path::new(path).is_absolute()) else {
            return Ok(false);
        };
        let relative = place_in(Path::new(path), original).ok_or_else(|| outside(path))?;
        *value = toml::Value::String(folder.join(relative).to_string_lossy().into_owned());
        Ok(true)
    };
    let save = |file: &Path, table: &toml::Table| {
        let failed = |error: String| format!("{}: {error}", file.display());
        let text = toml::to_string(table).map_err(|error| failed(error.to_string()))?;
        std::fs::write(file, text).map_err(|error| failed(error.to_string()))
    };

    let mut parsed = Vec::new();
    for (file, text) in manifests {
        let mut table =
            toml::from_str(&text).map_err(|error| format!("{}: {error}", file.display()))?;
        let of_the_crate = file.starts_with(copy);
        let mut changed = false;
        let mut inherited = Vec::new();
        for (name, dependency) in dependency_tables(&mut table).into_iter().flatten() {
            if dependency.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                if of_the_crate {
                    inherited.push(name.clone());
                }
            } else {
                let rebased = rebase(dependency);
                changed |= if of_the_crate {
                    rebased?
                } else {
                    rebased.unwrap_or(false)
                };
            }
        }
        if changed {
            // A path that now leads into the copy can be what makes the crate a member there.
            save(&file, &table)?;
        }
        parsed.push((file, text, table, changed, inherited));
    }
    let mut shared = BTreeMap::<PathBuf, HashSet<String>>::new();
    for (file, _, _, _, inherited) in &parsed {
        if !inherited.is_empty() {
            let workspace = Workspace::of(file.parent().unwrap_or(copy));
            shared
                .entry(workspace.root.join("Cargo.toml"))
                .or_default()
                .extend(inherited.iter().cloned());
        }
    }

    let mut originals = BTreeMap::new();
    for (file, text, mut table, mut changed, _) in parsed {
        if let Some(names) = shared.get(&file)
            && let Some(entries) = table
                .get_mut("workspace")
                .and_then(|value| value.get_mut("dependencies"))
        {
            for name in names {
                if let Some(dependency) = entries.get_mut(name.as_str()) {
                    changed |= rebase(dependency)?;
                }
            }
        }
        if changed {
            save(&file, &table)?;
            originals.insert(file, text);
        }
    }
    Ok(originals)
}

/// Every file below `folder`, without the [`SKIPPED`] folders and with what a link names, as the compiler reads it.
/// Only a link back to a folder on this path is skipped. Two modules may name the same folder.
fn collect(
    folder: &Path,
    paths: &mut Vec<PathBuf>,
    read: &mut HashSet<PathBuf>,
) -> Result<(), Unread> {
    let place = folder
        .canonicalize()
        .map_err(|error| unread(folder, &error))?;
    if !read.insert(place.clone()) {
        return Ok(());
    }
    let beside_a_manifest = folder.join("Cargo.toml").is_file();
    let entries = std::fs::read_dir(folder).map_err(|error| unread(folder, &error))?;
    for entry in entries {
        let path = entry.map_err(|error| unread(folder, &error))?.path();
        // A link to nothing, such as an editor's lock, is none of the crate's files.
        let Ok(kind) = std::fs::metadata(&path) else {
            continue;
        };
        if kind.is_dir() {
            let name = path.file_name().and_then(|name| name.to_str());
            let skipped = name.is_some_and(|name| SKIPPED.contains(&name));
            if !(skipped && beside_a_manifest) {
                collect(&path, paths, read)?;
            }
        } else if kind.is_file() {
            if beside_a_manifest && path.ends_with("Cargo.lock") && path != lock_of(folder) {
                continue;
            }
            paths.push(path);
            if paths.len() > MAX_FILES {
                return Err(Unread::TooLarge);
            }
        }
    }
    read.remove(&place);
    Ok(())
}

/// Refuses a dependency of the manifest at `manifest`, whose text is `bytes`, whose `path` leaves
/// `folder`: its sources would not be in the copy.
fn check_paths_inside(manifest: &Path, bytes: &[u8], folder: &Path) -> Result<(), String> {
    let base = manifest.parent().unwrap_or(folder);
    let paths =
        paths_of(base, bytes).map_err(|error| format!("{}: {error}", manifest.display()))?;
    for (resolved, path) in paths {
        let inside = if Path::new(&path).is_absolute() {
            place_in(&resolved, folder).is_some()
        } else {
            normal(&resolved).starts_with(normal(folder))
        };
        if !inside {
            return Err(outside(&path));
        }
    }
    Ok(())
}

/// Where the absolute path `named` of a manifest lies in `folder`; none outside it. The manifest may name the
/// folder in another way than the project was opened, through a link for example.
fn place_in(named: &Path, folder: &Path) -> Option<PathBuf> {
    let below = |path: &Path, folder: &Path| path.strip_prefix(folder).map(Path::to_path_buf).ok();
    let folder = std::path::absolute(folder).ok()?;
    below(&normal(named), &normal(&folder))
        .or_else(|| below(&named.canonicalize().ok()?, &folder.canonicalize().ok()?))
}

fn outside(path: &str) -> String {
    format!("the Rust crate's dependency {path} lies outside its folder, which an isolated run does not copy")
}

/// The folders outside `folder` of the crates that its file `file`, whose bytes are `bytes`, names when it is
/// a manifest. One that does not read names none, and neither does a crate that is not there: a build
/// that needs them says so.
pub(super) fn crates_outside(file: &Path, bytes: &[u8], folder: &Path) -> Vec<PathBuf> {
    if file.file_name().is_none_or(|name| name != "Cargo.toml") {
        return Vec::new();
    }
    let base = file.parent().unwrap_or(folder);
    let paths = paths_of(base, bytes).unwrap_or_default();
    let folders = paths.into_iter().map(|(resolved, _)| resolved);
    let folder = normal(folder);
    folders
        .filter(|path| path.is_dir() && !normal(path).starts_with(&folder))
        .collect()
}

/// The `path` of each crate in a folder that the manifest with the bytes `bytes` names: its dependencies,
/// also those for a target and those it inherits from its workspace, and its patches.
///
/// # Errors
///
/// Why the bytes are no manifest.
fn paths_of(base: &Path, bytes: &[u8]) -> Result<Vec<(PathBuf, String)>, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let mut table = toml::from_str(text).map_err(|error| error.to_string())?;
    let workspace = Workspace::of(base);
    let tables = dependency_tables(&mut table);
    let paths = tables.into_iter().flatten().filter_map(|(name, krate)| {
        let (at, krate) = workspace.dependency(base, name, krate);
        let path = krate.get("path")?.as_str()?;
        Some((at.join(path), path.to_owned()))
    });
    Ok(paths.collect())
}

/// Readiness and the worker must follow the same declarations, including those for a target.
fn dependency_tables(manifest: &mut toml::Table) -> Vec<&mut toml::Table> {
    let mut tables = Vec::new();
    for (section, value) in manifest {
        let Some(table) = value.as_table_mut() else {
            continue;
        };
        match section.as_str() {
            "target" => {
                for (_, target) in table {
                    for (name, entry) in target.as_table_mut().into_iter().flatten() {
                        if DEPENDENCY_TABLES.contains(&name.as_str()) {
                            tables.extend(entry.as_table_mut());
                        }
                    }
                }
            }
            "patch" => tables.extend(
                table
                    .iter_mut()
                    .filter_map(|(_, patch)| patch.as_table_mut()),
            ),
            name if DEPENDENCY_TABLES.contains(&name) => tables.push(table),
            _ => {}
        }
    }
    tables
}

/// Resolve `..` and `.` without consulting the live project's files.
fn normal(path: &Path) -> PathBuf {
    let path = strip_windows_device_prefix(path.to_path_buf());
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(parts.last(), Some(Component::Normal(_))) {
                    parts.pop();
                } else {
                    parts.push(component);
                }
            }
            other => parts.push(other),
        }
    }
    parts.into_iter().collect::<PathBuf>()
}

/// `path` with `/` between its names.
fn slashed(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
#[path = "crate_files_tests.rs"]
mod tests;
