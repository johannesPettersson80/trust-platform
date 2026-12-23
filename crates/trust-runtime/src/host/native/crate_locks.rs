//! The lock of the crates that a program's Rust code is built from (specification 48 RU-10, RU-92). The
//! project and each library with a crate bring a `Cargo.lock` of their own; the build joins them into one
//! and changes none of them. Where two do not agree about a crate, the project's settles it.
//!
//! The build gives cargo the sources of the chosen pins and no others (`crate_sources`). So cargo takes no
//! other version, and when a pin does not fit a crate's requirement, cargo says which crate asks for what.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use semver::{Version, VersionReq};
use serde::Deserialize;

use super::cargo_workspace::Workspace;

/// The newest format of a `Cargo.lock` that the toolchain's cargo reads.
const FORMAT: u32 = 4;

/// The registry crates.io as a lock writes it.
pub(super) const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// A crate of a registry or a git repository as a lock pins it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Pin {
    pub(super) name: String,
    pub(super) version: Version,
    pub(super) source: Source,
    /// The SHA-256 of a registry's archive, or the commit of a git repository.
    pub(super) content: String,
}

/// Where a pinned crate comes from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    /// A registry, by the address of its index as a lock writes it.
    Registry(String),
    /// A git repository and what the manifest asks for in it, such as `("tag", "v1")`; none for its
    /// default branch.
    Git {
        address: String,
        reference: Option<(String, String)>,
    },
}

/// Whose crate a lock is for.
#[derive(Clone, Debug)]
pub(super) struct Owner {
    /// The library that brings the crate; none for the project.
    pub(super) library: Option<String>,
    /// The crate's folder.
    pub(super) folder: PathBuf,
    /// The name of its package.
    pub(super) package: String,
    /// The folders with the crates that its lock pins, as `cargo vendor` writes them.
    pub(super) vendored: Vec<PathBuf>,
}

/// A crate that the build always takes from the toolchain (RU-91).
#[derive(Clone, Debug)]
pub(super) struct Own {
    pub(super) name: String,
    /// Its version there.
    pub(super) version: Version,
    /// Whether it stands for every version of the crate, as the SDK's do; else for those of crates.io that
    /// cargo treats as its own.
    pub(super) every: bool,
}

/// The pins of the joined lock, each with the places of the owners whose locks give it.
pub(super) type Pins = BTreeMap<Pin, BTreeSet<usize>>;

/// The lock of the scan crate graph.
#[derive(Debug)]
pub(super) struct Joined {
    /// The crates that it pins.
    pub(super) pins: Pins,
    /// Its text, which cargo completes with the crates that the build generates.
    pub(super) text: String,
    /// Which pins of the libraries the project's replace, a sentence each.
    pub(super) settled: BTreeSet<String>,
}

#[cfg(test)]
pub(super) fn join(owners: &[Owner], bundle: &[Own]) -> Result<Joined, Vec<String>> {
    join_configured(owners, bundle, &BTreeMap::new())
}

/// The joined lock of the crates of `owners`, the project's first when it has one.
///
/// # Errors
///
/// Each lock that does not read, each crate about which two owners do not agree and which the project's
/// lock does not settle, and each two crates that the program image could not tell apart.
pub(super) fn join_configured(
    owners: &[Owner],
    bundle: &[Own],
    registries: &BTreeMap<String, String>,
) -> Result<Joined, Vec<String>> {
    let (mut locks, mut errors) = (Vec::new(), Vec::new());
    for owner in owners {
        match Owned::read(owner, registries) {
            Ok(owned) => locks.push(owned),
            Err(error) => errors.push(error),
        }
    }
    let mut join = Join {
        locks: &locks,
        bundle,
        project: BTreeMap::new(),
        graph: BTreeMap::new(),
        pinned: BTreeMap::new(),
        replaced: BTreeMap::new(),
        folders: BTreeMap::new(),
        settled: BTreeSet::new(),
        split: BTreeSet::new(),
    };
    for (holder, owned) in locks.iter().enumerate() {
        if let Some(root) = owned.root {
            join.take((holder, root));
        }
    }
    errors.extend(join.two_contents(owners));
    for (group, pins) in &join.pinned {
        errors.extend(disagreement(group, pins, owners).filter(|error| !errors.contains(error)));
    }
    errors.extend(std::mem::take(&mut join.split));
    if !errors.is_empty() {
        return Err(errors);
    }
    let pins = join.pinned.values().flatten();
    let pins = pins.map(|(pin, owners)| ((*pin).clone(), owners.clone()));
    let pins: Pins = pins.collect();
    let errors = alike(&pins, &join.folders, owners);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Joined {
        pins,
        text: text(&join.graph, bundle),
        settled: join.settled,
    })
}

