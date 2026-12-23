//! A crate's Cargo workspace, shared by the build, the measurement and isolated runs (RU-10).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Where the lock and any inherited dependencies are declared.
pub(crate) struct Workspace {
    pub(crate) root: PathBuf,
    dependencies: toml::Table,
}

impl Workspace {
    /// The workspace of the crate in `folder`, as cargo finds it: the nearest folder above whose manifest
    /// has a `[workspace]` that does not leave the crate out. A crate with a `[workspace]` of its own, even
    /// an empty one, is its own, and so is one that is no member of the workspace above it.
    pub(crate) fn of(folder: &Path) -> Self {
        let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
        for root in folder.ancestors() {
            let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) else {
                continue;
            };
            let Ok(manifest) = toml::from_str::<toml::Table>(&text) else {
                continue;
            };
            let Some(workspace) = manifest.get("workspace") else {
                continue;
            };
            let found = Self {
                root: root.to_path_buf(),
                dependencies: workspace
                    .get("dependencies")
                    .and_then(toml::Value::as_table)
                    .cloned()
                    .unwrap_or_default(),
            };
            if root == folder {
                return found;
            }
            let relative = folder.strip_prefix(root).unwrap_or(&folder);
            if excluded(workspace, relative) {
                continue;
            }
            if patterns(workspace, "members").any(|named| matches(named, relative))
                || found.holds(workspace, &folder, manifest.contains_key("package"))
            {
                return found;
            }
            break;
        }
        Self {
            root: folder,
            dependencies: toml::Table::new(),
        }
    }

    /// A dependency and the folder relative to which Cargo reads its path.
    pub(crate) fn dependency<'a>(
        &'a self,
        folder: &'a Path,
        name: &str,
        used: &'a toml::Value,
    ) -> (&'a Path, &'a toml::Value) {
        if used.get("workspace").and_then(toml::Value::as_bool) == Some(true)
            && let Some(shared) = self.dependencies.get(name)
        {
            return (&self.root, shared);
        }
        (folder, used)
    }

    /// Path dependencies are members too, including ones inherited from the workspace.
    fn holds(&self, workspace: &toml::Value, folder: &Path, root_package: bool) -> bool {
        let (Ok(root), Ok(wanted)) = (self.root.canonicalize(), folder.canonicalize()) else {
            return false;
        };
        let mut members = Vec::new();
        if root_package {
            members.push(self.root.clone());
        }
        let base = glob::Pattern::escape(&super::cargo_build::cargo_path(&self.root));
        for named in patterns(workspace, "members") {
            if let Ok(paths) = glob::glob(&format!("{base}/{named}")) {
                members.extend(paths.flatten());
            }
        }
        let mut seen = HashSet::new();
        while let Some(member) = members.pop() {
            let Ok(member) = member.canonicalize() else {
                continue;
            };
            let Ok(relative) = member.strip_prefix(&root) else {
                continue;
            };
            if excluded(workspace, relative) || !seen.insert(member.clone()) {
                continue;
            }
            if member == wanted {
                return true;
            }
            members.extend(self.path_dependencies(
                &member,
                &["dependencies", "build-dependencies", "dev-dependencies"],
            ));
        }
        false
    }

    /// Cargo resolves an inherited path from the workspace and a local one from the crate.
    pub(super) fn path_dependencies(&self, folder: &Path, sections: &[&str]) -> Vec<PathBuf> {
        let text = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
        let manifest: toml::Table = toml::from_str(&text).unwrap_or_default();
        let targets = manifest.get("target").and_then(toml::Value::as_table);
        let targets = targets
            .into_iter()
            .flatten()
            .filter_map(|(_, target)| target.as_table());
        let mut folders = Vec::new();
        for (section, crates) in std::iter::once(&manifest).chain(targets).flatten() {
            if !sections.contains(&section.as_str()) {
                continue;
            }
            for (name, used) in crates.as_table().into_iter().flatten() {
                let (base, used) = self.dependency(folder, name, used);
                if let Some(path) = used.get("path").and_then(toml::Value::as_str) {
                    folders.push(base.join(path));
                }
            }
        }
        folders
    }
}

/// The folders that `workspace` names under `key`, `members` or `exclude`.
fn patterns<'w>(workspace: &'w toml::Value, key: &str) -> impl Iterator<Item = &'w str> {
    let named = workspace.get(key).and_then(toml::Value::as_array);
    let named = named.into_iter().flatten().filter_map(toml::Value::as_str);
    named.map(|named| named.trim_start_matches("./").trim_end_matches('/'))
}

/// Whether the pattern `named` of `members` names the folder `relative` of the workspace.
fn matches(named: &str, relative: &Path) -> bool {
    let options = glob::MatchOptions {
        require_literal_separator: true,
        ..glob::MatchOptions::new()
    };
    glob::Pattern::new(named).is_ok_and(|named| named.matches_path_with(relative, options))
}

fn excluded(workspace: &toml::Value, relative: &Path) -> bool {
    let below = |key| patterns(workspace, key).any(|named| relative.starts_with(named));
    below("exclude") && !below("members")
}
