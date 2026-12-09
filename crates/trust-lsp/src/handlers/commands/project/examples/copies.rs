//! The record of the control lessons' copies that Copy to folder… made (specification 25 §3.1 and
//! §11.6): one file in the extension's global storage, replaced whole, which reads back in every
//! window of the profile, also in the window that the extension reloads to open the copy.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::read_manifest;

/// The record's file in the extension's global storage.
const RECORD: &str = "lesson-copies.json";
/// The record's lock beside it: the windows of one profile that record a copy at the same time take
/// turns, so that neither writes the record over the other's copy.
const LOCK: &str = "lesson-copies.lock";
/// The record's format.
const VERSION: u32 = 1;

/// One copy that Copy to folder… made: its lesson's id and its absolute folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct LessonCopy {
    pub(super) lesson: String,
    pub(super) folder: String,
}

#[derive(Serialize, Deserialize)]
struct Record {
    version: u32,
    copies: Vec<LessonCopy>,
}

/// The copies of the lessons `lesson_ids` that the gallery knows, in the order they were made: the
/// ones an earlier version recorded in `globalState` (`stored`), then the record's in `store`, each
/// once. A record that cannot be read gives none, and the reason, so that the gallery still shows.
pub(super) fn known(
    store: Option<&Path>,
    stored: Option<&Value>,
    lesson_ids: &[&str],
) -> (Vec<LessonCopy>, Option<String>) {
    let (recorded, problem) = match store.map(recorded).transpose() {
        Ok(recorded) => (recorded.unwrap_or_default(), None),
        Err(problem) => (Vec::new(), Some(problem)),
    };
    let mut copies: Vec<LessonCopy> = Vec::new();
    let earlier = stored
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(stored_copy);
    for copy in earlier.chain(recorded) {
        if lesson_ids.contains(&copy.lesson.as_str()) && !copies.contains(&copy) {
            copies.push(copy);
        }
    }
    (copies, problem)
}

/// A copy as an earlier version of the extension recorded it in `globalState`: `{ lessonId,
/// projectPath }`, the folder an absolute path. That version skipped anything else in its value,
/// and so does this; a lesson id that the gallery does not list is left out with the rest.
fn stored_copy(record: &Value) -> Option<LessonCopy> {
    let lesson = record.get("lessonId")?.as_str()?;
    let folder = record.get("projectPath")?.as_str()?;
    Path::new(folder).is_absolute().then(|| LessonCopy {
        lesson: lesson.to_owned(),
        folder: folder.to_owned(),
    })
}

/// Whether the copy's folder still exists.
pub(super) fn present(copy: &LessonCopy) -> bool {
    Path::new(&copy.folder).is_dir()
}

/// `lessonCopies`: each lesson's copies, in the order they were made, each with whether its folder
/// still exists (specification 25 §3.1).
pub(super) fn by_lesson(copies: &[LessonCopy]) -> Value {
    let mut lessons = Map::new();
    for copy in copies {
        let entry = json!({ "folder": copy.folder, "present": present(copy) });
        match lessons.get_mut(&copy.lesson).and_then(Value::as_array_mut) {
            Some(list) => list.push(entry),
            None => {
                lessons.insert(copy.lesson.clone(), Value::Array(vec![entry]));
            }
        }
    }
    Value::Object(lessons)
}

/// `retain`: `{ ok, recorded }`. Records that the complete copy of the control lesson `id` of the
/// gallery in `root` is in `folder`, in the record in `store`, after the copies recorded before it;
/// `recorded` is false when the record held that copy already.
///
/// # Errors
///
/// The gallery has no control lesson `id`; `folder` or `store` is not an absolute path, or `folder`
/// is no folder; the record cannot be read or written. Nothing is written then.
pub(super) fn retain_answer(
    root: &Path,
    id: &str,
    folder: &Path,
    store: &Path,
) -> Result<Value, String> {
    let manifest = read_manifest(root)?;
    if !manifest
        .iter()
        .any(|entry| entry.id == id && entry.is_control_lesson())
    {
        return Err(format!("The gallery has no lesson \"{id}\"."));
    }
    if !folder.is_absolute() {
        return Err(format!(
            "The copy's folder is not an absolute path: {}.",
            folder.display()
        ));
    }
    if !folder.is_dir() {
        return Err(format!(
            "The copy of the lesson is not a folder: {}.",
            folder.display()
        ));
    }
    if !store.is_absolute() {
        return Err(format!(
            "The extension's storage is not an absolute folder: {}.",
            store.display()
        ));
    }
    let copy = LessonCopy {
        lesson: id.to_owned(),
        folder: folder.to_string_lossy().into_owned(),
    };
    let recorded = retain(store, copy)?;
    Ok(json!({ "ok": true, "recorded": recorded }))
}

/// The copies that the record in `store` holds, in the order they were made: none while the store
/// holds no record.
fn recorded(store: &Path) -> Result<Vec<LessonCopy>, String> {
    let path = store.join(RECORD);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "The record of lesson copies {} cannot be read: {error}.",
                path.display()
            ))
        }
    };
    let record: Record = serde_json::from_str(&text).map_err(|error| invalid(&path, &error))?;
    if record.version != VERSION {
        return Err(invalid(
            &path,
            &format!("its version is {}, not {VERSION}", record.version),
        ));
    }
    Ok(record.copies)
}

/// Adds `copy` to the record in `store` unless it holds it, and writes the record whole: a new file
/// that replaces the old one, so that a stop leaves the old record or the whole new one. The record's
/// lock is held from the read to the write, so that a copy that another window records meanwhile is
/// kept. A record that cannot be read is never written over.
fn retain(store: &Path, copy: LessonCopy) -> Result<bool, String> {
    let path = store.join(RECORD);
    let unwritten = |error: &dyn std::fmt::Display| {
        format!(
            "The record of lesson copies {} cannot be written: {error}.",
            path.display()
        )
    };
    std::fs::create_dir_all(store).map_err(|error| unwritten(&error))?;
    // Released when it is dropped, after the write.
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(store.join(LOCK))
        .map_err(|error| unwritten(&error))?;
    lock.lock().map_err(|error| unwritten(&error))?;
    let mut copies = recorded(store)?;
    if copies.contains(&copy) {
        return Ok(false);
    }
    copies.push(copy);
    let text = serde_json::to_vec_pretty(&Record {
        version: VERSION,
        copies,
    })
    .map_err(|error| unwritten(&error))?;
    trust_runtime::deployment::program_store::write_atomic(&path, &text)
        .map_err(|error| unwritten(&error))?;
    Ok(true)
}

fn invalid(path: &Path, reason: &dyn std::fmt::Display) -> String {
    format!(
        "The record of lesson copies {} is not valid ({reason}). Move it away to start a new record.",
        path.display()
    )
}
