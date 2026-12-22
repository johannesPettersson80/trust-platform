//! The rules of the scan crate graph (specification 48 RU-09, RU-20): no crate of it but the SDK's
//! and those the SDK is built from has a build script or is a procedural macro, none of them holds
//! `unsafe` code or names what the SDK keeps for generated code, none depends on a crate of the SDK
//! that RU-12 does not publish for projects, and none has the library name of a crate that the checks
//! on the linked module know by its name. Since no procedural macro of the graph writes code, every
//! crate's code comes from its source text: the build looks there (`unsafe_code`) and names each place.
//! The graph is cargo's own, from its metadata of the build's package for the module's target. The
//! crates of the graph are also listed, with their sources and the checksums `Cargo.lock` pins, in the
//! program image's crate table (specification 44 §5.12, RU-79).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::rust_messages::CompiledCrate;
use super::unsafe_code::{self, Place};
use serde_json::Value;
use smol_str::SmolStr;
use trust_runtime_core::deployment::{CrateSource, RustCrate};

/// The SDK's crates that a crate outside the SDK may depend on, those RU-12 publishes for projects;
/// the others the SDK is built from serve the generated code (specification 48 RU-20).
const PUBLISHED: [&str; 4] = [
    "trust-plc",
    "trust-plc-macros",
    "trust-service",
    "trust-sim",
];

/// The kinds of a library among a package's targets: its crate types.
const LIBRARY_KINDS: [&str; 5] = ["lib", "rlib", "dylib", "cdylib", "staticlib"];

/// The libraries that the checks on the linked module know by their names (§9.4): the SDK's, whether
/// this module is built with them or not, the generated code's and the standard library's.
const KNOWN_LIBRARIES: [&str; 13] = [
    "trust_plc",
    "trust_plc_macros",
    "trust_service",
    "trust_sim",
    "trust_plc_abi",
    "trust_plc_lib",
    "trust_plc_mem",
    "trust_plc_decl",
    "trust_module",
    "trust_st",
    "core",
    "alloc",
    "compiler_builtins",
];

/// A package of the graph, as cargo's metadata describes it.
struct Package {
    name: String,
    /// The name of its library, which its functions' names in the module begin with.
    library: Option<String>,
    version: String,
    /// Where the package comes from as cargo names it: `registry+<index>` or `sparse+<index>`, a
    /// git repository's `git+<url>#<commit>`, and none for a folder.
    source: Option<String>,
    manifest: PathBuf,
    /// The kinds of its targets: `lib`, `custom-build`, `proc-macro` and the others.
    kinds: Vec<String>,
    /// The folder of its library's sources.
    sources: Option<PathBuf>,
}

