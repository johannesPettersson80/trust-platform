//! The sources of the crates that a program's Rust code is built from (specification 48 RU-10, RU-91). The
//! build copies each crate that the joined lock pins (`crate_locks`) from the vendored folders of the pin's
//! owners into a folder of its own, one for each registry and repository. Cargo reads these in their place,
//! and so finds the pinned crates and no others.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use super::cargo_build::cargo_path;
use super::cargo_config::how_to_vendor;
use super::crate_locks::{Owner, Pin, Pins, Source};

/// The registry crates.io as a lock writes it.
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// The file with which cargo lists a vendored crate's files.
const LISTING: &str = ".cargo-checksum.json";

/// What to do with a crate that is not the one that was vendored.
const CHANGED: &str = "a changed crate belongs into a folder of its own, which `[patch]` names";

/// Lays the crates `pins` of `owners` out in the folder `folder`, which then holds no others, and gives the
/// `[source]` tables of a cargo configuration that puts them in the place of their sources.
///
/// # Errors
///
/// For each owner the crates that its lock pins and no vendored folder holds, each crate of which two owners
/// have copies that differ (RU-91), and why a file cannot be read or written.
pub(super) fn lay_out(
    pins: &Pins,
    owners: &[Owner],
    folder: &Path,
) -> Result<toml::Table, Vec<String>> {
    let copies = owners.iter().map(|owner| copies(&owner.vendored));
    let copies: Vec<Vec<Copy>> = copies
        .collect::<Result<_, _>>()
        .map_err(|error| vec![error])?;
    let mut chosen = BTreeMap::<&Source, Vec<&Copy>>::new();
    let (mut missing, mut errors) = (BTreeMap::<usize, Vec<String>>::new(), Vec::new());
    for (pin, places) in pins {
        let mut held = places
            .iter()
            .flat_map(|place| &copies[*place])
            .filter(|copy| copy.is_of(pin));
        let Some(first) = held.next() else {
            if let Some(owner) = places.first() {
                missing.entry(*owner).or_default().push(pin.to_string());
            }
            continue;
        };
        if let Some(other) = held.find(|other| !other.agrees_with(first)) {
            errors.push(format!(
                "{} and {} hold the crate {pin} with two contents (specification 48 RU-91)",
                first.folder.display(),
                other.folder.display()
            ));
        }
        chosen.entry(&pin.source).or_default().push(first);
    }
    errors.extend(missing.iter().map(|(owner, crates)| {
        let Owner {
            library, folder, ..
        } = &owners[*owner];
        format!(
            "{}: no vendored folder holds {} as the `Cargo.lock` pins it, and the build downloads no crate: {}",
            folder.display(),
            crates.join(", "),
            how_to_vendor(library.as_deref(), "this folder")
        )
    }));
    if !errors.is_empty() {
        return Err(errors);
    }
    let lay = || {
        let mut settings = toml::Table::new();
        for (number, (source, crates)) in chosen.iter().enumerate() {
            let place = folder.join(number.to_string());
            for copy in crates {
                copy.lay_into(&place.join(copy.name()))?;
            }
            leave_only(&place, crates.iter().map(|copy| copy.name().into()))?;
            settings.extend(replacement(source, number, &place));
        }
        Ok(toml::Table::from_iter([(
            "source".to_owned(),
            settings.into(),
        )]))
    };
    lay().map_err(|error: String| vec![error])
}

/// The two tables that put the crates in `folder` in the place of `source`, the `number`-th of the build.
fn replacement(source: &Source, number: usize, folder: &Path) -> toml::Table {
    let laid = format!("trust-crates-{number}");
    let mut replaced = toml::Table::from_iter([("replace-with".to_owned(), laid.clone().into())]);
    let mut name = format!("trust-source-{number}");
    match source {
        Source::Registry(address) if address == CRATES_IO => "crates-io".clone_into(&mut name),
        Source::Registry(address) => {
            let index = address.strip_prefix("registry+").unwrap_or(address);
            replaced.insert("registry".to_owned(), index.into());
        }
        Source::Git { address, reference } => {
            replaced.insert("git".to_owned(), address.clone().into());
            if let Some((kind, value)) = reference {
                replaced.insert(kind.clone(), value.clone().into());
            }
        }
    }
    let folder = toml::Table::from_iter([("directory".to_owned(), cargo_path(folder).into())]);
    toml::Table::from_iter([(name, replaced.into()), (laid, folder.into())])
}

/// A crate in a vendored folder.
struct Copy {
    folder: PathBuf,
    package: Package,
    /// The text of its [`LISTING`].
    text: String,
    listing: Listing,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    /// A crate of a repository may leave it out.
    #[serde(default = "no_version")]
    version: String,
}

