//! The project's files as the web interface reads them (specification 11, 6.8.1e and 6.9.7): a
//! regular file within a limit, read without waiting in a named pipe, at a path that is no symbolic
//! link and whose folder lies in the project, and for a source in its `src` folder.

use std::fmt;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// The largest project file that the web interface reads or writes, the Web IDE's file limit.
pub(super) const MAX_PROJECT_FILE_BYTES: usize = 256 * 1024;

/// Why a project file was not read.
#[derive(Debug)]
pub(super) enum ProjectFileError {
    /// Nothing is at the path.
    Missing,
    /// The path is a symbolic link.
    SymbolicLink,
    /// The path leaves the project, by `..` or through a folder link.
    OutsideProject,
    /// A source's path leaves the project's `src` folder through a folder link.
    OutsideSources,
    /// The path names a folder, a named pipe or a device.
    NotAFile,
    /// The file holds more bytes than the limit.
    TooLarge { size: u64, limit: usize },
    /// The file or its folder could not be read, or its text is not UTF-8.
    Unreadable(std::io::Error),
}

impl fmt::Display for ProjectFileError {
    /// The reason, to follow the file's name: `main.st is not a regular file`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => formatter.write_str("does not exist"),
            Self::SymbolicLink => formatter.write_str("is a symbolic link"),
            Self::OutsideProject => formatter.write_str("lies outside the project"),
            Self::OutsideSources => formatter.write_str("lies outside src"),
            Self::NotAFile => formatter.write_str("is not a regular file"),
            Self::TooLarge { size, limit } => {
                write!(formatter, "exceeds the file limit ({size} > {limit} bytes)")
            }
            Self::Unreadable(error) => write!(formatter, "cannot be read: {error}"),
        }
    }
}

/// The text of the regular file at `path`, of at most `limit` bytes. The file is checked before it
/// is opened: a larger file is refused without being read, and a folder, a named pipe or a device
/// without being opened, so that no request waits for a pipe's writer.
pub(super) fn read_text(path: &Path, limit: usize) -> Result<String, ProjectFileError> {
    let metadata = std::fs::metadata(path).map_err(missing_or_unreadable)?;
    check_metadata(&metadata, limit)?;
    read_checked(path, limit)
}

