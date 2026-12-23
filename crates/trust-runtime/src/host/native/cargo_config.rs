//! The cargo configuration of a program's build (specification 48 RU-75): what the project's own says
//! about where crates come from, and nothing from outside the project.
//!
//! Cargo reads `.cargo/config.toml` in the folder it runs in and in every folder above it, the user's home
//! among them, and nothing makes it leave them out. So the build runs its cargo in the root folder and
//! gives it the project's part with `--config`. The folders with downloaded crates it reads itself
//! (`crate_sources`).

use std::path::{Path, PathBuf};

use super::cargo_build::cargo_path;
use super::NativeError;

/// The names of cargo's configuration, from the folder that it is for. Where both files are, cargo reads
/// the first, the older name.
const CONFIGURATIONS: [&str; 2] = [".cargo/config", ".cargo/config.toml"];

/// The names under which `[patch]` patches the crates of crates.io.
const CRATES_IO: [&str; 2] = ["crates-io", "https://github.com/rust-lang/crates.io-index"];

/// The folder in which the build's cargo, whose home is `cargo_home`, runs: the root folder of the drive
/// that `folder`, an absolute path, lies on.
///
/// # Errors
///
/// [`NativeError::Toolchain`] when that folder or the home holds a configuration, which cargo would read
/// for every project.
pub(super) fn root_folder(folder: &Path, cargo_home: &Path) -> Result<PathBuf, NativeError> {
    let folder = PathBuf::from(cargo_path(folder));
    let root = folder.ancestors().last().unwrap_or(&folder);
    match configuration_for_all(root, cargo_home) {
        Some(file) => Err(NativeError::Toolchain(format!(
            "{} is a cargo configuration for every project of this computer, and no build of a program \
             may depend on one: move its settings to the folders that need them (specification 48 RU-75)",
            file.display()
        ))),
        None => Ok(root.to_path_buf()),
    }
}

/// The configuration that a cargo with the home `cargo_home`, which runs in the folder `root`, reads for
/// every project.
fn configuration_for_all(root: &Path, cargo_home: &Path) -> Option<PathBuf> {
    let in_home = ["config", "config.toml"].map(|name| cargo_home.join(name));
    configuration_of(root).or_else(|| in_home.into_iter().find(|file| file.is_file()))
}

/// The configuration that cargo reads in `folder`.
pub(crate) fn configuration_of(folder: &Path) -> Option<PathBuf> {
    let mut files = CONFIGURATIONS.iter().map(|name| folder.join(name));
    files.find(|file| file.is_file())
}

/// What the configuration `text` of the folder `folder` says about where crates come from: the tables
/// `[source]` and `[patch]`, the list `paths` and the `index` of each of its `[registries]`. The folders in
/// it, which cargo reads from `folder`, are absolute.
///
/// # Errors
///
/// Why `text` is no configuration.
pub(crate) fn sources(text: &str, folder: &Path) -> Result<toml::Table, String> {
    let mut configuration: toml::Table = toml::from_str(text).map_err(|error| error.to_string())?;
    let in_place = |value: &mut toml::Value| {
        if let Some(path) = value.as_str().filter(|path| Path::new(path).is_relative()) {
            *value = toml::Value::String(cargo_path(&folder.join(path)));
        }
    };
    for (_, source) in tables_of(configuration.get_mut("source")) {
        source.get_mut("directory").into_iter().for_each(in_place);
    }
    for (_, patches) in tables_of(configuration.get_mut("patch")) {
        for (_, patch) in patches {
            patch.get_mut("path").into_iter().for_each(in_place);
        }
    }
    if let Some(paths) = configuration.get_mut("paths") {
        let paths = paths.as_array_mut().into_iter().flatten();
        paths.for_each(in_place);
    }
    for (_, registry) in tables_of(configuration.get_mut("registries")) {
        registry.retain(|key, _| key == "index");
    }
    configuration.retain(|key, _| ["source", "patch", "paths", "registries"].contains(&key));
    Ok(configuration)
}

/// The folders of the local crates that a build takes from the configuration `text` of the folder `folder`: those in
/// its `[patch]`, without the patches of the crates `own` ([`leave_out`]), and in its `paths`.
///
/// # Errors
///
/// Why `text` is no configuration.
pub(crate) fn local_crates(
    text: &str,
    folder: &Path,
    own: &[&str],
) -> Result<Vec<PathBuf>, String> {
    let mut taken = sources(text, folder)?;
    leave_out(&mut taken, own);
    let mut crates = Vec::new();
    for (_, patches) in tables_of(taken.get_mut("patch")) {
        let paths = patches
            .values()
            .filter_map(|patch| patch.get("path")?.as_str());
        crates.extend(paths.map(PathBuf::from));
    }
    let paths = taken.get("paths").and_then(toml::Value::as_array);
    let paths = paths.into_iter().flatten().filter_map(toml::Value::as_str);
    crates.extend(paths.map(PathBuf::from));
    Ok(crates)
}

/// Takes out of the configuration `taken` the patches of the crates.io crates `own`, which the build takes from
/// the toolchain (RU-12): for cargo they would win over the build's.
fn leave_out(taken: &mut toml::Table, own: &[&str]) {
    for (registry, patches) in tables_of(taken.get_mut("patch")) {
        if CRATES_IO.contains(&registry.trim_end_matches('/')) {
            patches.retain(|name, patch| {
                let package = patch.get("package").and_then(toml::Value::as_str);
                !own.contains(&package.unwrap_or(name))
            });
        }
    }
}