/// Refuses the lock `completed`, which cargo made of the joined one `joined`, for each crate that it gives a
/// crate of a registry or a git repository which the joined one does not: the build resolves no version on its
/// own (RU-10), and a library does not get another one's because its own lock is out of date (RU-92).
///
/// # Errors
///
/// A message for each such crate.
pub(super) fn check(completed: &str, joined: &str) -> Result<(), Vec<String>> {
    let read = |text| Lock::read(text).map_err(|error| vec![format!("Cargo.lock: {error}")]);
    let (completed, joined) = (read(completed)?, read(joined)?);
    let mut errors = Vec::new();
    for krate in &completed.crates {
        let own = joined.crates.iter().find(|own| own.node() == krate.node());
        let given: Vec<&Pin> = own.map_or(Vec::new(), |own| joined.pinned(own).collect());
        for pin in completed.pinned(krate).filter(|pin| !given.contains(pin)) {
            errors.push(format!(
                "the crate {} {} asks for {pin}, which no `Cargo.lock` gives it: `cargo vendor` in the folder of \
                 the crate whose lock is out of date writes that one anew (specification 48 RU-92)",
                krate.name, krate.version
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

impl fmt::Display for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.library {
            Some(library) => write!(f, "the library {library}"),
            None => f.write_str("the project"),
        }
    }
}

impl fmt::Display for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.version)?;
        match &self.source {
            Source::Registry(_) => Ok(()),
            Source::Git { address, .. } => {
                write!(f, " of {address} at the commit {}", self.content)
            }
        }
    }
}

impl Source {
    /// The source that a lock writes as `written`, with the commit that a git source names; none for one of
    /// another kind.
    fn read(written: &str) -> Option<(Self, Option<&str>)> {
        if written.starts_with("registry+") || written.starts_with("sparse+") {
            return Some((Self::Registry(written.to_owned()), None));
        }
        let written = written.strip_prefix("git+")?;
        let (written, commit) = match written.split_once('#') {
            Some((written, commit)) => (written, Some(commit)),
            None => (written, None),
        };
        let (address, reference) = match written.split_once('?') {
            Some((address, asked)) => {
                let (kind, value) = asked.split_once('=')?;
                let value = urlencoding::decode(value).ok()?.into_owned();
                (address, Some((kind.to_owned(), value)))
            }
            None => (written, None),
        };
        let address = address_of(address);
        Some((Self::Git { address, reference }, commit))
    }

    /// The address of its index or repository, with what is asked for in it.
    fn address(&self) -> String {
        let written = self.written();
        let address = written.strip_prefix("registry+");
        let address = address.or(written.strip_prefix("git+"));
        address.unwrap_or(&written).to_owned()
    }

    /// The source as a lock writes it, without a commit.
    fn written(&self) -> String {
        match self {
            Self::Registry(address) => address.clone(),
            Self::Git { address, reference } => match reference {
                Some((kind, value)) => {
                    format!("git+{address}?{kind}={}", urlencoding::encode(value))
                }
                None => format!("git+{address}"),
            },
        }
    }
}

/// The address of the git repository `written` in the form in which cargo compares two.
fn address_of(written: &str) -> String {
    let mut address = written.trim_end_matches('/').to_owned();
    if address
        .to_ascii_lowercase()
        .starts_with("https://github.com/")
    {
        address.make_ascii_lowercase();
    }
    address
        .strip_suffix(".git")
        .map_or(address.clone(), str::to_owned)
}

