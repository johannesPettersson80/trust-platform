//! The files that the Rust code of a program image comes from, for the hash of a measured time
//! (specification 48 RU-48): of the project's crate, of its libraries' crates, and of each crate in a folder
//! that one of these or the project's cargo configurations name. The version of the bundle stands for what
//! the toolchain brings, and the locks for what a registry or a repository does.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::native::cargo_config::{configuration_of, local_crates};
use crate::native::{library_crate_folders, lock_of, Toolchain};

/// The folders beside a crate's `src/` that hold none of the image's code: what builds write, the copies that
/// the locks pin and what tools keep.
const OTHERS: [&str; 5] = ["target", "build", "vendor", "node_modules", ".git"];
/// The folders of a crate with programs of their own.
const PROGRAMS: [&str; 3] = ["tests", "benches", "examples"];

/// The hash of the Rust code of the project in `project`, whose crate, when it has one, lies in `folder`. It
/// does not depend on where the project lies.
///
/// # Errors
///
/// The text of a file or a folder that cannot be read, and of a settings file or a cargo configuration that
/// does not read.
pub(super) fn hash(project: &Path, folder: &Path) -> Result<[u8; 32], String> {
    let own = Toolchain::find().map(|toolchain| toolchain.own_crates());
    let own = own.unwrap_or_default();
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let mut hash = Sha256::new();
    let libraries = library_crate_folders(project).map_err(|error| error.to_string())?;
    let mut crates: Vec<PathBuf> = libraries.into_iter().map(|(_, folder)| folder).collect();
    if folder.join("Cargo.toml").is_file() {
        crates.push(folder.to_path_buf());
        for place in [project, folder] {
            let Some(file) = configuration_of(place) else {
                continue;
            };
            let bytes = read(&file)?;
            let text = String::from_utf8_lossy(&bytes);
            let named = local_crates(&text, place, &own);
            crates.extend(named.map_err(|error| format!("{}: {error}", file.display()))?);
            add(&mut hash, &bytes);
        }
        // The lock of a cargo workspace, and the manifest whose settings its crates take.
        let lock = lock_of(folder);
        if !lock.starts_with(folder) {
            add(&mut hash, &read(&lock)?);
            add(&mut hash, &read(&lock.with_file_name("Cargo.toml"))?);
        }
    }
    let (mut hashes, mut done) = (BTreeSet::new(), HashSet::new());
    while let Some(folder) = crates.pop() {
        // One that is not there is none that a build could take.
        let Ok(place) = folder.canonicalize() else {
            continue;
        };
        if done.insert(place) {
            hashes.insert(of_crate(project, &folder)?);
            crates.extend(folders_of(&folder, &own));
        }
    }
    for krate in hashes {
        add(&mut hash, &krate);
    }
    Ok(hash.finalize().into())
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(file).map_err(|error| format!("{}: {error}", file.display()))
}

fn add(hash: &mut Sha256, part: &[u8]) {
    hash.update(u64::try_from(part.len()).unwrap_or(u64::MAX).to_le_bytes());
    hash.update(part);
}

/// The hash of the code of the crate in `folder`: its manifest and its lock, every Rust file but those of its
/// tests, benches and examples, every file below `src/`, and each other file that a string of these Rust files
/// names, as `include_str!` and `#[path]` do. The project's `trust.toml` is none of them: it holds the measured
/// times themselves.
fn of_crate(project: &Path, folder: &Path) -> Result<[u8; 32], String> {
    let mut files = BTreeSet::new();
    collect(folder, Below::Crate, &mut files)?;
    let mut rust: Vec<PathBuf> = files.iter().filter(|file| is_rust(file)).cloned().collect();
    while let Some(file) = rust.pop() {
        for named in named_by(&read(&file)?, &file, folder) {
            if files.insert(named.clone()) && is_rust(&named) {
                rust.push(named);
            }
        }
    }
    let settings = project.join("trust.toml").canonicalize().ok();
    let mut hash = Sha256::new();
    for file in &files {
        if settings.is_none() || file.canonicalize().ok() != settings {
            add(&mut hash, super::label(folder, file).as_bytes());
            add(&mut hash, &read(file)?);
        }
    }
    Ok(hash.finalize().into())
}

