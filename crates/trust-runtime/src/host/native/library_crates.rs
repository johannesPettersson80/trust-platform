//! The crates of the libraries that a project selects (specification 48 RU-90): each lies in its
//! library's folder, where the library's settings file names it, and declares the library's block
//! families.

use std::path::{Path, PathBuf};

use super::cargo_build::cargo_path;
use super::rust_pous::{self, LibraryFamily, Manifest, RustPouError};
use super::{settings, NativeError};
use crate::bundle_builder::Library;

/// The crate of a library that the project selects.
#[derive(Debug)]
pub(super) struct LibraryCrate {
    /// The library's name.
    pub(super) library: String,
    /// The crate's folder.
    pub(super) folder: PathBuf,
    /// Its folder as the project names it, with `/`; its whole path outside the project's folder.
    pub(super) label: String,
    /// The project's folder.
    pub(super) project: PathBuf,
    /// The folder of the library's Structured Text.
    pub(super) sources: PathBuf,
    /// Its package's name.
    pub(super) package: String,
    /// The crate's name as Rust code, and so the module's symbols, name it.
    pub(super) name: String,
    /// Its block families, in the order in which the kernel runs them.
    pub(super) families: Vec<LibraryFamily>,
}

impl LibraryCrate {
    /// Whether the source file `file`, which a build names by its path in the project's folder or by its
    /// whole path, is one of the library's Structured Text.
    pub(super) fn holds(&self, file: &str) -> bool {
        let file = cargo_path(&canonical(&self.project.join(file)));
        Path::new(&file).starts_with(cargo_path(&self.sources))
    }

    /// The folder of the library's Structured Text as messages name it.
    pub(super) fn sources_label(&self) -> String {
        rust_pous::label(&self.project, &self.sources)
    }
}

/// The crates of the libraries of the project in folder `project`, in the order of the libraries'
/// names in lower case; a library without `[native]` has none.
///
/// # Errors
///
/// [`NativeError::Settings`] for a settings file that does not read, and [`NativeError::Compile`] with
/// every rule that a crate breaks, each naming the library.
pub(super) fn read(project: &Path) -> Result<Vec<LibraryCrate>, NativeError> {
    // The libraries' folders and the labels of the sources are canonical paths.
    let project = &canonical(project);
    let mut crates: Vec<LibraryCrate> = Vec::new();
    let mut refused = Vec::new();
    for (library, settings, folder) in &with_crates(project)? {
        let name = &library.name;
        match read_crate(project, library, settings, folder) {
            Ok(found) => crates.push(found),
            Err(errors) => {
                refused.extend(
                    errors
                        .iter()
                        .map(|error| format!("{error} (the library {name})")),
                );
            }
        }
    }
    if refused.is_empty() {
        Ok(crates)
    } else {
        Err(NativeError::Compile(refused.join("\n")))
    }
}

/// The libraries of the project in folder `project` whose settings files name a crate, each with that file
/// and the crate's folder as it names it, in the order of the libraries' names in lower case.
///
/// # Errors
///
/// [`NativeError::Settings`] for a settings file that does not read.
fn with_crates(project: &Path) -> Result<Vec<(Library, PathBuf, String)>, NativeError> {
    let mut libraries = crate::bundle_builder::libraries(project)
        .map_err(|error| NativeError::Compile(format!("{error:#}")))?;
    libraries.sort_by_cached_key(|library| library.name.to_lowercase());
    let mut found = Vec::new();
    for library in libraries {
        if let Some((settings, folder)) = settings::library_crate(&library.folder)? {
            found.push((library, settings, folder));
        }
    }
    Ok(found)
}

/// The name and the crate's folder of each library with Rust code of the project in folder `project`, in the order
/// of [`read`]. The crates themselves are not read: a build refuses one that breaks a rule.
///
/// # Errors
///
/// [`NativeError::Settings`] for a settings file that does not read.
pub(crate) fn folders(project: &Path) -> Result<Vec<(String, PathBuf)>, NativeError> {
    let libraries = with_crates(&canonical(project))?.into_iter();
    libraries
        .map(|(library, settings, folder)| {
            let path = crate_folder(project, &library, &settings, &folder).map_err(|error| {
                NativeError::Compile(format!("{error} (the library {})", library.name))
            })?;
            Ok((library.name, path))
        })
        .collect()
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The folder must stay inside the library after following links too (RU-90).
fn crate_folder(
    project: &Path,
    library: &Library,
    settings: &Path,
    folder: &str,
) -> Result<PathBuf, RustPouError> {
    let path = library.folder.join(folder);
    if !rust_pous::inside(folder) || !canonical(&path).starts_with(canonical(&library.folder)) {
        let message = format!(
            "`[native] crate` names \"{folder}\": a library's crate lies in the library's own folder \
             (specification 48 RU-90)"
        );
        let settings = rust_pous::label(project, settings);
        return Err(RustPouError::of_file(&settings, message));
    }
    Ok(path)
}

/// The crate of `library`, whose settings file `settings` names its folder `folder`.
fn read_crate(
    project: &Path,
    library: &Library,
    settings: &Path,
    folder: &str,
) -> Result<LibraryCrate, Vec<RustPouError>> {
    let folder = crate_folder(project, library, settings, folder).map_err(|error| vec![error])?;
    let label = rust_pous::label(project, &folder.join("Cargo.toml"));
    let manifest = Manifest::read(&folder, label).map_err(|error| vec![error])?;
    let kept = rust_pous::check_library_crate(project, &folder, &manifest);
    let families = rust_pous::families(project, &manifest.root);
    match (kept, families) {
        (Ok(()), Ok(families)) => Ok(LibraryCrate {
            library: library.name.clone(),
            label: rust_pous::label(project, &folder),
            project: project.to_path_buf(),
            sources: canonical(&library.folder.join("src")),
            folder,
            package: manifest.package,
            name: manifest.name,
            families,
        }),
        (kept, families) => {
            let mut errors = kept.err().unwrap_or_default();
            errors.extend(families.err().unwrap_or_default());
            Err(errors)
        }
    }
}

#[cfg(test)]
#[path = "library_crates_tests.rs"]
mod tests;