/// The crates of one `Cargo.lock`.
#[derive(Debug, Default)]
struct Lock {
    crates: Vec<Locked>,
}

#[derive(Debug)]
struct Locked {
    name: String,
    version: Version,
    /// None for a crate that lies in a folder.
    pin: Option<Pin>,
    /// The places in the lock of the crates that it is built with.
    uses: Vec<usize>,
}

impl Lock {
    /// The pins of the crates that `krate`, one of this lock's, is built with.
    fn pinned<'l>(&'l self, krate: &'l Locked) -> impl Iterator<Item = &'l Pin> + 'l {
        let uses = krate.uses.iter();
        uses.filter_map(|place| self.crates[*place].pin.as_ref())
    }

    /// The lock whose text is `text`.
    ///
    /// # Errors
    ///
    /// Why it does not read, or a crate that it does not pin.
    fn read(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct File {
            version: Option<u32>,
            #[serde(default)]
            package: Vec<Package>,
            /// Where the oldest format keeps the checksums: `checksum foo 1.2.0 (registry+https://…)`.
            #[serde(default)]
            metadata: HashMap<String, String>,
        }
        #[derive(Deserialize)]
        struct Package {
            name: String,
            version: String,
            source: Option<String>,
            checksum: Option<String>,
            #[serde(default)]
            dependencies: Vec<String>,
        }
        let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
        if let Some(newer) = file.version.filter(|version| *version > FORMAT) {
            return Err(format!(
                "it has the format {newer}, and the toolchain's cargo reads up to {FORMAT}: write it again with \
                 a cargo of the toolchain's version"
            ));
        }
        // A lock names a dependency by its name, with the version and the source where the name alone fits
        // more than one: `foo 1.2.0 (registry+https://…)`.
        let place = |written: &String| {
            let mut parts = written.splitn(3, ' ');
            let name = parts.next()?;
            let (version, source) = (parts.next(), parts.next());
            let source = source.map(|source| source.trim_start_matches('(').trim_end_matches(')'));
            let matches = |(_, package): &(usize, &Package)| {
                let own = package
                    .source
                    .as_deref()
                    .map(|own| own.split('#').next().unwrap_or(own));
                package.name == name
                    && version.is_none_or(|version| package.version == version)
                    && (source.is_none() || own == source)
            };
            // If a name and version fit both a path crate and a registry crate, only the
            // registry's reference has a source in parentheses.
            file.package
                .iter()
                .enumerate()
                .filter(matches)
                .min_by_key(|(_, package)| package.source.is_some())
                .map(|(index, _)| index)
        };
        let crates = file.package.iter().map(|package| {
            let named = format!("{} {}", package.name, package.version);
            let version = Version::parse(&package.version)
                .map_err(|error| format!("the version of {named}: {error}"))?;
            let pin = match &package.source {
                None => None,
                Some(written) => {
                    let (source, commit) = Source::read(written).ok_or_else(|| {
                        format!("{named} comes from an unknown source: {written}")
                    })?;
                    let apart = file.metadata.get(&format!("checksum {named} ({written})"));
                    let checksum = package.checksum.as_ref().or(apart);
                    let content = commit.or(checksum.map(String::as_str));
                    let content = content.ok_or_else(|| {
                        format!(
                            "it pins no checksum or commit for {named} (specification 48 RU-10)"
                        )
                    })?;
                    Some(Pin {
                        name: package.name.clone(),
                        version: version.clone(),
                        source,
                        content: content.to_owned(),
                    })
                }
            };
            Ok(Locked {
                name: package.name.clone(),
                version,
                pin,
                uses: package.dependencies.iter().filter_map(place).collect(),
            })
        });
        Ok(Self {
            crates: crates.collect::<Result<_, String>>()?,
        })
    }
}

/// An owner with what its lock and its manifests say.
struct Owned<'o> {
    owner: &'o Owner,
    lock: Lock,
    /// The place of the owner's crate in the lock; none without a lock.
    root: Option<usize>,
    /// What the manifests of its crates in folders say.
    local: Vec<Local>,
}

