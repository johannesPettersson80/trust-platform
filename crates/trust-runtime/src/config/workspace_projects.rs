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
