//! Opening a gallery entry in one click (specification 25 §3.1): the entry's own copy in the
//! examples folder, copied whole by the first Open and reopened as the learner left it by every
//! later one.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

use super::{entry_answer, read_manifest, readme};

/// Tells apart the staging folders of the opens that one language server runs at once.
static STAGING: AtomicUsize = AtomicUsize::new(0);

/// The examples folder: `truST/Examples` in the user's Documents folder `documents`, or in the
/// home folder `home` where the system names no Documents folder.
pub(super) fn examples_folder(
    documents: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    documents
        .or(home)
        .map(|base| base.join("truST").join("Examples"))
}

/// `{ ok, folder, created }`: the copy of the entry `id` of the gallery in `root`, in the examples
/// folder `examples` (by default the user's, [`examples_folder`]), and whether this Open copied it.
pub(super) fn open_answer(
    root: &Path,
    id: &str,
    examples: Option<PathBuf>,
) -> Result<Value, String> {
    let manifest = read_manifest(root)?;
    let entry = manifest
        .iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| format!("The gallery has no example \"{id}\"."))?;
    let answer = entry_answer(root, entry);
    if answer.get("copyable") != Some(&Value::Bool(true)) {
        let reason = answer
            .get("lessonAvailability")
            .and_then(|state| state.get("reason"))
            .and_then(Value::as_str)
            .unwrap_or("it is not available");
        return Err(format!("{} cannot be opened: {reason}", entry.title));
    }
    if let Some(problem) = trust_runtime::new_project::folder_name_problem(&entry.id) {
        return Err(format!(
            "The example id \"{id}\" cannot name a folder: {problem}."
        ));
    }
    let examples = examples
        .or_else(|| examples_folder(dirs::document_dir(), dirs::home_dir()))
        .ok_or_else(|| {
            "Could not find your Documents or home folder for the examples; use Copy to folder… \
             instead."
                .to_owned()
        })?;
    let folder = examples.join(&entry.id);
    let created = match std::fs::metadata(&folder) {
        Ok(found) if found.is_dir() => false,
        Ok(_) => {
            return Err(format!(
                "{} is a file, so the example cannot be opened there; move the file to open it.",
                folder.display()
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let lesson = entry.is_control_lesson();
            place_copy(&root.join(&entry.path), &folder, |staged| {
                if lesson {
                    readme::adapt_copied_readme(root, &entry.path, staged)?;
                }
                Ok(())
            })?
        }
        Err(error) => return Err(format!("Could not read {}: {error}", folder.display())),
    };
    let folder = folder
        .to_str()
        .ok_or_else(|| format!("{} is not a path VS Code can open.", folder.display()))?;
    Ok(json!({ "ok": true, "folder": folder, "created": created }))
}

/// Copies the folder `source` to `folder` whole: into a staging folder beside `folder`, which
/// `finish` completes, then moved into place, so that `folder` never holds a partial copy. Answers
/// `true`, or `false` when another Open placed the copy first.
fn place_copy(
    source: &Path,
    folder: &Path,
    finish: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<bool, String> {
    let (Some(examples), Some(name)) = (folder.parent(), folder.file_name()) else {
        return Err(format!("{} cannot hold a copy.", folder.display()));
    };
    std::fs::create_dir_all(examples)
        .map_err(|error| format!("Could not create {}: {error}", examples.display()))?;
    let staging = examples.join(format!(
        ".{}.opening-{}-{}",
        name.to_string_lossy(),
        std::process::id(),
        STAGING.fetch_add(1, Ordering::Relaxed)
    ));
    let placed = copy_folder(source, &staging)
        .and_then(|()| finish(&staging))
        .and_then(|()| {
            std::fs::rename(&staging, folder).map_err(|error| {
                format!("Could not move the copy into {}: {error}", folder.display())
            })
        });
    match placed {
        Ok(()) => Ok(true),
        Err(error) => {
            // The staging folder is never opened; one that cannot be removed only takes space.
            let _ = std::fs::remove_dir_all(&staging);
            if folder.is_dir() {
                Ok(false)
            } else {
                Err(error)
            }
        }
    }
}

/// Copies the folder `from` to the new folder `to`, with every file and folder below it; a link is
/// copied as what it names.
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir(to)
        .map_err(|error| format!("Could not create {}: {error}", to.display()))?;
    let unreadable = |error: std::io::Error| {
        format!("Could not read the example at {}: {error}", from.display())
    };
    for item in std::fs::read_dir(from).map_err(unreadable)? {
        let item = item.map_err(unreadable)?;
        let source = item.path();
        let target = to.join(item.file_name());
        let is_folder = std::fs::metadata(&source)
            .map_err(|error| format!("Could not read {}: {error}", source.display()))?
            .is_dir();
        if is_folder {
            copy_folder(&source, &target)?;
        } else {
            std::fs::copy(&source, &target)
                .map_err(|error| format!("Could not copy {}: {error}", source.display()))?;
        }
    }
    Ok(())
}