/// A crate in a folder, with what its manifest says.
struct Local {
    name: String,
    folder: PathBuf,
    /// None for a crate that leaves its version to its workspace.
    version: Option<Version>,
    built: Vec<Dependency>,
    tested: Vec<Dependency>,
}

/// What a manifest asks for. A path crate has no registry or repository in the lock.
struct Dependency {
    name: String,
    source: Option<Source>,
    versions: Option<VersionReq>,
}

impl Dependency {
    fn accepts(&self, used: &Locked) -> bool {
        self.name == used.name
            && self
                .versions
                .as_ref()
                .is_none_or(|req| req.matches(&used.version))
    }

    fn read(name: &str, used: &toml::Value, registries: &BTreeMap<String, String>) -> Self {
        let given = |key: &str| used.get(key).and_then(toml::Value::as_str);
        let source = if given("path").is_some() {
            None
        } else if let Some(git) = given("git") {
            let reference = ["rev", "tag", "branch"]
                .into_iter()
                .find_map(|kind| Some((kind.to_owned(), given(kind)?.to_owned())));
            Some(Source::Git {
                address: address_of(git),
                reference,
            })
        } else {
            let index = given("registry-index")
                .or_else(|| registries.get(given("registry")?).map(String::as_str));
            let address = match index {
                Some(index) if index.starts_with("sparse+") => index.to_owned(),
                Some(index) => format!("registry+{index}"),
                None => CRATES_IO.to_owned(),
            };
            Some(Source::Registry(address))
        };
        let version = used.as_str().or(given("version"));
        Self {
            name: given("package").unwrap_or(name).to_owned(),
            source,
            versions: version.and_then(|version| VersionReq::parse(version).ok()),
        }
    }
}

impl Local {
    /// Whether its tests alone use the crate `used`.
    fn only_tests(&self, used: &Locked) -> bool {
        let source = used.pin.as_ref().map(|pin| &pin.source);
        let declared = |dep: &Dependency| dep.accepts(used) && dep.source.as_ref() == source;
        if self.built.iter().any(declared) {
            return false;
        }
        // A patch can give the lock a source that neither declaration names.
        self.tested.iter().any(declared)
            || (self.tested.iter().any(|dep| dep.accepts(used))
                && !self.built.iter().any(|dep| dep.accepts(used)))
    }
}

impl<'o> Owned<'o> {
    /// # Errors
    ///
    /// Why the lock of `owner` does not read, naming the file.
    fn read(owner: &'o Owner, registries: &BTreeMap<String, String>) -> Result<Self, String> {
        let file = lock_of(&owner.folder);
        let mut lock = if file.is_file() {
            let text = std::fs::read_to_string(&file).map_err(|error| error.to_string());
            let lock = text.and_then(|text| Lock::read(&text));
            lock.map_err(|error| format!("{}: {error}", file.display()))?
        } else {
            Lock::default()
        };
        // Cargo knows a crate again by its version too, which its author may have raised since the lock was
        // written.
        let local = local(&owner.folder, registries);
        for own in &local {
            let others = local.iter().filter(|other| other.name == own.name).count();
            let is_it = |krate: &&mut Locked| krate.pin.is_none() && krate.name == own.name;
            let mut locked = lock.crates.iter_mut().filter(is_it);
            if let (1, Some(krate), None, Some(version)) =
                (others, locked.next(), locked.next(), &own.version)
            {
                krate.version = version.clone();
            }
        }
        let is_root = |krate: &Locked| krate.pin.is_none() && krate.name == owner.package;
        Ok(Self {
            root: lock.crates.iter().position(is_root),
            local,
            owner,
            lock,
        })
    }

    /// What the manifest of `krate`, a crate of the lock, says when it lies in a folder: that of its name, and of
    /// several the one of its version.
    fn manifest(&self, krate: &Locked) -> Option<&Local> {
        let named = |own: &&Local| krate.pin.is_none() && own.name == krate.name;
        let mut named = self.local.iter().filter(named);
        match (named.next(), named.next()) {
            (Some(own), None) => Some(own),
            (own, other) => {
                let mut all = own.into_iter().chain(other).chain(named);
                all.find(|own| own.version.as_ref() == Some(&krate.version))
            }
        }
    }
}

