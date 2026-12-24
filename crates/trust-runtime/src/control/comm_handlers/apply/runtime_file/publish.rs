//! The files of one communication apply, published as one change (specification 11 §6.8.1a,
//! "Communication apply mutation and security"): `runtime.toml` and its owned ADS or OPC UA client
//! sidecar are staged beside their targets and synced before any of them is published, and a
//! failure at any step leaves every file as it was before the operation. A deployment into a project
//! folder without a store replaces its files in the same way (specification 34 §11.2).

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::deployment::program_store::scratch_path;

/// One file of an apply's output set, and what becomes of it.
pub(super) enum Change<'a> {
    /// The file at `path` takes `text`; a missing file is created, with its missing folders. A
    /// `.toml` file keeps the layout of what the change leaves as it is.
    Write { path: &'a Path, text: &'a str },
    /// The file at `path` takes exactly `bytes`; a missing file is created, with its missing folders.
    Put { path: &'a Path, bytes: &'a [u8] },
    /// The file at `path` is removed; a missing file counts as removed.
    Remove { path: &'a Path },
}

impl Change<'_> {
    fn path(&self) -> &Path {
        match self {
            Self::Write { path, .. } | Self::Put { path, .. } | Self::Remove { path } => path,
        }
    }

    /// What the file holds after the change; none for one that goes.
    fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Write { text, .. } => Some(text.as_bytes()),
            Self::Put { bytes, .. } => Some(bytes),
            Self::Remove { .. } => None,
        }
    }
}

/// Why an output set was not published: the file of the step that failed, and the failure in
/// words for the operator.
#[derive(Debug)]
pub(super) struct PublishFailure {
    pub(super) path: PathBuf,
    pub(super) message: String,
}

/// A file as it was before the operation.
struct Earlier {
    bytes: Vec<u8>,
    permissions: Permissions,
}

