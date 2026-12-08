//! Opening a gallery entry in one click (specification 25 §3.1): the entry's own copy in the
//! examples folder, copied whole by the first Open and reopened as the learner left it by every
//! later one, and the file the Open lands on (§3.2).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

use super::{entry_answer, program_file, read_manifest, readme, ManifestEntry};

/// Tells apart the staging folders of the opens that one language server runs at once.
static STAGING: AtomicUsize = AtomicUsize::new(0);

/// The waits before each new try of a move into place that the system refused for a moment, in
/// milliseconds: about five seconds in all (§3.1).
const MOVE_WAITS_MS: [u64; 9] = [10, 20, 40, 80, 160, 320, 640, 1280, 2560];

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

/// The user's examples folder ([`examples_folder`]).
pub(super) fn user_examples_folder() -> Option<PathBuf> {
    examples_folder(dirs::document_dir(), dirs::home_dir())
}

/// `{ ok, folder, created, landing }`: the copy of the entry `id` of the gallery in `root`, in the
/// examples folder `examples` (by default the user's, [`user_examples_folder`]), whether this Open
/// copied it, and the file it lands on, `{ kind, file }`, or `null` when the copy lacks that file.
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
    let examples = examples.or_else(user_examples_folder).ok_or_else(|| {
        "Could not find your Documents or home folder for the examples; use Copy to folder… \
         instead."
            .to_owned()
    })?;
    let folder = examples.join(&entry.id);
    // VS Code opens a folder by its path as text, so a path it cannot open is refused before
    // anything is copied.
    let Some(shown) = folder.to_str() else {
        return Err(format!(
            "{} is not a path VS Code can open; use Copy to folder… instead.",
            folder.display()
        ));
    };
    let created = match std::fs::metadata(&folder) {
        Ok(found) if found.is_dir() => false,
        Ok(_) => return Err(file_in_place(shown)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let lesson = entry.is_control_lesson();
            place_copy(&root.join(&entry.path), &folder, |staged| {
                if lesson {
                    readme::adapt_copied_readme(root, &entry.path, staged)?;
                }
                Ok(())
            })?
        }
        Err(error) => return Err(format!("Could not read {shown}: {error}")),
    };
    Ok(json!({
        "ok": true,
        "folder": shown,
        "created": created,
        "landing": landing(entry, &folder),
    }))
}

/// Why an Open is refused when the place of its copy `shown` holds a file.
fn file_in_place(shown: &str) -> String {
    format!("{shown} is a file, so the example cannot be opened there; move the file to open it.")
}

/// The file an Open of `entry` lands on in its copy `folder` (§3.2): a lesson's README, the
/// program of every other entry, while the copy holds it. The program's parts are joined as this
/// computer joins them, as `trust-runtime new` answers its focus: `src\Main.st` on Windows, where
/// joining `src/Main.st` whole would answer a path of mixed separators.
fn landing(entry: &ManifestEntry, folder: &Path) -> Value {
    let (kind, file) = if entry.is_control_lesson() {
        ("lesson", folder.join("README.md"))
    } else {
        let program = program_file(folder)
            .split('/')
            .fold(folder.to_path_buf(), |path, part| path.join(part));
        ("starter", program)
    };
    match file.to_str() {
        Some(shown) if file.is_file() => json!({ "kind": kind, "file": shown }),
        _ => Value::Null,
    }
}

/// Copies the folder `source` to `folder` whole: into a staging folder beside `folder`, which
/// `finish` completes, then moved into place, so that `folder` never holds a partial copy. Answers
/// `true`, or `false` when another Open placed the copy first.
pub(super) fn place_copy(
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
            move_into_place(
                &staging,
                folder,
                |from, to| std::fs::rename(from, to),
                std::thread::sleep,
            )
            .map_err(|error| format!("Could not move the copy into {}: {error}", folder.display()))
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

/// Moves the complete copy `staging` to `folder` with `rename`. A move that the system refuses for
/// a moment ([`refused_for_now`]) while `folder` is still free is tried again after each wait of
/// [`MOVE_WAITS_MS`], which `wait` waits.
pub(super) fn move_into_place(
    staging: &Path,
    folder: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
    wait: impl Fn(Duration),
) -> io::Result<()> {
    let mut waits = MOVE_WAITS_MS.iter();
    loop {
        match rename(staging, folder) {
            Err(error) if refused_for_now(&error) && !folder.exists() => match waits.next() {
                Some(&milliseconds) => wait(Duration::from_millis(milliseconds)),
                None => return Err(error),
            },
            moved => return moved,
        }
    }
}

/// Whether the system refused a move only for a moment: Windows refuses to move a folder while
/// another program, such as a virus scanner or the search indexer, still reads a file in it, as
/// access denied or as a sharing violation (error 32).
fn refused_for_now(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied
        || (cfg!(windows) && error.raw_os_error() == Some(32))
}

/// Copies the folder `from` to the new folder `to`, with every file and folder below it; a link is
/// copied as what it names.
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir(to)
        .map_err(|error| format!("Could not create {}: {error}", to.display()))?;
    let unreadable =
        |error: io::Error| format!("Could not read the example at {}: {error}", from.display());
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