/// Cargo ignores a lock beside a workspace member (RU-10).
pub(crate) fn lock_of(folder: &Path) -> PathBuf {
    Workspace::of(folder).root.join("Cargo.lock")
}

/// What the manifests of the crate in `folder` and of each crate in a folder that it is built from say. One that
/// does not read says nothing here: cargo says why it does not.
fn local(folder: &Path, registries: &BTreeMap<String, String>) -> Vec<Local> {
    let (mut found, mut read) = (Vec::new(), HashSet::new());
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        if !read.insert(folder.canonicalize().unwrap_or(folder.clone())) {
            continue;
        }
        let text = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
        let manifest: toml::Table = toml::from_str(&text).unwrap_or_default();
        let own = |key: &str| manifest.get("package")?.get(key)?.as_str();
        let Some(name) = own("name") else {
            continue;
        };
        // The sections of the manifest, and those of each `[target.…]`.
        let targets = manifest.get("target").and_then(toml::Value::as_table);
        let targets = targets
            .into_iter()
            .flatten()
            .filter_map(|(_, target)| target.as_table());
        let workspace = Workspace::of(&folder);
        let (mut built, mut tested) = (Vec::new(), Vec::new());
        for (section, uses) in std::iter::once(&manifest).chain(targets).flatten() {
            let for_tests = section == "dev-dependencies";
            if !for_tests && !["dependencies", "build-dependencies"].contains(&section.as_str()) {
                continue;
            }
            for (name, used) in uses.as_table().into_iter().flatten() {
                let (base, used) = workspace.dependency(&folder, name, used);
                let dependency = Dependency::read(name, used, registries);
                if for_tests {
                    tested.push(dependency);
                } else {
                    built.push(dependency);
                    if let Some(path) = used.get("path").and_then(toml::Value::as_str) {
                        folders.push(base.join(path));
                    }
                }
            }
        }
        found.push(Local {
            name: name.to_owned(),
            version: own("version").and_then(|version| Version::parse(version).ok()),
            folder,
            built,
            tested,
        });
    }
    found
}

/// The owners' locks on their way into one.
struct Join<'l> {
    locks: &'l [Owned<'l>],
    bundle: &'l [Own],
    /// The project's pins, by what another pin must agree with them about and by their names.
    project: BTreeMap<Group<'l>, BTreeMap<&'l str, At>>,
    graph: Graph<'l>,
    /// The chosen pins, each with the places of the owners whose locks give it.
    pinned: BTreeMap<Group<'l>, BTreeMap<&'l Pin, BTreeSet<usize>>>,
    /// The libraries' pins that the project's replace, each with the places of these libraries.
    replaced: BTreeMap<&'l Pin, BTreeSet<usize>>,
    folders: Folders<'l>,
    settled: BTreeSet<String>,
    /// The messages that refuse a crate for which two libraries' locks select otherwise.
    split: BTreeSet<String>,
}

/// The crates in folders by their names and versions: the place of each folder on the disk, with the folder as
/// the manifests write it and the places of its owners.
type Folders<'l> = BTreeMap<(&'l str, &'l Version), BTreeMap<PathBuf, (&'l Path, BTreeSet<usize>)>>;

/// A crate in one of the owners' locks: the place of the lock and its own in that lock.
type At = (usize, usize);

/// Each crate of the joined lock with those that it is built with, each of these with the places of the owners
/// whose locks select it.
type Graph<'l> = BTreeMap<Node<'l>, BTreeMap<Node<'l>, BTreeSet<usize>>>;

/// A crate of the joined lock: its name, its version and its pin.
type Node<'l> = (&'l str, &'l Version, Option<&'l Pin>);

/// What two pins must agree about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group<'l> {
    /// The crate `name` of a registry, in the versions that cargo treats as one.
    Versions(&'l str, &'l str, (u64, u64, u64)),
    /// A git repository and what the manifests ask for in it: all its crates come from one commit.
    Repository(&'l Source),
}