/// The rules the graph of the build's `metadata` breaks, each as a message: `sdk` is the folder of
/// the SDK's crates, `vendor` that of the toolchain's copies of the crates that they are built from,
/// `crates` those of the project's crate and of its libraries' (RU-90), `bindings` the folder of layer 1
/// when the project's crate calls Structured Text, a package the build generates as it generates its own
/// (specification 48 RU-39).
pub(super) fn check(
    metadata: &Value,
    sdk: &Path,
    vendor: Option<&Path>,
    crates: &[&Path],
    bindings: Option<&Path>,
) -> Vec<String> {
    let (packages, dependencies) = graph(metadata);
    let crates: Vec<PathBuf> = crates.iter().map(|folder| canonical(folder)).collect();
    let spared = Spared::of(metadata, &packages, &dependencies, sdk, bindings);
    // The project's crate and its libraries' with every crate they are built with. The build's own
    // package lies inside a Rust-first project's crate folder, the project's own (RU-65), and is none of
    // these crates.
    let roots: Vec<&str> = packages
        .iter()
        .filter(|(id, package)| {
            !spared.generated.contains(*id) && crates.iter().any(|krate| package.lies_below(krate))
        })
        .map(|(id, _)| *id)
        .collect();
    let mut errors = spared.replaced(&packages, vendor);
    let mut ids: Vec<&str> = closure(&roots, &dependencies)
        .into_iter()
        .filter(|id| !spared.has(id))
        .collect();
    ids.sort_unstable();
    for id in ids {
        let Some(package) = packages.get(id) else {
            continue;
        };
        let named = format!("{} {}", package.name, package.version);
        if package.kinds.iter().any(|kind| kind == "custom-build") {
            errors.push(format!(
                "{named} has a build script, which would run code on this computer while the \
                 project builds: no crate of the scan crate graph but the SDK's has one \
                 (specification 48 RU-09)"
            ));
        }
        if package.kinds.iter().any(|kind| kind == "proc-macro") {
            errors.push(format!(
                "{named} is a procedural macro, which would run code on this computer while the \
                 project builds: no crate of the scan crate graph but the SDK's is one \
                 (specification 48 RU-09)"
            ));
        }
        if let Some(library) = &package.library
            && KNOWN_LIBRARIES.contains(&library.as_str())
        {
            errors.push(format!(
                "{named} is a library named `{library}`, as a crate that the build knows in the \
                 module by this name: give its `[lib]` another name (specification 48 RU-20)"
            ));
        }
        for (dependency, built) in dependencies.get(id).into_iter().flatten() {
            let Some(internal) = packages
                .get(dependency)
                .filter(|_| *built && spared.sdk.contains(dependency))
            else {
                continue;
            };
            if !PUBLISHED.contains(&internal.name.as_str()) {
                errors.push(format!(
                    "{named} depends on {} {}, which the SDK is built from: a crate outside the SDK \
                     reaches it through `trust-plc` (specification 48 RU-20)",
                    internal.name, internal.version
                ));
            }
        }
        if let Some(sources) = &package.sources {
            let places = unsafe_code::words_below(sources);
            errors.extend(refusals(
                &named,
                &places,
                spared.sdk_serves(id, &dependencies),
            ));
        }
    }
    errors
}

/// What the compiler read for the crates `compiled` of the graph of the build's `metadata` and a crate
/// may not hold (RU-20, RU-43), each place as a message: `sdk` and `bindings` as [`check`] takes them. A
/// crate of which the build cannot tell what it holds is refused too.
pub(super) fn check_compiled(
    metadata: &Value,
    sdk: &Path,
    bindings: Option<&Path>,
    compiled: &[CompiledCrate],
) -> Vec<String> {
    let (packages, dependencies) = graph(metadata);
    let spared = Spared::of(metadata, &packages, &dependencies, sdk, bindings);
    let mut errors = Vec::new();
    for krate in compiled {
        if spared.has(&krate.package) {
            continue;
        }
        let served = spared.sdk_serves(&krate.package, &dependencies);
        let package = packages.get(krate.package.as_str());
        let named = package.map_or_else(
            || krate.package.clone(),
            |package| format!("{} {}", package.name, package.version),
        );
        let folder = package.and_then(|package| package.manifest.parent());
        let unknown = |error: String| {
            format!(
                "the build cannot tell whether {named} holds `unsafe` code, which no crate of the scan \
                 crate graph but the SDK's interface crate does (specification 48 RU-20): {error}"
            )
        };
        let library = krate.library.as_deref();
        let library = library.ok_or_else(|| "the compiler wrote no library for it".to_owned());
        let files = match library.and_then(unsafe_code::files_read) {
            Ok(files) => files,
            Err(error) => {
                errors.push(unknown(error));
                continue;
            }
        };
        for file in files {
            // The compiler names a crate's files by their whole paths, or from the crate's folder.
            let file = match folder {
                Some(folder) => folder.join(file),
                None => file,
            };
            match unsafe_code::in_compiled(&file) {
                Ok(places) => errors.extend(refusals(&named, &places, served)),
                Err(error) => errors.push(unknown(format!("{}: {error}", file.display()))),
            }
        }
    }
    errors
}

