//! The manifest of a crate that the build compiles, the project's or a library's, as far as the build
//! reads it (specification 48 RU-08, RU-90).

use std::path::{Path, PathBuf};

use super::RustPouError;

/// A crate's `Cargo.toml`.
#[derive(Debug)]
pub(in crate::native) struct Manifest {
    /// The file, as messages name it.
    pub(super) label: String,
    /// The crate's package.
    pub(in crate::native) package: String,
    /// The crate's name as Rust code names it: `[lib] name`, else the package's name with `_` for
    /// `-`.
    pub(in crate::native) name: String,
    /// The crate's root file: `[lib] path`, else `src/lib.rs` of the crate's folder.
    pub(in crate::native) root: PathBuf,
    pub(super) table: toml::Table,
}

impl Manifest {
    /// Reads the manifest of the crate in `folder`, which messages name `label`.
    ///
    /// # Errors
    ///
    /// A manifest that cannot be read, is not TOML or names no package.
    pub(in crate::native) fn read(folder: &Path, label: String) -> Result<Self, RustPouError> {
        let whole = |message: String| RustPouError::of_file(&label, message);
        let text = std::fs::read_to_string(folder.join("Cargo.toml"))
            .map_err(|error| whole(error.to_string()))?;
        let table: toml::Table = toml::from_str(&text).map_err(|error| whole(error.to_string()))?;
        let given = |section: &str, key: &str| {
            let value = table.get(section)?.get(key)?;
            value.as_str().map(str::to_string)
        };
        let package = given("package", "name")
            .ok_or_else(|| whole("the crate's manifest names no package".into()))?;
        let name = given("lib", "name").unwrap_or_else(|| package.clone());
        let root = given("lib", "path").unwrap_or_else(|| "src/lib.rs".into());
        Ok(Self {
            package,
            name: name.replace('-', "_"),
            root: folder.join(root),
            label,
            table,
        })
    }
}