impl<'l> Join<'l> {
    fn at(&self, (lock, place): At) -> &'l Locked {
        &self.locks[lock].lock.crates[place]
    }

    /// Takes the crate at `root` and every crate that it is built from.
    fn take(&mut self, root: At) {
        let mut taken = HashSet::new();
        let mut next = vec![root];
        while let Some(at) = next.pop() {
            if !taken.insert(at) {
                continue;
            }
            let krate = self.at(at);
            let Owned { owner, .. } = &self.locks[at.0];
            let own = self.locks[at.0].manifest(krate);
            let mut uses = Vec::new();
            for used in krate.uses.iter().map(|place| (at.0, *place)) {
                let tests = own.is_some_and(|own| own.only_tests(self.at(used)));
                if !tests && !self.is_the_bundles(used) {
                    uses.push(self.settle(used));
                }
            }
            // The folders of the crates that have this one's name and version. Two are refused for that
            // ([`alike`]), not for what the locks select for them.
            let mut folders = 0;
            if let Some(Local { folder, .. }) = own {
                let place = folder.canonicalize().unwrap_or(folder.clone());
                let same = self.folders.entry((&krate.name, &krate.version));
                let same = same.or_default();
                let owners = same.entry(place).or_insert((folder, BTreeSet::new()));
                owners.1.insert(at.0);
                folders = same.len();
            }
            if folders < 2 {
                self.keep_selected(at, &mut uses);
            }
            let nodes: Vec<Node> = uses.iter().map(|used| self.at(*used).node()).collect();
            let selected = self.graph.entry(krate.node()).or_default();
            for node in nodes {
                selected.entry(node).or_default().insert(at.0);
            }
            if let Some(pin) = &krate.pin {
                if owner.library.is_none() {
                    let pins = self.project.entry(pin.group()).or_default();
                    pins.insert(&pin.name, at);
                }
                let owners = self.pinned.entry(pin.group()).or_default();
                owners.entry(pin).or_default().insert(at.0);
            }
            next.extend(uses);
        }
    }

    /// Leaves in `uses`, what the lock of `at` selects for the crate there, what goes together with the selections of
    /// the locks before it. A crate that takes several versions of another may have another one of them in each
    /// lock: then the project's counts, and two libraries' have no answer.
    fn keep_selected(&mut self, at: At, uses: &mut Vec<At>) {
        let krate = self.at(at);
        let Some(selected) = self.graph.get(&krate.node()) else {
            return;
        };
        let names: BTreeSet<&str> = uses
            .iter()
            .map(|used| self.at(*used).name.as_str())
            .collect();
        for name in names {
            let own = uses.iter().map(|used| self.at(*used).node());
            let own: BTreeSet<Node> = own.filter(|node| node.0 == name).collect();
            let others = selected.iter().filter(|(node, _)| node.0 == name);
            let others: BTreeMap<&Node, &BTreeSet<usize>> = others.collect();
            if own.iter().all(|node| others.contains_key(node))
                || others.keys().all(|node| own.contains(*node))
            {
                continue;
            }
            let versions = |nodes: &mut dyn Iterator<Item = &Node>| {
                let versions: Vec<String> = nodes.map(|node| node.1.to_string()).collect();
                versions.join(" and ")
            };
            let (theirs, mine) = (
                versions(&mut others.keys().copied()),
                versions(&mut own.iter()),
            );
            let owner = self.locks[at.0].owner;
            let mut places = others.values().flat_map(|places| places.iter());
            let the_projects = places
                .clone()
                .any(|place| self.locks[*place].owner.library.is_none());
            let user = format!("{} {}", krate.name, krate.version);
            if the_projects {
                self.settled.insert(format!(
                    "The project's `Cargo.lock` gives {user} the crate {name} {theirs}, which counts for {owner} \
                     too, whose own gives it {mine}."
                ));
                let locks = self.locks;
                uses.retain(|used| locks[used.0].lock.crates[used.1].name != name);
            } else if let Some(place) = places.next() {
                self.split.insert(format!(
                    "the `Cargo.lock` files give the crate {user} the crate {name} at {theirs} ({}) and {mine} \
                     ({owner}): a dependency of the project's crate on {} settles which one counts \
                     (specification 48 RU-92)",
                    self.locks[*place].owner, krate.name
                ));
            }
        }
    }

    fn is_the_bundles(&self, at: At) -> bool {
        let Locked {
            name, version, pin, ..
        } = self.at(at);
        let source = pin.as_ref().map(|pin| &pin.source);
        let of_crates_io =
            matches!(source, Some(Source::Registry(address)) if address == CRATES_IO);
        let of_it = |own: &Own| own.every || of_crates_io && range(&own.version) == range(version);
        self.bundle
            .iter()
            .any(|own| own.name == *name && of_it(own))
    }

    /// The messages that refuse each crate of a registry for which two locks give one version two checksums,
    /// among them the pins that the project's replace (RU-92).
    fn two_contents(&self, owners: &[Owner]) -> Vec<String> {
        let mut versions = BTreeMap::<_, BTreeMap<&Pin, BTreeSet<usize>>>::new();
        let pinned = self.pinned.values().flatten().chain(&self.replaced);
        for (pin, places) in pinned {
            if let group @ Group::Versions(..) = pin.group() {
                let pins = versions.entry((group, &pin.version)).or_default();
                pins.entry(pin).or_default().extend(places);
            }
        }
        let disagree = |((group, _), pins): (&(Group, _), _)| disagreement(group, pins, owners);
        versions.iter().filter_map(disagree).collect()
    }

    /// The crate that stands in the joined lock for the one at `at`: the project's, when the project pins it
    /// otherwise than a library does. One version of a registry's crate with two contents is no choice, and
    /// stays, for [`disagreement`] to refuse.
    fn settle(&mut self, at: At) -> At {
        let owner = &self.locks[at.0].owner;
        let Some(pin) = self.at(at).pin.as_ref().filter(|_| owner.library.is_some()) else {
            return at;
        };
        let project = self.project.get(&pin.group());
        let Some(&chosen) = project.and_then(|pins| pins.get(pin.name.as_str())) else {
            return at;
        };
        let other = self.at(chosen);
        let one_version = matches!(pin.source, Source::Registry(_)) && other.version == pin.version;
        if one_version || other.pin.as_ref() == Some(pin) {
            return at;
        }
        if let Some(other) = &other.pin {
            self.settled.insert(format!(
                "The project's `Cargo.lock` pins {other}, which counts for {owner} too, whose own pins {pin}."
            ));
        }
        self.replaced.entry(pin).or_default().insert(at.0);
        chosen
    }
}