/// A change once its text is staged: a staged file to put in place, or a file to remove.
enum Step<'a> {
    Put { staged: PathBuf, target: &'a Path },
    Remove { target: &'a Path },
}

/// Publishes `changes` as one change to the files that they name (specification 11 §6.8.1a).
///
/// Every file is read first, and a file that cannot be read refuses the operation. Each new text
/// is then written to a file beside its target and synced; it keeps the permissions of the file
/// that it replaces. Only when every text is staged are the changes made, in the order given: a
/// staged file is renamed over its target, a removed file is removed, and then the folders are
/// synced. When a step fails, every file that the operation already changed gets its earlier bytes
/// and permissions back, or is removed where there was none, and the staged files and the folders
/// that the operation created are removed.
///
/// The caller orders `changes` so that no `runtime.toml` names a sidecar that is not in place: a
/// sidecar's new text before `runtime.toml`, its removal after it.
///
/// # Errors
///
/// The step that failed, with its file; when a changed file could not be given its earlier content
/// back, the message says so too.
pub(super) fn publish(changes: &[Change<'_>]) -> Result<(), PublishFailure> {
    publish_with(
        changes,
        |staged, target| fs::rename(staged, target),
        crate::retain::sync_parent_dir,
    )
}

/// Writes the configuration files of a project as one change: each file takes its text, or is
/// removed where the text is `None`. A file keeps its permissions and its layout, and when one step
/// fails every file is as it was before.
///
/// # Errors
///
/// The step that failed, with its file.
pub fn write_project_files(files: &[(PathBuf, Option<String>)]) -> Result<(), String> {
    let changes: Vec<Change<'_>> = files
        .iter()
        .map(|(path, text)| match text {
            Some(text) => Change::Write { path, text },
            None => Change::Remove { path },
        })
        .collect();
    publish(&changes).map_err(|failure| failure.message)
}

/// Replaces files of a project as one change: each file takes exactly its bytes, or is removed where
/// there are none. A file keeps its permissions, and when one step fails every file is as it was
/// before.
///
/// # Errors
///
/// The step that failed, with its file.
pub(crate) fn replace_files(files: &[(PathBuf, Option<&[u8]>)]) -> Result<(), String> {
    let changes: Vec<Change<'_>> = files
        .iter()
        .map(|(path, bytes)| match bytes {
            Some(bytes) => Change::Put { path, bytes },
            None => Change::Remove { path },
        })
        .collect();
    publish(&changes).map_err(|failure| failure.message)
}

/// [`publish`], with `rename` putting a staged file in place and `sync_folder` syncing a folder,
/// so that a test can fail either step.
fn publish_with(
    changes: &[Change<'_>],
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
    sync_folder: impl Fn(&Path) -> io::Result<()>,
) -> Result<(), PublishFailure> {
    let earlier = changes
        .iter()
        .map(|change| read_earlier(change.path()))
        .collect::<Result<Vec<_>, _>>()?;
    // A loader may have normalized the source before applying the edit.
    // Patch scalars against the original bytes, including in client files.
    let patched: Vec<_> = changes
        .iter()
        .zip(&earlier)
        .map(|(change, old)| {
            let Change::Write { path, text } = change else {
                return None;
            };
            if !path.extension().is_some_and(|ext| ext == "toml") {
                return None;
            }
            let source = std::str::from_utf8(&old.as_ref()?.bytes).ok()?;
            crate::config::original_layout(source, text)
        })
        .collect();
    let changes: Vec<_> = changes
        .iter()
        .zip(&patched)
        .map(|(change, patch)| match change {
            Change::Write { path, text } => Change::Write {
                path,
                text: patch.as_deref().unwrap_or(text),
            },
            Change::Put { path, bytes } => Change::Put { path, bytes },
            Change::Remove { path } => Change::Remove { path },
        })
        .collect();
    let unchanged = |(change, old): (&Change<'_>, &Option<Earlier>)| {
        change.bytes().is_some()
            && change.bytes() == old.as_ref().map(|earlier| earlier.bytes.as_slice())
    };
    if changes.iter().zip(&earlier).all(unchanged) {
        return Ok(());
    }
    let mut created = Vec::new();
    let mut steps = Vec::with_capacity(changes.len());
    for (change, earlier) in changes.iter().zip(&earlier) {
        let target = change.path();
        let step = match change.bytes() {
            Some(bytes) => {
                let permissions = earlier.as_ref().map(|earlier| &earlier.permissions);
                match stage(target, bytes, permissions, &mut created) {
                    Ok(staged) => Step::Put { staged, target },
                    Err(failure) => return Err(undo(&[], &[], &steps, &created, failure)),
                }
            }
            None => Step::Remove { target },
        };
        steps.push(step);
    }
    for (done, step) in steps.iter().enumerate() {
        if let Err(failure) = take(step, &rename) {
            let (changed, earlier) = (&changes[..done], &earlier[..done]);
            return Err(undo(changed, earlier, &steps[done..], &created, failure));
        }
    }
    // The folders whose entries changed: removing a file that was not there changes no folder,
    // which may be missing too.
    let folders: BTreeSet<&Path> = changes
        .iter()
        .zip(&earlier)
        .filter(|(change, earlier)| change.bytes().is_some() || earlier.is_some())
        .map(|(change, _)| folder_of(change.path()))
        .collect();
    for folder in folders {
        if let Err(error) = sync_folder(folder) {
            let failure = failure_at(
                folder,
                format!("failed to sync {}: {error}", folder.display()),
            );
            return Err(undo(&changes, &earlier, &[], &created, failure));
        }
    }
    Ok(())
}

/// The file at `path` before the operation; `None` where there is no file.
fn read_earlier(path: &Path) -> Result<Option<Earlier>, PublishFailure> {
    let unreadable =
        |error: io::Error| failure_at(path, format!("failed to read {}: {error}", path.display()));
    let permissions = match fs::metadata(path) {
        Ok(metadata) => metadata.permissions(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unreadable(error)),
    };
    let bytes = fs::read(path).map_err(unreadable)?;
    Ok(Some(Earlier { bytes, permissions }))
}

/// Writes `bytes` to a new file beside `path`, after creating the missing folders of `path`, which
/// `created` records.
fn stage(
    path: &Path,
    bytes: &[u8],
    permissions: Option<&Permissions>,
    created: &mut Vec<PathBuf>,
) -> Result<PathBuf, PublishFailure> {
    let folder = folder_of(path);
    created.extend(
        folder
            .ancestors()
            .take_while(|ancestor| !ancestor.as_os_str().is_empty() && !ancestor.exists())
            .map(Path::to_path_buf),
    );
    fs::create_dir_all(folder).map_err(|error| {
        failure_at(
            folder,
            format!("failed to create {}: {error}", folder.display()),
        )
    })?;
    let staged = scratch_path(path, "apply");
    if let Err(error) = write_staged(&staged, bytes, permissions) {
        let _ = fs::remove_file(&staged);
        return Err(failure_at(
            path,
            format!("failed to write {}: {error}", path.display()),
        ));
    }
    Ok(staged)
}

/// Fills the new file `staged` with `bytes` and syncs it. With `permissions`, the file has them
/// from its creation on Unix-like systems, so that an owner-only file is never readable by others.
fn write_staged(staged: &Path, bytes: &[u8], permissions: Option<&Permissions>) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if let Some(permissions) = permissions {
            options.mode(permissions.mode());
        }
    }
    let mut file = options.open(staged)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    match permissions {
        Some(permissions) => fs::set_permissions(staged, permissions.clone()),
        None => Ok(()),
    }
}

/// Makes the change of `step`.
fn take(
    step: &Step<'_>,
    rename: &impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), PublishFailure> {
    match step {
        Step::Put { staged, target } => rename(staged, target).map_err(|error| {
            failure_at(
                target,
                format!("failed to write {}: {error}", target.display()),
            )
        }),
        Step::Remove { target } => remove_if_present(target).map_err(|error| {
            failure_at(
                target,
                format!("failed to remove {}: {error}", target.display()),
            )
        }),
    }
}

/// Undoes an operation that `failure` stopped: each file of `changed` gets its `earlier` content
/// back, the last changed first, or is removed where there was no file, and its folder is synced;
/// the staged files of `untaken` and the folders of `created` are removed. A file or folder that
/// cannot be restored is named in the message.
fn undo(
    changed: &[Change<'_>],
    earlier: &[Option<Earlier>],
    untaken: &[Step<'_>],
    created: &[PathBuf],
    mut failure: PublishFailure,
) -> PublishFailure {
    for (change, earlier) in changed.iter().zip(earlier).rev() {
        let path = change.path();
        if let Err(error) = restore(path, earlier.as_ref()) {
            failure.message.push_str(&format!(
                "; {} could not be given back its earlier content: {error}",
                path.display()
            ));
        }
    }
    for step in untaken {
        if let Step::Put { staged, .. } = step {
            let _ = fs::remove_file(staged);
        }
    }
    let mut created: Vec<&PathBuf> = created.iter().collect();
    created.sort_by_key(|folder| std::cmp::Reverse(folder.components().count()));
    for folder in created {
        let _ = fs::remove_dir(folder);
    }
    let folders: BTreeSet<&Path> = changed
        .iter()
        .map(|change| folder_of(change.path()))
        .collect();
    for folder in folders.into_iter().filter(|folder| folder.exists()) {
        if let Err(error) = crate::retain::sync_parent_dir(folder) {
            failure.message.push_str(&format!(
                "; {} could not be synced after the restore: {error}",
                folder.display()
            ));
        }
    }
    failure
}

/// Puts `earlier` back at `path` through a staged file, or removes `path` where there was no file.
fn restore(path: &Path, earlier: Option<&Earlier>) -> io::Result<()> {
    let Some(earlier) = earlier else {
        return remove_if_present(path);
    };
    let staged = scratch_path(path, "restore");
    let restored = write_staged(&staged, &earlier.bytes, Some(&earlier.permissions))
        .and_then(|()| fs::rename(&staged, path));
    if restored.is_err() {
        let _ = fs::remove_file(&staged);
    }
    restored
}

/// Removes the file at `path`; a missing file counts as removed.
fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The folder that holds `path`; a path without one is in the current folder.
fn folder_of(path: &Path) -> &Path {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn failure_at(path: &Path, message: String) -> PublishFailure {
    PublishFailure {
        path: path.to_path_buf(),
        message,
    }
}

#[cfg(test)]
#[path = "publish_tests.rs"]
mod tests;