/// The messages that refuse the crate `named` for what stands at `places`. A crate that the SDK does not
/// serve, `served`, can have a name of its own that the SDK keeps.
fn refusals(named: &str, places: &[Place], served: bool) -> Vec<String> {
    let places = places
        .iter()
        .filter(|place| served || !place.is_a_kept_name());
    places
        .map(|place| {
            if place.is_a_kept_name() {
                format!(
                    "{named} names at {}:{} what the SDK keeps for the code that its macros and the \
                     build write: no other crate of the scan crate graph uses it (specification 48 RU-20)",
                    place.file.display(),
                    place.line
                )
            } else {
                format!(
                    "{named} holds {place}: no crate of the scan crate graph but the SDK's interface \
                     crate does (specification 48 RU-20)"
                )
            }
        })
        .collect()
}

/// The packages of a graph that its rules spare, by their ids.
struct Spared<'a> {
    /// The SDK's crates.
    sdk: Vec<&'a str>,
    /// The SDK's crates and every crate that they are built from (RU-09's exception).
    built_from: HashSet<&'a str>,
    /// The packages that the build generates: its own, for which cargo gives the metadata, and layer 1,
    /// which holds no code of the project's but the Structured Text it generates and which the SDK's
    /// crates serve as they serve the build's own.
    generated: Vec<&'a str>,
}

impl<'a> Spared<'a> {
    /// The spared packages of the graph `packages` with its `dependencies`, from cargo's `metadata`: `sdk`
    /// is the folder of the SDK's crates, `bindings` that of layer 1.
    fn of(
        metadata: &'a Value,
        packages: &HashMap<&'a str, Package>,
        dependencies: &Dependencies<'a>,
        sdk: &Path,
        bindings: Option<&Path>,
    ) -> Self {
        let (sdk, bindings) = (canonical(sdk), bindings.map(canonical));
        let of = |wanted: &dyn Fn(&Package) -> bool| -> Vec<&'a str> {
            let packages = packages.iter().filter(|(_, package)| wanted(package));
            packages.map(|(id, _)| *id).collect()
        };
        let sdk = of(&|package| package.lies_below(&sdk));
        // Another package below layer 1's folder is none of the build's.
        let mut generated = of(&|package| bindings.is_some() && package.folder() == bindings);
        generated.extend(metadata["resolve"]["root"].as_str());
        Self {
            built_from: closure(&sdk, dependencies),
            sdk,
            generated,
        }
    }

    fn has(&self, id: &str) -> bool {
        self.built_from.contains(id) || self.generated.contains(&id)
    }

    /// The crates that the SDK is built from and for which a cargo configuration puts a copy of its own in
    /// place, each as a message (RU-12): its list `paths` wins over the build's patches, which name the
    /// toolchain's copies, in `vendor`. A crate of a registry is no such copy: cargo checks what it holds.
    fn replaced(&self, packages: &HashMap<&str, Package>, vendor: Option<&Path>) -> Vec<String> {
        let vendor = vendor.map(canonical);
        let bundled = |package: &Package| {
            let vendor = vendor.as_deref();
            vendor.is_some_and(|vendor| package.lies_below(vendor))
        };
        let others = self.built_from.iter().filter(|id| !self.sdk.contains(id));
        let mut errors: Vec<String> = others
            .filter_map(|id| packages.get(id))
            .filter(|package| package.source.is_none() && !bundled(package))
            .map(|package| {
                format!(
                    "{} {}, which the SDK is built from, comes from {} and not from the toolchain: the \
                     project's cargo configuration names this copy (specification 48 RU-12)",
                    package.name,
                    package.version,
                    package.manifest.display()
                )
            })
            .collect();
        errors.sort_unstable();
        errors
    }

    /// Whether a crate of the SDK is among those that the package `id` is built with.
    fn sdk_serves(&self, id: &str, dependencies: &Dependencies<'_>) -> bool {
        let built_with = closure(&[id], dependencies);
        self.sdk.iter().any(|krate| built_with.contains(krate))
    }
}