fn no_version() -> String {
    "0.0.0".to_owned()
}

#[derive(Deserialize)]
struct Listing {
    /// The SHA-256 of each file.
    #[serde(default)]
    files: BTreeMap<String, String>,
    /// That of the registry's archive; none for a crate of a repository.
    package: Option<String>,
}

/// The crates in the vendored folders `folders`. Cargo reads no folder without a [`LISTING`].
///
/// # Errors
///
/// Why a file does not read, naming it.
fn copies(folders: &[PathBuf]) -> Result<Vec<Copy>, String> {
    #[derive(Deserialize)]
    struct Manifest {
        package: Package,
    }
    let entries = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok());
    let folders = entries
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()));
    let copy = |folder: PathBuf| {
        let (manifest, listing) = (folder.join("Cargo.toml"), folder.join(LISTING));
        let Manifest { package } =
            toml::from_str(&read(&manifest)?).map_err(|error| about(&manifest, error))?;
        let text = read(&listing)?;
        Ok(Copy {
            listing: serde_json::from_str(&text).map_err(|error| about(&listing, error))?,
            folder,
            package,
            text,
        })
    };
    let listed = folders.filter(|folder| folder.join(LISTING).is_file());
    listed.map(copy).collect()
}

impl Copy {
    /// The name of the crate's folder in the build's.
    fn name(&self) -> String {
        format!("{}-{}", self.package.name, self.package.version)
    }

    fn is_of(&self, pin: &Pin) -> bool {
        let archive = match pin.source {
            Source::Registry(_) => Some(&pin.content),
            Source::Git { .. } => None,
        };
        self.package.name == pin.name
            && self.package.version == pin.version.to_string()
            && self.listing.package.as_ref() == archive
    }

    /// Whether the files that both copies list have one content. A `cargo vendor` of another version leaves
    /// other files out, such as a crate's tests.
    fn agrees_with(&self, other: &Self) -> bool {
        let other = &other.listing.files;
        let mut files = self.listing.files.iter();
        files.all(|(file, sum)| other.get(file).is_none_or(|other| other == sum))
    }

    /// Makes the folder `to` hold the crate's listed files and no others.
    ///
    /// # Errors
    ///
    /// Why a file cannot be read or written, and a file that is not the one that the crate lists.
    fn lay_into(&self, to: &Path) -> Result<(), String> {
        if !self.listing.files.contains_key("Cargo.toml") {
            let empty = format!("it does not list the crate's files: {CHANGED}");
            return Err(about(&self.folder.join(LISTING), empty));
        }
        // Written last, so what lies beside it is whole.
        let listing = to.join(LISTING);
        let there = std::fs::read_to_string(&listing).is_ok_and(|text| text == self.text);
        if !there && to.exists() {
            std::fs::remove_dir_all(to).map_err(|error| about(to, error))?;
        }
        for (name, sum) in &self.listing.files {
            let (file, copy) = (self.folder.join(name), to.join(name));
            let mut parts = Path::new(name).components();
            if !parts.all(|part| matches!(part, Component::Normal(_))) {
                return Err(about(
                    &self.folder.join(LISTING),
                    format!("{name} lies outside the crate"),
                ));
            }
            let bytes = std::fs::read(&file).map_err(|error| about(&file, error))?;
            if hex::encode(Sha256::digest(&bytes)) != *sum {
                let changed = format!("it is not the file that was vendored: {CHANGED}");
                return Err(about(&file, changed));
            }
            if !there {
                write(&copy, &bytes)?;
            }
        }
        if there {
            Ok(())
        } else {
            write(&listing, self.text.as_bytes())
        }
    }
}

/// Removes the folders from `folder` that are not in `names`.
fn leave_only(folder: &Path, names: impl Iterator<Item = OsString>) -> Result<(), String> {
    let names: BTreeSet<OsString> = names.collect();
    for entry in std::fs::read_dir(folder).map_err(|error| about(folder, error))? {
        let entry = entry.map_err(|error| about(folder, error))?;
        if !names.contains(&entry.file_name()) {
            let other = entry.path();
            std::fs::remove_dir_all(&other).map_err(|error| about(&other, error))?;
        }
    }
    Ok(())
}

fn read(file: &Path) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|error| about(file, error))
}

fn write(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let folder = file.parent().unwrap_or(file);
    let written = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(file, bytes));
    written.map_err(|error| about(file, error))
}

fn about(file: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", file.display())
}

#[cfg(test)]
#[path = "crate_sources_tests.rs"]
mod tests;
