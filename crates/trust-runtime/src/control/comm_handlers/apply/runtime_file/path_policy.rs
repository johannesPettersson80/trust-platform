use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use super::CommApplyAction;

/// The path of the sidecar that an apply writes or removes, as the request or `runtime.toml`
/// names it (specification 11, "Communication apply mutation and security"). A Remove removes the
/// sidecar that the section owns, the one that `runtime.toml` names, else `default`, whatever path
/// the request gives; every other action takes the request's path, else the stored one, else
/// `default`.
pub(super) fn sidecar_config_path<'a>(
    action: CommApplyAction,
    requested: Option<&'a str>,
    stored: Option<&'a str>,
    default: &'a str,
) -> &'a str {
    let requested = requested
        .map(str::trim)
        .filter(|path| !path.is_empty() && action != CommApplyAction::Remove);
    requested.or(stored).unwrap_or(default)
}

/// The sidecar at `configured_path` below `project_root`, refused where it leaves the project or
/// names the project's `runtime.toml`, in any letter case or through a link, whose text a sidecar
/// would replace or whose removal would remove the project's configuration.
pub(super) fn project_sidecar_path(
    project_root: &Path,
    configured_path: &str,
) -> Result<PathBuf, String> {
    let configured_path = configured_path.trim();
    if configured_path.is_empty() {
        return Err("Sidecar path must not be empty.".to_string());
    }

    let mut relative = PathBuf::new();
    for component in Path::new(configured_path).components() {
        match component {
            Component::Normal(segment) => relative.push(segment),
            Component::CurDir => {}
            Component::ParentDir => {
                if !relative.pop() {
                    return Err(
                        "Sidecar path must remain confined within the selected project."
                            .to_string(),
                    );
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err("Sidecar path must be relative to the selected project.".to_string());
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Err("Sidecar path must name a file below the selected project.".to_string());
    }
    if names_runtime_toml(&relative) {
        return Err(RUNTIME_TOML_REFUSAL.to_string());
    }

    let candidate = project_root.join(relative);
    let canonical_project = match project_root.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(candidate),
        Err(error) => return Err(format!("Failed to resolve selected project: {error}")),
    };
    if !canonical_project.is_dir() {
        return Err("Selected project root must be a directory.".to_string());
    }

    let mut existing = candidate.as_path();
    loop {
        match std::fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                existing = existing
                    .parent()
                    .ok_or_else(|| "Sidecar path has no resolvable project parent.".to_string())?;
            }
            Err(error) => {
                return Err(format!(
                    "Failed to inspect sidecar path {}: {error}",
                    existing.display()
                ))
            }
        }
    }
    let canonical_existing = existing.canonicalize().map_err(|error| {
        format!(
            "Failed to resolve sidecar path parent {}: {error}",
            existing.display()
        )
    })?;
    if !canonical_existing.starts_with(&canonical_project) {
        return Err("Sidecar path must remain confined within the selected project.".to_string());
    }
    if let (Ok(sidecar), Ok(runtime)) = (
        candidate.canonicalize(),
        canonical_project.join("runtime.toml").canonicalize(),
    ) && sidecar == runtime
    {
        return Err(RUNTIME_TOML_REFUSAL.to_string());
    }

    Ok(candidate)
}

/// The path by which `runtime.toml` names `sidecar`, a path that [`project_sidecar_path`] gave
/// below `project_root`: its segments relative to the project joined by `/` on every system, so
/// that a project saved on Windows names the same sidecar on Linux and macOS (specification 11,
/// "Communication apply mutation and security").
pub(super) fn stored_sidecar_path(project_root: &Path, sidecar: &Path) -> String {
    sidecar
        .strip_prefix(project_root)
        .expect("a sidecar path below the project, as project_sidecar_path gives it")
        .components()
        .map(|segment| segment.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// The refusal of a sidecar path that names the project's `runtime.toml`.
const RUNTIME_TOML_REFUSAL: &str =
    "Sidecar path must not name the project's runtime.toml, which holds the runtime sections.";

/// Whether `relative`, a normalized path below the project, is the project's `runtime.toml`, in
/// any letter case: a project folder on Windows or macOS takes `Runtime.toml` for it.
fn names_runtime_toml(relative: &Path) -> bool {
    let mut components = relative.components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(name)), None)
            if name.to_string_lossy().eq_ignore_ascii_case("runtime.toml")
    )
}

#[cfg(test)]
#[path = "path_policy_tests.rs"]
mod tests;
