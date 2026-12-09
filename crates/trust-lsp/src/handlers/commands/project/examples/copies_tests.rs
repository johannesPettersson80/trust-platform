//! The record of the lessons' copies that Copy to folder… made (specification 25 §3.1 and §11.6).
//! Each test writes its gallery, its copies and its extension storage inside one temporary folder;
//! the expected progress and copies follow from the folders written.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::tests::Gallery;
use super::{catalog_answer, copy_answer};

/// A starter and three lessons of one module.
const GALLERY: &str = r#"[
    {"id": "starter", "title": "S", "description": "d", "path": "starter", "hardware": "none"},
    {"id": "control-lesson-01", "title": "1", "description": "d", "path": "control/m/01", "hardware": "none", "tags": ["control"]},
    {"id": "control-lesson-02", "title": "2", "description": "d", "path": "control/m/02", "hardware": "none", "tags": ["control"]},
    {"id": "control-lesson-03", "title": "3", "description": "d", "path": "control/m/03", "hardware": "none", "tags": ["control"]}
]"#;

/// The gallery of [`GALLERY`], each lesson with the summary of its place in the course.
fn gallery() -> Gallery {
    let gallery = Gallery::new(GALLERY);
    for sequence in 1..=3 {
        gallery.write(
            &format!("control/m/0{sequence}/lesson.json"),
            &format!(
                r#"{{"schemaVersion": 2, "sequence": {sequence}, "level": "Foundation", "equipment": "Room", "principalTechnique": "P", "prerequisites": []}}"#
            ),
        );
    }
    gallery
}

/// The extension's global storage of the test.
fn store(gallery: &Gallery) -> PathBuf {
    gallery.0.join("globalStorage")
}

/// A folder of the learner's choice that holds a copy, made.
fn copy_folder(gallery: &Gallery, name: &str) -> PathBuf {
    let folder = gallery.0.join("Projects").join(name);
    std::fs::create_dir_all(&folder).expect("the copy's folder");
    folder
}

/// Records the copy of `id` in `folder`, as the extension does once Copy to folder… copied it.
fn retain(gallery: &Gallery, id: &str, folder: &Path) -> Result<Value, String> {
    copy_answer(json!({
        "action": "retain", "root": gallery.0, "id": id, "folder": folder, "store": store(gallery),
    }))
}