/// `path` as the file system names it. Cargo names each package so, while a folder may be named through a
/// link (macOS's temporary folder `/var` is `/private/var`), so both sides are compared so.
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The dependencies of each package by id, every one with whether it is built into the module.
type Dependencies<'a> = HashMap<&'a str, Vec<(&'a str, bool)>>;

/// The packages of cargo's `metadata` by id, and their [`Dependencies`].
fn graph(metadata: &Value) -> (HashMap<&str, Package>, Dependencies<'_>) {
    let packages: HashMap<&str, Package> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| Some((package["id"].as_str()?, read_package(package)?)))
        .collect();
    let dependencies: Dependencies<'_> = metadata["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| {
            let deps = node["deps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|dep| {
                    let kinds = dep["dep_kinds"].as_array()?;
                    // A development dependency is not built into the module.
                    let built = kinds
                        .iter()
                        .any(|kind| kind["kind"].as_str() != Some("dev"));
                    Some((dep["pkg"].as_str()?, built))
                })
                .collect();
            Some((node["id"].as_str()?, deps))
        })
        .collect();
    (packages, dependencies)
}

/// A crate of the scan crate graph as cargo's metadata names it: its name, version and source.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Listed {
    pub(super) name: String,
    pub(super) version: String,
    pub(super) source: Option<String>,
}

/// The crates of the graph of the build's `metadata` that an advisory of the RustSec database can
/// name and that the program image lists (specification 48 RU-79), each with its name, version and
/// source, once, in order: every package the build's package is built with but itself, layer 1
/// (the packages in `bindings`) and the project's crate, the package in the folder `project`.
pub(super) fn audited(
    metadata: &Value,
    project: Option<&Path>,
    bindings: Option<&Path>,
) -> Vec<Listed> {
    let (packages, dependencies) = graph(metadata);
    let project = project.map(canonical);
    let bindings = bindings.map(canonical);
    let Some(generated) = metadata["resolve"]["root"].as_str() else {
        return Vec::new();
    };
    let mut crates: Vec<Listed> = closure(&[generated], &dependencies)
        .into_iter()
        .filter(|id| *id != generated)
        .filter_map(|id| packages.get(id))
        .filter(|package| {
            let folder = package.folder();
            let in_layer_one = match (&bindings, &folder) {
                (Some(bindings), Some(folder)) => folder.starts_with(bindings),
                _ => false,
            };
            (project.is_none() || folder != project) && !in_layer_one
        })
        .map(|package| Listed {
            name: package.name.clone(),
            version: package.version.clone(),
            source: package.source.clone(),
        })
        .collect();
    crates.sort();
    crates.dedup();
    crates
}

