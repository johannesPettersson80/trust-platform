//! The language server's side of the dependency resolver that it shares with the build
//! (specification 14, "Intended usage split"): its settings file's entries in, its libraries out.

use std::collections::BTreeMap;
use std::path::Path;

use trust_runtime::bundle_builder::dependencies::{
    self as shared, DependencySettings, ManifestDependencySection as SharedSection, ResolvedPackage,
};

/// The dependencies that `entries`, the `[dependencies]` of the settings file in `root`, declare,
/// sorted by name, and the issues (`L005`) of the entries that are left out.
pub(super) fn parse_project_dependencies(
    root: &Path,
    entries: &BTreeMap<String, super::ManifestDependencyEntry>,
) -> (
    Vec<super::ProjectDependency>,
    Vec<super::DependencyResolutionIssue>,
) {
    let entries = entries
        .iter()
        .map(|(name, entry)| (name.clone(), shared_entry(entry)))
        .collect();
    shared::parse_project_dependencies(root, &entries)
}

/// The libraries that `dependencies` resolve to by the project's `[build]` and
/// `[dependency_policy]`, and the issues of those that do not.
pub(super) fn resolve_manifest_dependencies(
    root: &Path,
    dependencies: &[super::ProjectDependency],
    build: &super::BuildConfig,
    policy: &super::DependencyPolicy,
) -> (
    Vec<super::LibrarySpec>,
    Vec<super::DependencyResolutionIssue>,
) {
    let settings = DependencySettings {
        dependencies_offline: build.dependencies_offline,
        dependencies_locked: build.dependencies_locked,
        dependency_lockfile: build.dependency_lockfile.clone(),
    };
    let (packages, issues) =
        shared::resolve_manifest_dependencies(root, dependencies, &settings, policy);
    (packages.into_iter().map(library).collect(), issues)
}

fn shared_entry(entry: &super::ManifestDependencyEntry) -> shared::ManifestDependencyEntry {
    match entry {
        super::ManifestDependencyEntry::Path(path) => {
            shared::ManifestDependencyEntry::Path(path.clone())
        }
        super::ManifestDependencyEntry::Detailed(section) => {
            shared::ManifestDependencyEntry::Detailed(SharedSection {
                path: section.path.clone(),
                git: section.git.clone(),
                version: section.version.clone(),
                rev: section.rev.clone(),
                tag: section.tag.clone(),
                branch: section.branch.clone(),
            })
        }
    }
}

fn library(package: ResolvedPackage) -> super::LibrarySpec {
    super::LibrarySpec {
        name: package.name,
        path: package.path,
        version: package.version,
        dependencies: package
            .dependencies
            .into_iter()
            .map(|requirement| super::LibraryDependency {
                name: requirement.name,
                version: requirement.version,
            })
            .collect(),
        docs: Vec::new(),
    }
}