/// The text of the file at `path` as [`read_text`] reads it, or `None` when nothing is there.
pub(super) fn read_text_if_present(
    path: &Path,
    limit: usize,
) -> Result<Option<String>, ProjectFileError> {
    match read_text(path, limit) {
        Ok(text) => Ok(Some(text)),
        Err(ProjectFileError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The text of the file `relative` in the project at `root`, read by the rules above within the
/// file limit, or `None` when nothing is there, as in a project folder that does not exist. A
/// refusal is an error whose text names the file, as `relative` gives it, and the reason:
/// `io.toml is a symbolic link`.
pub(super) fn read_project_text(
    root: &Path,
    relative: &str,
) -> Result<Option<String>, crate::error::RuntimeError> {
    let refused = |error: ProjectFileError| {
        crate::error::RuntimeError::InvalidConfig(format!("{relative} {error}").into())
    };
    let path = match path_within(root, Path::new(relative)) {
        Ok(path) => path,
        Err(ProjectFileError::Missing) => return Ok(None),
        Err(error) => return Err(refused(error)),
    };
    read_text_if_present(&path, MAX_PROJECT_FILE_BYTES).map_err(refused)
}

/// The path `relative` in the project at `root`, refused when it is a symbolic link, when it has a
/// `..`, root or prefix component, or when the closest of its folders that exists lies outside the
/// project, as through a folder link. A missing folder of the path is allowed, so that a write may
/// create it, inside the project.
pub(super) fn path_within(root: &Path, relative: &Path) -> Result<PathBuf, ProjectFileError> {
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
    {
        return Err(ProjectFileError::OutsideProject);
    }
    let joined = root.join(relative);
    if std::fs::symlink_metadata(&joined).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(ProjectFileError::SymbolicLink);
    }
    let canonical_root = root.canonicalize().map_err(missing_or_unreadable)?;
    let existing = closest_existing_folder(joined.parent(), &canonical_root)?;
    if !existing.starts_with(&canonical_root) {
        return Err(ProjectFileError::OutsideProject);
    }
    Ok(joined)
}

/// The path of the source `name` in the `src` folder of the project at `root`, refused as
/// [`path_within`] refuses a path of the project, and also when the closest of its folders that
/// exists lies outside `src`, as through a folder link under `src` to another part of the project,
/// whose configuration and keys are no sources. While `src` does not exist, a write may create it.
pub(super) fn source_path_within(root: &Path, name: &Path) -> Result<PathBuf, ProjectFileError> {
    let path = path_within(root, &Path::new("src").join(name))?;
    let sources = match root.join("src").canonicalize() {
        Ok(sources) => sources,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(path),
        Err(error) => return Err(ProjectFileError::Unreadable(error)),
    };
    let existing = closest_existing_folder(path.parent(), &sources)?;
    if !existing.starts_with(&sources) {
        return Err(ProjectFileError::OutsideSources);
    }
    Ok(path)
}

/// Refuses `text` as the new text of the file `relative` when it is larger than the file limit, so
/// that the web interface reads again every file that it writes.
pub(super) fn check_written_size(
    relative: &str,
    text: &str,
) -> Result<(), crate::error::RuntimeError> {
    if text.len() > MAX_PROJECT_FILE_BYTES {
        return Err(crate::error::RuntimeError::InvalidConfig(
            format!(
                "{relative} would exceed the file limit ({} > {MAX_PROJECT_FILE_BYTES} bytes)",
                text.len()
            )
            .into(),
        ));
    }
    Ok(())
}

/// The canonical path of the closest of `cursor` and its ancestors that exists, or `fallback` when
/// none does.
pub(super) fn closest_existing_folder(
    mut cursor: Option<&Path>,
    fallback: &Path,
) -> Result<PathBuf, ProjectFileError> {
    while let Some(path) = cursor {
        if path.exists() {
            return path.canonicalize().map_err(ProjectFileError::Unreadable);
        }
        cursor = path.parent();
    }
    Ok(fallback.to_path_buf())
}

/// Reads the file at `path`, whose metadata was checked. The path may name another file by now, so
/// the file opens without waiting, as a named pipe that took its place would wait for a writer, and
/// without following a symbolic link that took its place, and the open file's own metadata is
/// checked before it is read. The read takes at most one byte more than the limit, which refuses a
/// file that grew after the check.
fn read_checked(path: &Path, limit: usize) -> Result<String, ProjectFileError> {
    let file = open_without_waiting(path).map_err(missing_or_unreadable)?;
    let metadata = file.metadata().map_err(ProjectFileError::Unreadable)?;
    check_metadata(&metadata, limit)?;
    let mut bytes = Vec::new();
    (&file)
        .take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(ProjectFileError::Unreadable)?;
    if bytes.len() > limit {
        let size = file.metadata().map_or(0, |grown| grown.len());
        return Err(ProjectFileError::TooLarge {
            size: size.max(bytes.len() as u64),
            limit,
        });
    }
    String::from_utf8(bytes).map_err(|_| {
        ProjectFileError::Unreadable(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "its text is not UTF-8",
        ))
    })
}

/// Refuses a file whose `metadata` is not that of a regular file of at most `limit` bytes.
fn check_metadata(metadata: &std::fs::Metadata, limit: usize) -> Result<(), ProjectFileError> {
    if !metadata.is_file() {
        return Err(ProjectFileError::NotAFile);
    }
    if metadata.len() > limit as u64 {
        return Err(ProjectFileError::TooLarge {
            size: metadata.len(),
            limit,
        });
    }
    Ok(())
}

fn missing_or_unreadable(error: std::io::Error) -> ProjectFileError {
    if error.kind() == std::io::ErrorKind::NotFound {
        ProjectFileError::Missing
    } else {
        ProjectFileError::Unreadable(error)
    }
}

/// Opens `path` to read it without waiting: a named pipe opens at once, where a plain open waits
/// for a writer. A symbolic link at `path` is not followed: its open fails.
#[cfg(unix)]
pub(super) fn open_without_waiting(path: &Path) -> std::io::Result<std::fs::File> {
    use rustix::fs::{Mode, OFlags};
    let file = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )?;
    Ok(std::fs::File::from(file))
}

/// Opens `path` to read it. Outside Unix a folder holds no named pipe, so a plain open serves.
#[cfg(not(unix))]
pub(super) fn open_without_waiting(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

#[cfg(test)]
#[path = "project_files/contract_tests.rs"]
mod contract_tests;
