//! The truST runtime projects of a folder (specification 25, section 5.11): the folder itself
//! when it holds a `runtime.toml`, and each direct subfolder that holds one. The config UI's
//! workspace and the Devices & Connections project list both find projects this way.

use std::fs;
use std::path::{Path, PathBuf};

/// The files that make their folder a project.
const PROJECT_FILES: [&str; 2] = ["runtime.toml", "trust-lsp.toml"];

/// Whether `file` belongs to the project in the folder `project`: it lies below that folder, and in
/// no project inside it, such as the one of a runtime that the project's `fleet.toml` names.
#[must_use]
pub fn project_owns(project: &Path, file: &Path) -> bool {
    file.starts_with(project) && project_inside(project, file).is_none()
}

/// The innermost project below `folder`, which itself does not count, that holds `file`.
#[must_use]
pub fn project_inside<'a>(folder: &Path, file: &'a Path) -> Option<&'a Path> {
    file.starts_with(folder).then_some(())?;
    file.ancestors()
        .skip(1)
        .take_while(|inside| *inside != folder)
        .find(|inside| is_project(inside))
}

/// Whether `folder` holds a project.
#[must_use]
pub fn is_project(folder: &Path) -> bool {
    PROJECT_FILES.iter().any(|name| folder.join(name).is_file())
}

/// The source that shows what `project` runs (specification 25 §5.12, `Open program`): the
/// `main.st` of its `src` folder in any letter case, which every new project has, else the first
/// source there by name.
#[must_use]
pub fn main_source(project: &Path) -> Option<PathBuf> {
    let mut sources: Vec<PathBuf> = fs::read_dir(project.join("src"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| trust_syntax::source_kind::is_structured_text(path) && path.is_file())
        .collect();
    sources.sort();
    let main = sources.iter().position(|path| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("main.st"))
    });
    let shown = main.unwrap_or_default();
    (shown < sources.len()).then(|| sources.swap_remove(shown))
}

/// The runtime projects of `folder`, sorted: `folder` itself when it holds a `runtime.toml` file,
/// and each direct subfolder that holds one. Deeper folders are not searched, and a folder that
/// cannot be listed has no subfolder projects.
#[must_use]
pub fn find_runtime_projects(folder: &Path) -> Vec<PathBuf> {
    let mut projects = Vec::new();
    if folder.join("runtime.toml").is_file() {
        projects.push(folder.to_path_buf());
    }
    if let Ok(entries) = fs::read_dir(folder) {
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() {
                continue;
            }
            let candidate = entry.path();
            if candidate.join("runtime.toml").is_file() {
                projects.push(candidate);
            }
        }
    }
    projects.sort();
    projects.dedup();
    projects
}

#[cfg(test)]
#[path = "workspace_projects_tests.rs"]
mod tests;