/// The tables in the table `value`, by their names.
fn tables_of(value: Option<&mut toml::Value>) -> impl Iterator<Item = (&str, &mut toml::Table)> {
    let tables = value.and_then(toml::Value::as_table_mut).into_iter();
    tables.flat_map(|table| {
        table
            .iter_mut()
            .filter_map(|(name, value)| Some((name.as_str(), value.as_table_mut()?)))
    })
}

/// What the cargo configurations of a project give its build.
#[derive(Debug, Default)]
pub(super) struct Configured {
    /// The files for cargo's `--config`: the settings of a later one win, as those of the nearer folder do
    /// for cargo.
    pub(super) files: Vec<PathBuf>,
    /// The folders with downloaded crates, as `cargo vendor` writes them.
    pub(super) vendored: Vec<PathBuf>,
    /// The indexes of the named registries that a manifest can select.
    pub(super) registries: std::collections::BTreeMap<String, String>,
}

/// Reads what the configurations of `folders`, the project's and its crate's, say about where crates come
/// from ([`sources`]), and writes what cargo itself reads of it into the build's folder `work`, without the patches
/// of the crates `own` ([`leave_out`]).
///
/// # Errors
///
/// [`NativeError::Compile`] naming a configuration that does not read, and [`NativeError::Toolchain`] when
/// a file cannot be written.
pub(super) fn write_sources(
    folders: &[&Path],
    own: &[&str],
    work: &Path,
) -> Result<Configured, NativeError> {
    let mut configured = Configured::default();
    // The sources by their names; what the nearer folder says of one wins, as for cargo.
    let mut downloaded = toml::Table::new();
    for folder in folders {
        let Some(file) = configuration_of(folder) else {
            continue;
        };
        let unread = |error: String| NativeError::Compile(format!("{}: {error}", file.display()));
        let text = std::fs::read_to_string(&file).map_err(|error| unread(error.to_string()))?;
        let mut table = sources(&text, folder).map_err(unread)?;
        leave_out(&mut table, own);
        for (name, registry) in tables_of(table.get_mut("registries")) {
            if let Some(index) = registry.get("index").and_then(toml::Value::as_str) {
                configured
                    .registries
                    .insert(name.to_owned(), index.to_owned());
            }
        }
        for (name, source) in tables_of(table.remove("source").as_mut()) {
            let empty = || toml::Table::new().into();
            let named = downloaded.entry(name).or_insert_with(empty);
            if let Some(named) = named.as_table_mut() {
                named.extend(std::mem::take(source));
            }
        }
        if table.is_empty() {
            continue;
        }
        let copy = work.join(format!("sources-{}.toml", configured.files.len()));
        let failed = |error: String| NativeError::Toolchain(format!("{}: {error}", copy.display()));
        let text = toml::to_string(&table).map_err(|error| failed(error.to_string()))?;
        std::fs::write(&copy, text).map_err(|error| failed(error.to_string()))?;
        configured.files.push(copy);
    }
    let folders = downloaded
        .values()
        .filter_map(|source| source.get("directory")?.as_str());
    configured.vendored.extend(folders.map(PathBuf::from));
    Ok(configured)
}

/// Cargo's `report` of a build that could not start, with what the user can do about a crate that the
/// build does not have. Cargo's own advice is to leave out `--offline`, which is the build's (RU-10).
/// `krate` is the folder, as the project names it, of the crate that needs it, the project's or that of its
/// library `library`.
pub(super) fn missing_crate(report: &str, krate: &str, library: Option<&str>) -> String {
    const OFFLINE: &str = "--offline";
    // A project whose configuration names a folder that is not there, such as a clone without `vendor/`.
    const NO_FOLDER: &str = "failed to read root of directory source";
    if !report.contains(OFFLINE) && !report.contains(NO_FOLDER) {
        return report.to_owned();
    }
    let advice = |line: &str| {
        line.contains(OFFLINE) && (line.starts_with("note: ") || line.starts_with("help: "))
    };
    let kept: Vec<&str> = report.lines().filter(|line| !advice(line)).collect();
    let folder = match krate {
        "." => "the project's folder".to_owned(),
        krate => format!("`{krate}/`"),
    };
    format!(
        "{}\nThe build downloads no crate: {}",
        kept.join("\n"),
        how_to_vendor(library, &folder)
    )
}

/// What brings the crates into `folder` that the crate there, the project's or that of its library `library`,
/// is built from.
pub(super) fn how_to_vendor(library: Option<&str>, folder: &str) -> String {
    match library {
        None => format!(
            "run `cargo vendor` in {folder} and write the lines that it prints into `.cargo/config.toml` \
             there (specification 48 RU-10). The guide \"Rust POUs\" shows each step under \"Use other \
             crates\""
        ),
        Some(library) => format!(
            "who makes the library {library} runs `cargo vendor` in {folder} (specification 48 RU-91)"
        ),
    }
}

#[cfg(test)]
#[path = "cargo_config_tests.rs"]
mod tests;