/// The program image's crate table of the crates `listed` (specification 44 §5.12), with the
/// checksums the build's `Cargo.lock`, whose text is `lock`, pins: a registry crate's SHA-256 of
/// its archive, a git crate's commit from its source, none for a path crate. Ordered by name,
/// version and source, each once.
///
/// # Errors
///
/// A message naming the crate when `Cargo.lock` pins no checksum for a registry crate (RU-10), a
/// git source names no commit, or a source is of a kind the table has no number for.
pub(super) fn image_crates(listed: &[Listed], lock: &str) -> Result<Vec<RustCrate>, String> {
    let lock: toml::Table =
        toml::from_str(lock).map_err(|error| format!("Cargo.lock does not read: {error}"))?;
    let pinned: HashMap<(&str, &str, &str), &str> = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|package| {
            let field = |name: &str| package.get(name).and_then(toml::Value::as_str);
            Some((
                (field("name")?, field("version")?, field("source")?),
                field("checksum")?,
            ))
        })
        .collect();
    let mut crates = listed
        .iter()
        .map(|entry| {
            let named = || format!("{} {}", entry.name, entry.version);
            let mut checksum = [0u8; 32];
            let source = match entry.source.as_deref() {
                None => CrateSource::Path,
                Some(source)
                    if source.starts_with("registry+") || source.starts_with("sparse+") =>
                {
                    let pin = pinned
                        .get(&(entry.name.as_str(), entry.version.as_str(), source))
                        .ok_or_else(|| {
                            format!(
                                "Cargo.lock pins no checksum for {} (specification 48 RU-10)",
                                named()
                            )
                        })?;
                    hex::decode_to_slice(pin, &mut checksum).map_err(|_| {
                        format!("Cargo.lock's checksum of {} is no SHA-256: {pin}", named())
                    })?;
                    CrateSource::Registry
                }
                Some(source) if source.starts_with("git+") => {
                    let commit = source.rsplit_once('#').map_or("", |(_, commit)| commit);
                    hex::decode_to_slice(commit, &mut checksum[..20]).map_err(|_| {
                        format!("the git source of {} names no commit: {source}", named())
                    })?;
                    CrateSource::Git
                }
                Some(source) => {
                    return Err(format!(
                        "{} comes from an unknown source: {source}",
                        named()
                    ));
                }
            };
            Ok(RustCrate {
                name: SmolStr::new(&entry.name),
                version: SmolStr::new(&entry.version),
                source,
                checksum,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    crates.sort_by(|a, b| {
        (a.name.as_bytes(), a.version.as_bytes(), a.source).cmp(&(
            b.name.as_bytes(),
            b.version.as_bytes(),
            b.source,
        ))
    });
    crates.dedup();
    Ok(crates)
}

impl Package {
    /// Its folder, as the file system names it.
    fn folder(&self) -> Option<PathBuf> {
        self.manifest.parent().map(canonical)
    }

    /// Whether it lies in or below `folder`, which the file system names so.
    fn lies_below(&self, folder: &Path) -> bool {
        self.folder().is_some_and(|own| own.starts_with(folder))
    }
}

fn read_package(package: &Value) -> Option<Package> {
    let targets = package["targets"].as_array()?;
    let kinds: Vec<String> = targets
        .iter()
        .flat_map(|target| target["kind"].as_array().into_iter().flatten())
        .filter_map(|kind| kind.as_str().map(str::to_string))
        .collect();
    let library = targets.iter().find(|target| {
        let mut kinds = target["kind"].as_array().into_iter().flatten();
        kinds.any(|kind| {
            kind.as_str()
                .is_some_and(|kind| LIBRARY_KINDS.contains(&kind))
        })
    });
    let sources = library
        .and_then(|target| target["src_path"].as_str())
        .and_then(|path| Path::new(path).parent().map(Path::to_path_buf));
    Some(Package {
        name: package["name"].as_str()?.to_string(),
        library: library
            .and_then(|target| target["name"].as_str())
            .map(|name| name.replace('-', "_")),
        version: package["version"].as_str()?.to_string(),
        source: package["source"].as_str().map(str::to_string),
        manifest: PathBuf::from(package["manifest_path"].as_str()?),
        kinds,
        sources,
    })
}

/// The packages `roots` reach through the dependencies they are built with, `roots` with them.
fn closure<'a>(roots: &[&'a str], dependencies: &Dependencies<'a>) -> HashSet<&'a str> {
    let mut reached: HashSet<&str> = roots.iter().copied().collect();
    let mut queue: VecDeque<&str> = roots.iter().copied().collect();
    while let Some(id) = queue.pop_front() {
        for (dependency, built) in dependencies.get(id).into_iter().flatten() {
            if *built && reached.insert(dependency) {
                queue.push_back(dependency);
            }
        }
    }
    reached
}

#[cfg(test)]
#[path = "crate_graph_tests.rs"]
mod tests;