impl Locked {
    fn node(&self) -> Node<'_> {
        (&self.name, &self.version, self.pin.as_ref())
    }
}

impl Pin {
    fn group(&self) -> Group<'_> {
        match &self.source {
            Source::Registry(address) => Group::Versions(address, &self.name, range(&self.version)),
            source @ Source::Git { .. } => Group::Repository(source),
        }
    }
}

/// The versions that cargo treats as `version`: those that agree with it up to their leftmost number that is not
/// zero.
fn range(version: &Version) -> (u64, u64, u64) {
    match (version.major, version.minor, version.patch) {
        (0, 0, patch) => (0, 0, patch),
        (0, minor, _) => (0, minor, 0),
        (major, _, _) => (major, 0, 0),
    }
}

/// The message that refuses the pins `pins` of the group `group`, each with the places of its owners among
/// `owners`, when they do not agree.
fn disagreement(
    group: &Group<'_>,
    pins: &BTreeMap<&Pin, BTreeSet<usize>>,
    owners: &[Owner],
) -> Option<String> {
    // What the pins must agree about, a version, a checksum or a commit, with the owners that say it.
    let mut said: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let versions: BTreeSet<&Version> = pins.keys().map(|pin| &pin.version).collect();
    for (pin, places) in pins {
        let what = match group {
            Group::Versions(..) if versions.len() > 1 => pin.version.to_string(),
            _ => pin.content.clone(),
        };
        let owners = places.iter().map(|place| owners[*place].to_string());
        said.entry(what).or_default().extend(owners);
    }
    if said.len() < 2 {
        return None;
    }
    let said: Vec<String> = said
        .iter()
        .map(|(what, owners)| {
            let owners: Vec<&str> = owners.iter().map(String::as_str).collect();
            format!("{what} ({})", owners.join(", "))
        })
        .collect();
    let said = said.join(" and ");
    Some(match group {
        Group::Versions(_, name, _) if versions.len() > 1 => format!(
            "the `Cargo.lock` files pin the crate {name} at {said}, which cargo treats as one version: a \
             dependency of the project's crate on {name} settles which one counts (specification 48 RU-92)"
        ),
        Group::Versions(_, name, _) => {
            let version = versions.first().map(ToString::to_string).unwrap_or_default();
            format!(
                "the `Cargo.lock` files pin the crate {name} {version} with the checksums {said}: one of them is \
                 not the registry's crate (specification 48 RU-91)"
            )
        }
        Group::Repository(source) => format!(
            "the `Cargo.lock` files pin the crates of {} at the commits {said}: dependencies of the project's \
             crate on those crates settle which one counts (specification 48 RU-92)",
            source.address()
        ),
    })
}

