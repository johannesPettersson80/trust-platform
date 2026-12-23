//! The Rust code that the build of an isolated run reads where it lies (protocol annex E8.2): the crates of
//! the project's libraries (specification 48 RU-90) and the local crates that the project's cargo
//! configurations name (RU-75). The snapshot names each of them with the hash of its files, which the
//! run's revisions hold.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use trust_runtime_core::native::image::{FamilyRecord, Image};

use super::crate_files::{self, Unread};

/// A crate that a run is built with and that its snapshot has no copy of.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct CrateInPlace {
    pub whose: Whose,
    /// `sha256:<hex>` over its files.
    pub revision: String,
}

/// Which crate it is.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) enum Whose {
    /// That of the library with this name.
    Library(String),
    /// The one in this folder, which a cargo configuration of the project names.
    Folder(String),
}

impl std::fmt::Display for Whose {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Library(name) => write!(f, "of the library {name}"),
            Self::Folder(folder) => write!(f, "in {folder}"),
        }
    }
}

/// The crates of the project at `root` that a run's build reads where they lie: those of its libraries, in
/// the order in which a build takes them, and then those that its cargo configurations name.
///
/// # Errors
///
/// What a build refuses in a library's crate, a crate past the limits, and a file that cannot be read.
pub(super) fn read(root: &Path) -> Result<Vec<CrateInPlace>, String> {
    let libraries =
        crate::native::library_crate_folders(root).map_err(|error| error.to_string())?;
    let local = crate_files::configured_crates(root, !libraries.is_empty())?;
    let libraries = libraries
        .into_iter()
        .map(|(library, folder)| (Whose::Library(library), folder));
    let project = root.canonicalize().map_err(|error| error.to_string())?;
    let local = local.into_iter().map(|folder| {
        let named = crate::native::rust_pous::label(&project, &folder);
        (Whose::Folder(named), folder)
    });
    libraries
        .chain(local)
        .map(|(whose, folder)| {
            let revision = revision(&folder).map_err(|unread| match unread {
                Unread::TooLarge => format!(
                    "the Rust crate {whose} holds more than 256 files or 4 MiB, which an isolated run does \
                     not read"
                ),
                Unread::File(message) => message,
            })?;
            Ok(CrateInPlace { whose, revision })
        })
        .collect()
}

/// The hash over the files of the crate in `folder`, and of each crate in another folder that its manifests
/// name: of each file its path in its folder, its length and its bytes.
fn revision(folder: &Path) -> Result<String, Unread> {
    let mut hash = Sha256::new();
    let (mut folders, mut hashed) = (vec![folder.to_path_buf()], HashSet::new());
    while let Some(folder) = folders.pop() {
        let folder = folder.canonicalize().unwrap_or(folder);
        if !hashed.insert(folder.clone()) {
            continue;
        }
        let lock = crate::native::lock_of(&folder);
        let root = lock.parent().unwrap_or(&folder);
        let files = crate_files::contents(root, &folder, &[])?;
        hash.update((files.len() as u64).to_le_bytes());
        for (path, bytes) in files {
            for part in [path.as_bytes(), &bytes] {
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(part);
            }
            let manifest = root.join(path);
            if manifest.starts_with(&folder) {
                folders.extend(crate_files::crates_outside(&manifest, &bytes, &folder));
            }
        }
    }
    Ok(format!("sha256:{}", hex::encode(hash.finalize())))
}

/// Checks that the crates `built`, with which a run was requested, are still those of the project at `root`, and
/// all of them.
///
/// # Errors
///
/// The first crate whose code differs or that came or went, and those of [`read`].
pub(super) fn check_unchanged(root: &Path, built: &[CrateInPlace]) -> Result<(), String> {
    let now = read(root)?;
    let gone = built.iter().find(|krate| !now.contains(krate));
    match gone.or_else(|| now.iter().find(|krate| !built.contains(krate))) {
        Some(CrateInPlace { whose, .. }) => Err(format!(
            "the Rust code {whose} changed after the run was requested"
        )),
        None => Ok(()),
    }
}

/// Checks that `crates`, those of the project's folder, hold every library whose Rust code the loaded
/// program `image` runs: without its code a library's blocks do nothing.
///
/// # Errors
///
/// The first library that the folder does not have.
pub(super) fn check_complete(image: &Image<'_>, crates: &[CrateInPlace]) -> Result<(), String> {
    if !image.has_library_code() {
        return Ok(());
    }
    let families = image
        .table::<FamilyRecord>()
        .map_err(|error| error.to_string())?;
    for family in families.iter() {
        let library = Whose::Library(image.string(family.library).unwrap_or_default().to_owned());
        if !crates.iter().any(|found| found.whose == library) {
            return Err(format!(
                "the loaded program runs Rust code {library}, which the project's folder does not have"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "crates_in_place_tests.rs"]
mod tests;