fn is_rust(file: &Path) -> bool {
    file.extension().is_some_and(|extension| extension == "rs")
}

/// Where a folder of a crate lies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Below {
    /// It is the crate's own.
    Crate,
    /// It is the crate's `src/` or lies in it.
    Sources,
    /// It lies beside `src/`.
    Beside,
}

/// Adds the files of `folder` that are the crate's code by their place or their name.
fn collect(folder: &Path, below: Below, files: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", folder.display());
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let (path, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        // A link to a folder is not followed: it may lead back to this one.
        let is_folder = entry.file_type().map_err(failed)?.is_dir();
        if is_folder {
            let other =
                OTHERS.contains(&&*name) || below == Below::Crate && PROGRAMS.contains(&&*name);
            match below {
                Below::Sources => collect(&path, Below::Sources, files)?,
                Below::Crate if name == "src" => collect(&path, Below::Sources, files)?,
                _ if !other => collect(&path, Below::Beside, files)?,
                _ => {}
            }
        } else if path.is_file() {
            let manifest = below == Below::Crate && ["Cargo.toml", "Cargo.lock"].contains(&&*name);
            if below == Below::Sources || manifest || is_rust(&path) {
                files.insert(path);
            }
        }
    }
    Ok(())
}

/// The files that the strings of the Rust file `file` of the crate in `folder`, whose bytes are `bytes`, name:
/// seen from the file's folder, as `include_str!` sees them, or from the crate's, as behind
/// `env!("CARGO_MANIFEST_DIR")`.
fn named_by(bytes: &[u8], file: &Path, folder: &Path) -> Vec<PathBuf> {
    let text = String::from_utf8_lossy(bytes);
    let beside = file.parent().unwrap_or(folder);
    text.split('"')
        .filter(|name| name.len() < 256 && name.contains('.') && !name.contains(['\n', '\0']))
        .map(|name| name.trim_start_matches('/'))
        .flat_map(|name| [beside.join(name), folder.join(name)])
        .filter(|path| path.is_file())
        .collect()
}

/// The folders of the crates that the crate in `folder` is built with and that its manifest, or the manifest
/// of its cargo workspace, names in a folder, without those of the toolchain, `own`.
fn folders_of(folder: &Path, own: &[&str]) -> Vec<PathBuf> {
    let manifest = |folder: &Path| -> toml::Table {
        let text = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
        toml::from_str(&text).unwrap_or_default()
    };
    let read = manifest(folder);
    let mut workspace = None;
    let targets = read.get("target").and_then(toml::Value::as_table);
    let targets = targets.into_iter().flatten();
    let targets = targets.filter_map(|(_, target)| target.as_table());
    let mut folders = Vec::new();
    for (section, crates) in std::iter::once(&read).chain(targets).flatten() {
        if !["dependencies", "build-dependencies"].contains(&section.as_str()) {
            continue;
        }
        for (name, used) in crates.as_table().into_iter().flatten() {
            if own.contains(&name.as_str()) {
                continue;
            }
            if let Some(path) = used.get("path").and_then(toml::Value::as_str) {
                folders.push(folder.join(path));
            } else if used.get("workspace").is_some() {
                let (at, shared) = workspace.get_or_insert_with(|| {
                    let mut above = folder.ancestors().map(|above| (above, manifest(above)));
                    let found = above.find(|(_, manifest)| manifest.contains_key("workspace"));
                    found.unwrap_or_else(|| (folder, toml::Table::new()))
                });
                let path = (|| {
                    let crates = shared.get("workspace")?.get("dependencies")?;
                    crates.get(name)?.get("path")?.as_str()
                })();
                folders.extend(path.map(|path| at.join(path)));
            }
        }
    }
    folders
}