/// The catalog with the test's storage and the copies an earlier version recorded, `retained`.
fn catalog(gallery: &Gallery, retained: Value) -> Value {
    catalog_answer(json!({
        "root": gallery.0, "examples": gallery.examples(), "store": store(gallery), "retained": retained,
    }))
    .expect("the gallery loads")
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn a_lesson_counts_as_opened_while_a_copy_that_copy_to_folder_made_exists() {
    // Specification 25 §3.1: once Copy to folder… copied a lesson, the language server records the
    // copy, and the lesson counts as opened while the copy's folder exists; the catalog lists each
    // lesson's copies in the order they were made, each with whether its folder exists, so that a
    // deleted copy stays visible with its recovery (§11.6). Lesson 2 is copied twice, lesson 3
    // once, and lesson 3's copy is then deleted. Catches: progress that the reload to the copy
    // loses (the copy never recorded, or the record never read), a deleted copy still counted, a
    // copy recorded twice, and a deleted copy dropped from the list.
    let gallery = gallery();
    let first = copy_folder(&gallery, "first");
    let second = copy_folder(&gallery, "second");
    let third = copy_folder(&gallery, "third");

    assert_eq!(
        retain(&gallery, "control-lesson-02", &first),
        Ok(json!({ "ok": true, "recorded": true }))
    );
    assert_eq!(
        retain(&gallery, "control-lesson-02", &second),
        Ok(json!({ "ok": true, "recorded": true }))
    );
    assert_eq!(
        retain(&gallery, "control-lesson-03", &third),
        Ok(json!({ "ok": true, "recorded": true }))
    );
    assert_eq!(
        retain(&gallery, "control-lesson-02", &first),
        Ok(json!({ "ok": true, "recorded": false })),
        "a copy recorded already is kept once"
    );

    let answer = catalog(&gallery, json!([]));
    assert_eq!(
        answer["createdLessonIds"],
        json!(["control-lesson-02", "control-lesson-03"])
    );
    assert_eq!(
        answer["lessonCopies"],
        json!({
            "control-lesson-02": [
                { "folder": text(&first), "present": true },
                { "folder": text(&second), "present": true },
            ],
            "control-lesson-03": [{ "folder": text(&third), "present": true }],
        })
    );
    assert_eq!(answer["copiesProblem"], Value::Null);

    std::fs::remove_dir_all(&third).expect("the learner deletes the copy");
    let answer = catalog(&gallery, json!([]));
    assert_eq!(answer["createdLessonIds"], json!(["control-lesson-02"]));
    assert_eq!(
        answer["lessonCopies"]["control-lesson-03"],
        json!([{ "folder": text(&third), "present": false }])
    );
}

#[test]
fn the_record_is_one_file_in_the_extensions_storage_replaced_whole() {
    // Specification 25 §11.6: the record of copies is one file in the extension's global storage,
    // replaced whole, which reads back in every window of the profile; beside it is only its lock.
    // The storage folder does not exist before the first copy, as VS Code creates none. Catches: a
    // record kept anywhere else, a format that another version cannot read, and a temporary file left
    // beside the record.
    let gallery = gallery();
    let folder = copy_folder(&gallery, "first");

    retain(&gallery, "control-lesson-01", &folder).expect("recorded");

    let mut names: Vec<String> = std::fs::read_dir(store(&gallery))
        .expect("the storage")
        .map(|item| {
            item.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(names, ["lesson-copies.json", "lesson-copies.lock"]);
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(store(&gallery).join("lesson-copies.json")).expect("the record"),
    )
    .expect("the record's JSON");
    assert_eq!(
        record,
        json!({ "version": 1, "copies": [{ "lesson": "control-lesson-01", "folder": text(&folder) }] })
    );
}

#[test]
fn copies_that_an_earlier_version_kept_in_global_state_still_count() {
    // Specification 25 §11.6: the records that an earlier version kept in `globalState` are still
    // read and count as the record's copies do, first, since they are older. Lesson 1's earlier
    // copy exists; lesson 2's earlier copy is gone and the file records it too; a removed lesson's
    // copy is no lesson of the gallery; lesson 3 has an earlier copy and a newer one in the file.
    // Catches: earlier progress lost with the move to the file, a copy listed twice, a removed
    // lesson listed, and copies out of the order they were made.
    let gallery = gallery();
    let kept = copy_folder(&gallery, "kept");
    let gone = gallery.0.join("Projects").join("gone");
    let older = copy_folder(&gallery, "older");
    let newer = copy_folder(&gallery, "newer");
    let other = copy_folder(&gallery, "other");
    retain(&gallery, "control-lesson-03", &newer).expect("recorded");
    std::fs::create_dir_all(&gone).expect("the copy");
    retain(&gallery, "control-lesson-02", &gone).expect("recorded");
    std::fs::remove_dir_all(&gone).expect("the learner deletes the copy");

    let answer = catalog(
        &gallery,
        json!([
            { "lessonId": "control-lesson-01", "projectPath": text(&kept) },
            { "lessonId": "removed-lesson", "projectPath": text(&other) },
            { "lessonId": "control-lesson-02", "projectPath": text(&gone) },
            { "lessonId": "control-lesson-03", "projectPath": text(&older) },
        ]),
    );

    assert_eq!(
        answer["createdLessonIds"],
        json!(["control-lesson-01", "control-lesson-03"])
    );
    assert_eq!(
        answer["lessonCopies"],
        json!({
            "control-lesson-01": [{ "folder": text(&kept), "present": true }],
            "control-lesson-02": [{ "folder": text(&gone), "present": false }],
            "control-lesson-03": [
                { "folder": text(&older), "present": true },
                { "folder": text(&newer), "present": true },
            ],
        })
    );
}

#[test]
fn malformed_records_that_an_earlier_version_kept_are_skipped() {
    // Specification 25 §11.6: the records that an earlier version kept in `globalState` are read as
    // that version read them, which kept only a nonempty lesson id with its project's path. An empty
    // id, a path that is not text, a value that is no record, and a folder that is not an absolute
    // path are skipped, and the valid record still counts. A value that is no list holds no
    // records. Catches: a gallery that fails on a malformed record, and progress from a record that
    // names no copy.
    let gallery = gallery();
    let kept = copy_folder(&gallery, "kept");

    let answer = catalog(
        &gallery,
        json!([
            { "lessonId": "control-lesson-01", "projectPath": text(&kept) },
            { "lessonId": "", "projectPath": text(&kept) },
            { "lessonId": "control-lesson-02", "projectPath": 42 },
            "not-a-record",
            { "lessonId": "control-lesson-03", "projectPath": "Projects/kept" },
        ]),
    );

    assert_eq!(answer["createdLessonIds"], json!(["control-lesson-01"]));
    assert_eq!(
        answer["lessonCopies"],
        json!({ "control-lesson-01": [{ "folder": text(&kept), "present": true }] })
    );
    for value in [
        json!({ "lessonId": "control-lesson-01", "projectPath": text(&kept) }),
        json!("not-a-list"),
        Value::Null,
    ] {
        let answer = catalog(&gallery, value);
        assert_eq!(answer["createdLessonIds"], json!([]));
        assert_eq!(answer["lessonCopies"], json!({}));
    }
}

#[test]
fn only_a_complete_copy_of_a_lesson_is_recorded() {
    // Specification 25 §3.1: the record holds a lesson's id and the copy's absolute folder once the
    // copy is complete. An id the gallery does not list, a starter, a folder that is not absolute
    // (`src`, a folder of the test's working folder) or does not exist, and storage that is not
    // absolute are refused with the reason, and nothing is written. Catches: progress for an id the
    // gallery cannot show, a starter counted as a lesson, a record of a copy that was never made,
    // and a folder that names another one from another working folder.
    let gallery = gallery();
    let folder = copy_folder(&gallery, "first");
    let missing = gallery.0.join("Projects").join("missing");

    assert_eq!(
        retain(&gallery, "control-lesson-09", &folder),
        Err("The gallery has no lesson \"control-lesson-09\".".to_owned())
    );
    assert_eq!(
        retain(&gallery, "starter", &folder),
        Err("The gallery has no lesson \"starter\".".to_owned())
    );
    assert!(
        Path::new("src").is_dir(),
        "precondition: the tests run in the crate's folder, which holds src"
    );
    assert_eq!(
        retain(&gallery, "control-lesson-01", Path::new("src")),
        Err("The copy's folder is not an absolute path: src.".to_owned())
    );
    assert_eq!(
        retain(&gallery, "control-lesson-01", &missing),
        Err(format!(
            "The copy of the lesson is not a folder: {}.",
            missing.display()
        ))
    );
    assert_eq!(
        copy_answer(json!({
            "action": "retain", "root": gallery.0, "id": "control-lesson-01", "folder": folder,
            "store": "globalStorage",
        })),
        Err("The extension's storage is not an absolute folder: globalStorage.".to_owned())
    );
    assert!(!store(&gallery).exists(), "nothing is written");
}

#[test]
fn a_record_that_cannot_be_written_is_refused_with_the_reason() {
    // Specification 25 §3.1: when the record cannot be written, the window says why, so the
    // language server refuses with the reason; a record that cannot be read leaves its copies out of
    // the gallery, which names the problem and still shows. Catches: a failed record answered as
    // recorded, and a gallery that fails with its record.
    let gallery = gallery();
    let folder = copy_folder(&gallery, "first");
    // A storage folder below a file cannot be made, on every system.
    let blocked = gallery.0.join("a-file");
    std::fs::write(&blocked, "not a folder\n").expect("the file");
    let store = blocked.join("globalStorage");
    let record = store.join("lesson-copies.json");

    let refused = copy_answer(json!({
        "action": "retain", "root": gallery.0, "id": "control-lesson-01", "folder": folder,
        "store": store,
    }))
    .expect_err("refused");
    assert!(
        refused.starts_with(&format!(
            "The record of lesson copies {} cannot be written: ",
            record.display()
        )),
        "{refused}"
    );

    // A folder in the record's place cannot be read as the record, on every system. A record below
    // a file is not one: Windows answers that its path is not found, so it reads as no record yet.
    let store = gallery.0.join("unreadable-storage");
    let record = store.join("lesson-copies.json");
    std::fs::create_dir_all(&record).expect("a folder in the record's place");
    let answer = catalog_answer(json!({
        "root": gallery.0, "examples": gallery.examples(), "store": store, "retained": [],
    }))
    .expect("the gallery loads");
    assert_eq!(answer["entries"].as_array().map(Vec::len), Some(4));
    assert_eq!(answer["lessonCopies"], json!({}));
    let problem = answer["copiesProblem"].as_str().unwrap_or_default();
    assert!(
        problem.starts_with(&format!(
            "The record of lesson copies {} cannot be read: ",
            record.display()
        )),
        "{problem}"
    );
}

#[test]
fn copies_that_windows_record_at_the_same_time_are_all_kept() {
    // Specification 25 §3.1: the language server records each copy that Copy to folder… made. Two
    // windows of one profile can record at the same time, so eight threads each record five copies
    // of their own at once: 40 copies are recorded, each once. Catches: a record that one window
    // writes over another's, which loses the copy that the other recorded.
    let gallery = gallery();
    let windows: Vec<Vec<PathBuf>> = (0..8)
        .map(|window| {
            (0..5)
                .map(|copy| copy_folder(&gallery, &format!("window-{window}-copy-{copy}")))
                .collect()
        })
        .collect();

    std::thread::scope(|scope| {
        for folders in &windows {
            let gallery = &gallery;
            scope.spawn(move || {
                for folder in folders {
                    assert_eq!(
                        retain(gallery, "control-lesson-01", folder),
                        Ok(json!({ "ok": true, "recorded": true }))
                    );
                }
            });
        }
    });

    let answer = catalog(&gallery, json!([]));
    let recorded = answer["lessonCopies"]["control-lesson-01"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(recorded.len(), 40, "{recorded:?}");
    for folder in windows.iter().flatten() {
        let folder = json!(text(folder));
        assert_eq!(
            recorded
                .iter()
                .filter(|copy| copy["folder"] == folder)
                .count(),
            1,
            "{folder}"
        );
    }
}

#[test]
fn a_record_that_cannot_be_read_is_never_written_over_and_the_gallery_still_shows() {
    // Specification 25 §3.1: a record of copies that cannot be read only leaves its copies out; the
    // gallery still shows and names the problem, and a copy is not recorded over it, so that no
    // copy recorded before is lost. A record of another version is not read either. Catches: a
    // gallery that fails with the record, and a record replaced by one that holds only the newest
    // copy.
    let gallery = gallery();
    let folder = copy_folder(&gallery, "first");
    let record = store(&gallery).join("lesson-copies.json");
    std::fs::create_dir_all(store(&gallery)).expect("the storage");

    for (written, reason) in [
        ("{", "EOF while parsing an object at line 1 column 1"),
        (r#"{"version": 2, "copies": []}"#, "its version is 2, not 1"),
    ] {
        std::fs::write(&record, written).expect("the record");
        let problem = format!(
            "The record of lesson copies {} is not valid ({reason}). Move it away to start a new record.",
            record.display()
        );

        assert_eq!(
            retain(&gallery, "control-lesson-01", &folder),
            Err(problem.clone())
        );
        assert_eq!(
            std::fs::read_to_string(&record).expect("the record"),
            written
        );

        let answer = catalog(&gallery, json!([]));
        assert_eq!(answer["entries"].as_array().map(Vec::len), Some(4));
        assert_eq!(answer["createdLessonIds"], json!([]));
        assert_eq!(answer["lessonCopies"], json!({}));
        assert_eq!(answer["copiesProblem"], json!(problem));
    }
}