/// The messages that refuse the crates among `pins` and `folders` which the program image could not tell apart:
/// its table names a crate by its name, its version and the kind of its source (specification 44 §5.12).
fn alike(pins: &Pins, folders: &Folders<'_>, owners: &[Owner]) -> Vec<String> {
    let named = |places: &BTreeSet<usize>| {
        let owners: Vec<String> = places
            .iter()
            .map(|place| owners[*place].to_string())
            .collect();
        owners.join(", ")
    };
    let mut crates = BTreeMap::<(&str, &Version, &str), Vec<String>>::new();
    for (pin, places) in pins {
        let kind = match pin.source {
            Source::Registry(_) => "registry",
            Source::Git { .. } => "git",
        };
        let same = crates.entry((&pin.name, &pin.version, kind)).or_default();
        same.push(format!("from {} ({})", pin.source.address(), named(places)));
    }
    for ((name, version), places) in folders {
        let same = crates.entry((name, version, "folder")).or_default();
        let places = places.values();
        same.extend(places.map(|(at, owners)| format!("in {} ({})", at.display(), named(owners))));
    }
    let alike = crates.iter().filter(|(_, same)| same.len() > 1);
    alike
        .map(|((name, version, _), same)| {
            format!(
                "{} crates are named {name} {version}, one {}: a program image cannot tell them apart, so only one \
                 of them can be built in (specification 48 RU-92)",
                same.len(),
                same.join(" and one ")
            )
        })
        .collect()
}

/// The text of the lock of `graph` and of the toolchain's crates `bundle`. Where a crate asks for one that the lock
/// does not hold, cargo chooses every crate of that one's registry anew.
fn text(graph: &Graph<'_>, bundle: &[Own]) -> String {
    let mut text = format!("version = {FORMAT}\n");
    for Own { name, version, .. } in bundle {
        let _ = write!(
            text,
            "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n"
        );
    }
    for ((name, version, pin), uses) in graph {
        let _ = write!(
            text,
            "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n"
        );
        if let Some(Pin {
            source, content, ..
        }) = pin
        {
            let _ = match source {
                Source::Registry(address) => {
                    writeln!(text, "source = \"{address}\"\nchecksum = \"{content}\"")
                }
                Source::Git { .. } => writeln!(text, "source = \"{}#{content}\"", source.written()),
            };
        }
        if uses.is_empty() {
            continue;
        }
        text.push_str("dependencies = [\n");
        for (name, version, pin) in uses.keys() {
            // As much as tells it from the other crates of the lock, as cargo writes it.
            let named = graph.keys().filter(|other| other.0 == *name);
            let own = bundle.iter().filter(|own| own.name == *name);
            let same = named.clone().filter(|other| other.1 == *version).count()
                + own.clone().filter(|own| own.version == **version).count();
            let _ = write!(text, " \"{name}");
            if named.count() + own.count() > 1 {
                let _ = write!(text, " {version}");
            }
            if let Some(pin) = pin.filter(|_| same > 1) {
                let _ = write!(text, " ({})", pin.source.written());
            }
            text.push_str("\",\n");
        }
        text.push_str("]\n");
    }
    text
}

#[cfg(test)]
#[path = "crate_locks_tests.rs"]
mod tests;
