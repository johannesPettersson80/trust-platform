//! The files that the Rust code of a program image comes from, for the hash of a measured time
//! (specification 48 RU-48): of the project's crate, of its libraries' crates, and of each crate in a folder
//! that one of these or the project's cargo configurations name. The version of the bundle stands for what
//! the toolchain brings, and the locks for what a registry or a repository does.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use sha2::{Digest, Sha256};

use crate::native::cargo_config::{configuration_of, local_crates};
use crate::native::cargo_workspace::Workspace;
use crate::native::{lock_of, Toolchain};

/// The folders beside a crate's `src/` that hold none of the image's code: what builds write, the copies that
/// the locks pin and what tools keep.
const OTHERS: [&str; 5] = ["target", "build", "vendor", "node_modules", ".git"];
/// The folders of a crate with programs of their own.
const PROGRAMS: [&str; 3] = ["tests", "benches", "examples"];

/// The hash of the Rust code of the project in `project`, whose crate, when it has one, lies in `folder`. It
/// does not depend on where the project lies. `originals` holds the project's own text of each file that the
/// copy of an isolated run changed.
///
/// # Errors
///
/// The text of a file or a folder that cannot be read, and of a settings file or a cargo configuration that
/// does not read.
pub(super) fn hash(
    project: &Path,
    folder: &Path,
    mut crates: Vec<PathBuf>,
    originals: &BTreeMap<PathBuf, String>,
) -> Result<[u8; 32], String> {
    let originals = Originals::new(originals);
    let toolchain = Toolchain::find().ok();
    let own = toolchain
        .as_ref()
        .map(Toolchain::own_crates)
        .unwrap_or_default();
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let mut hash = Sha256::new();
    let mut places = vec![project];
    if folder.join("Cargo.toml").is_file() {
        crates.push(folder.to_path_buf());
        if folder != project {
            places.push(folder);
        }
    }
    for place in places {
        let Some(file) = configuration_of(place) else {
            continue;
        };
        let bytes = read(&file)?;
        let text = String::from_utf8_lossy(&bytes);
        let named = local_crates(&text, place, &own);
        crates.extend(named.map_err(|error| format!("{}: {error}", file.display()))?);
        add(&mut hash, &originals.read(&file)?);
    }
    let bundled: Vec<_> = toolchain
        .iter()
        .flat_map(|tools| tools.sdk.iter().chain(&tools.vendor))
        .filter_map(|path| path.canonicalize().ok())
        .collect();
    let (mut hashes, mut done) = (BTreeSet::new(), HashSet::new());
    // The selected Structured Text already accounts for the generated bindings (RU-39).
    if let Ok(bindings) = project.join(super::BINDINGS_FOLDER).canonicalize() {
        done.insert(bindings);
    }
    while let Some(folder) = crates.pop() {
        // One that is not there is none that a build could take.
        let Ok(place) = folder.canonicalize() else {
            continue;
        };
        if !bundled.iter().any(|root| place.starts_with(root)) && done.insert(place.clone()) {
            hashes.insert(of_crate(project, &place, &originals)?);
            crates.extend(
                Workspace::of(&place)
                    .path_dependencies(&place, &["dependencies", "build-dependencies"]),
            );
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

/// The project's own text of each file that the copy of an isolated run changed, by the file's place.
struct Originals<'a>(BTreeMap<PathBuf, &'a str>);

impl<'a> Originals<'a> {
    fn new(texts: &'a BTreeMap<PathBuf, String>) -> Self {
        let placed =
            |(file, text): (&PathBuf, &'a String)| Some((file.canonicalize().ok()?, text.as_str()));
        Self(texts.iter().filter_map(placed).collect())
    }

    /// The bytes of `file` as the project has them.
    fn read(&self, file: &Path) -> Result<Vec<u8>, String> {
        if !self.0.is_empty()
            && let Ok(place) = file.canonicalize()
            && let Some(text) = self.0.get(&place)
        {
            return Ok(text.as_bytes().to_vec());
        }
        read(file)
    }
}

fn add(hash: &mut Sha256, part: &[u8]) {
    hash.update(u64::try_from(part.len()).unwrap_or(u64::MAX).to_le_bytes());
    hash.update(part);
}

/// The hash of the code of the crate in `folder`: its manifest and its lock, every Rust file but those of its
/// tests, benches and examples, every file below `src/`, and each other file that a string of these Rust files
/// names, as `include_str!` and `#[path]` do. The project's `trust.toml` is none of them: it holds the measured
/// times themselves.
fn of_crate(project: &Path, folder: &Path, originals: &Originals<'_>) -> Result<[u8; 32], String> {
    let mut files = BTreeSet::new();
    collect(folder, Below::Crate, &mut files, &mut HashSet::new())?;
    let lock = lock_of(folder);
    let mut hash = Sha256::new();
    if lock == folder.join("Cargo.lock") {
        if lock.is_file() {
            files.insert(lock);
        }
    } else {
        add(
            &mut hash,
            &originals.read(&lock.with_file_name("Cargo.toml"))?,
        );
        if lock.is_file() {
            add(&mut hash, &read(&lock)?);
        }
    }
    let mut rust: Vec<PathBuf> = files.iter().filter(|file| is_rust(file)).cloned().collect();
    let mut scanned = HashSet::new();
    while let Some(file) = rust.pop() {
        if !scanned.insert(file.canonicalize().unwrap_or_else(|_| file.clone())) {
            continue;
        }
        for (named, source) in named_by(&read(&file)?, &file, folder) {
            files.insert(named.clone());
            if source || is_rust(&named) {
                rust.push(named);
            }
        }
    }
    let settings = project.join("trust.toml").canonicalize().ok();
    for file in &files {
        if settings.is_none() || file.canonicalize().ok() != settings {
            add(&mut hash, super::label(folder, file).as_bytes());
            add(&mut hash, &originals.read(file)?);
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
fn collect(
    folder: &Path,
    below: Below,
    files: &mut BTreeSet<PathBuf>,
    active: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", folder.display());
    let place = folder.canonicalize().map_err(failed)?;
    if !active.insert(place.clone()) {
        return Ok(());
    }
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let (path, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        if path.is_dir() {
            let other =
                OTHERS.contains(&&*name) || below == Below::Crate && PROGRAMS.contains(&&*name);
            match below {
                Below::Sources => collect(&path, Below::Sources, files, active)?,
                Below::Crate if name == "src" => collect(&path, Below::Sources, files, active)?,
                _ if !other => collect(&path, Below::Beside, files, active)?,
                _ => {}
            }
        } else if path.is_file() {
            let manifest = below == Below::Crate && name == "Cargo.toml";
            if below == Below::Sources || manifest || is_rust(&path) {
                files.insert(path);
            }
        }
    }
    active.remove(&place);
    Ok(())
}

/// The files that the strings of the Rust file `file` of the crate in `folder`, whose bytes are `bytes`, name:
/// seen from the file's folder, as `include_str!` sees them, or from the crate's, as behind
/// `env!("CARGO_MANIFEST_DIR")`.
fn named_by(bytes: &[u8], file: &Path, folder: &Path) -> Vec<(PathBuf, bool)> {
    let text = String::from_utf8_lossy(bytes);
    let Ok(tokens) = text.parse::<TokenStream>() else {
        return Vec::new();
    };
    let beside = file.parent().unwrap_or(folder);
    let mut files = Vec::new();
    let mut groups = vec![(tokens, None)];
    while let Some((tokens, included)) = groups.pop() {
        let tokens: Vec<_> = tokens.into_iter().collect();
        for (i, token) in tokens.iter().enumerate() {
            let before = &tokens[..i];
            let (name, path) = match token {
                TokenTree::Group(group) => {
                    let macro_name = match before {
                        [.., TokenTree::Ident(name), TokenTree::Punct(p)] if p.as_char() == '!' => {
                            Some(name)
                        }
                        _ => None,
                    };
                    if included.is_some() && macro_name.is_some_and(|name| name == "concat") {
                        // Only the direct literals form the path. An env! argument names a variable.
                        let name = group
                            .stream()
                            .into_iter()
                            .filter_map(|part| syn::parse2::<syn::LitStr>(part.into()).ok())
                            .map(|part| part.value())
                            .collect::<String>();
                        (name, false)
                    } else {
                        let contents = match macro_name {
                            Some(name) if name == "include" => Some(true),
                            Some(name) if name == "include_str" || name == "include_bytes" => {
                                Some(false)
                            }
                            _ => included,
                        };
                        groups.push((group.stream(), contents));
                        continue;
                    }
                }
                TokenTree::Literal(_) => {
                    let Ok(literal) = syn::parse2::<syn::LitStr>(token.clone().into()) else {
                        continue;
                    };
                    let path = matches!(before, [.., TokenTree::Ident(name), TokenTree::Punct(p)]
                        if name == "path" && p.as_char() == '=');
                    (literal.value(), path)
                }
                _ => continue,
            };
            if !path && included.is_none() && !name.contains('.') {
                continue;
            }
            for file in [
                beside.join(&name),
                folder.join(name.trim_start_matches('/')),
            ] {
                if file.is_file() {
                    files.push((file, path || included == Some(true)));
                }
            }
        }
    }
    files
}
