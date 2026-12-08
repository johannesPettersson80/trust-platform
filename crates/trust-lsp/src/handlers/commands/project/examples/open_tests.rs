//! Opening a gallery entry in one click (specification 25 §3.1). Each test writes its gallery and
//! opens into an examples folder of its own inside it; the expected copies follow from the files
//! written.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::copy_answer;
use super::open::examples_folder;
use super::tests::{packaged_gallery, real_first_lesson, Gallery};

/// Two lessons of one module; the first links the second by its relative path.
const LESSONS: &str = r#"[
    {"id": "control-lesson-01", "title": "1. Control-loop elements", "description": "D", "path": "control/m/01", "hardware": "none", "tags": ["control"]},
    {"id": "control-lesson-02", "title": "2. ON/OFF control", "description": "D", "path": "control/m/02", "hardware": "none", "tags": ["control"]}
]"#;

const PROGRAM: &str = "PROGRAM Main\nEND_PROGRAM\n";

/// Opens the entry `id` of `gallery` into the examples folder `examples`, as the gallery's Open does.
fn open(gallery: &Gallery, id: &str, examples: &Path) -> Result<Value, String> {
    copy_answer(json!({ "action": "open", "root": gallery.0, "id": id, "examples": examples }))
}

/// The examples folder of one test, inside its gallery.
fn examples_of(gallery: &Gallery) -> PathBuf {
    gallery.0.join("Documents").join("truST").join("Examples")
}

/// The names in `folder`, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder")
        .map(|item| {
            item.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).expect("the file")
}

#[test]
fn the_first_open_copies_a_lesson_whole_with_its_readme_adapted() {
    // Specification 25 §3.1: one click opens an available lesson. The first Open copies the
    // packaged entry whole into the folder named by its id in the examples folder, and adapts the
    // copy's README: a link to a sibling lesson keeps its text, followed by how to open that lesson
    // from the gallery. Catches: an Open that copies elsewhere, loses a nested or hidden file, keeps
    // the README's dead relative link, or leaves its staging folder behind.
    let gallery = Gallery::new(LESSONS);
    gallery.write("control/m/01/lesson.json", &real_first_lesson());
    gallery.write(
        "control/m/01/README.md",
        "Next: [Lesson 2](../02/README.md).\n",
    );
    gallery.write("control/m/01/src/Main.st", PROGRAM);
    gallery.write("control/m/01/.vscode/launch.json", "{}\n");
    let examples = examples_of(&gallery);

    let answer = open(&gallery, "control-lesson-01", &examples).expect("the lesson opens");

    let folder = examples.join("control-lesson-01");
    assert_eq!(
        answer,
        json!({ "ok": true, "folder": folder, "created": true })
    );
    assert_eq!(names(&examples), ["control-lesson-01"]);
    assert_eq!(
        names(&folder),
        [".vscode", "README.md", "lesson.json", "src"]
    );
    assert_eq!(read(folder.join("src/Main.st")), PROGRAM);
    assert_eq!(read(folder.join(".vscode/launch.json")), "{}\n");
    assert_eq!(
        read(folder.join("README.md")),
        "Next: Lesson 2 (to open it, use truST > Start from example and select Lesson 2).\n"
    );
}

#[test]
fn a_later_open_reopens_the_learners_copy_and_never_copies_over_it() {
    // Specification 25 §3.1: every later Open reopens the copy as the learner left it and never
    // copies over it, even when the packaged example changed since. Catches: a second click that
    // resets the learner's program to the packaged one, or makes a second copy beside it.
    let gallery = Gallery::new(
        r#"[{"id": "conveyor", "title": "Conveyor demo", "description": "D", "path": "conveyor", "hardware": "none"}]"#,
    );
    gallery.write("conveyor/src/Main.st", PROGRAM);
    let examples = examples_of(&gallery);
    open(&gallery, "conveyor", &examples).expect("the first open");
    let program = examples.join("conveyor/src/Main.st");
    let learners = "PROGRAM Main\n(* the learner's work *)\nEND_PROGRAM\n";
    std::fs::write(&program, learners).expect("the learner's edit");
    gallery.write(
        "conveyor/src/Main.st",
        "PROGRAM Main\n(* a newer package *)\nEND_PROGRAM\n",
    );

    let answer = open(&gallery, "conveyor", &examples).expect("the second open");

    assert_eq!(
        answer,
        json!({ "ok": true, "folder": examples.join("conveyor"), "created": false })
    );
    assert_eq!(read(&program), learners);
    assert_eq!(names(&examples), ["conveyor"]);
}

#[test]
fn an_unknown_entry_an_unavailable_lesson_and_a_file_in_the_copys_place_are_refused() {
    // Specification 25 §3.1: each is refused with its reason, which the extension shows. Catches: an
    // Open of a lesson the gallery shows as unavailable, a file replaced by a copy, and an examples
    // folder made by a refused Open.
    let gallery = Gallery::new(
        r#"[
            {"id": "conveyor", "title": "Conveyor demo", "description": "D", "path": "conveyor", "hardware": "none"},
            {"id": "control-lesson-01", "title": "1. Control-loop elements", "description": "D", "path": "control/m/01", "hardware": "none", "tags": ["control"]}
        ]"#,
    );
    gallery.write("conveyor/src/Main.st", PROGRAM);
    gallery.write(
        "control/m/01/README.md",
        "This lesson has no lesson.json.\n",
    );
    let examples = examples_of(&gallery);

    assert_eq!(
        open(&gallery, "nope", &examples),
        Err("The gallery has no example \"nope\".".to_owned())
    );
    let unavailable =
        open(&gallery, "control-lesson-01", &examples).expect_err("an unavailable lesson");
    assert!(
        unavailable.starts_with(
            "1. Control-loop elements cannot be opened: Lesson metadata is unavailable: "
        ),
        "{unavailable}"
    );
    assert!(
        !examples.exists(),
        "a refused Open made the examples folder"
    );

    std::fs::create_dir_all(&examples).expect("the examples folder");
    std::fs::write(examples.join("conveyor"), "a note\n").expect("a file");
    let occupied = open(&gallery, "conveyor", &examples).expect_err("a file in the copy's place");
    assert_eq!(
        occupied,
        format!(
            "{} is a file, so the example cannot be opened there; move the file to open it.",
            examples.join("conveyor").display()
        )
    );
    assert_eq!(read(examples.join("conveyor")), "a note\n");
    assert_eq!(names(&examples), ["conveyor"]);
}

#[test]
fn an_open_that_fails_part_way_leaves_no_partial_copy() {
    // Specification 25 §3.1: the copy moves into place only once complete. A lesson without a
    // README fails after its files were copied, when its README is adapted. Catches: a partial copy
    // left in the entry's folder, which every later Open would reopen as the learner's.
    let gallery = Gallery::new(LESSONS);
    gallery.write("control/m/01/lesson.json", &real_first_lesson());
    gallery.write("control/m/01/src/Main.st", PROGRAM);
    let examples = examples_of(&gallery);

    let error = open(&gallery, "control-lesson-01", &examples).expect_err("no README to adapt");

    assert!(
        error.starts_with("Could not read ") && error.contains("README.md"),
        "{error}"
    );
    assert_eq!(names(&examples), Vec::<String>::new());
}

#[test]
fn the_examples_folder_is_in_documents_or_else_in_the_home_folder() {
    // Specification 25 §3.1: `truST/Examples` in the user's Documents folder, or in the home folder
    // where the system names no Documents folder. Catches: the home folder chosen over Documents,
    // and no folder at all on a system without a Documents folder.
    let documents = PathBuf::from("/u/Documents");
    let home = PathBuf::from("/u");
    assert_eq!(
        examples_folder(Some(documents.clone()), Some(home.clone())),
        Some(documents.join("truST").join("Examples"))
    );
    assert_eq!(
        examples_folder(None, Some(home.clone())),
        Some(home.join("truST").join("Examples"))
    );
    assert_eq!(examples_folder(None, None), None);
}

#[test]
fn every_packaged_entry_can_open_and_the_first_lesson_and_the_rust_first_cell_do() {
    // The extension's packaged gallery: every id names a folder, so no entry's Open is refused for
    // its id, and lesson 1 and the Rust-first press cell open with the files they land on (§3.2):
    // the lesson's README and the cell's `src/lib.rs`. Catches: a packaged entry that one click
    // cannot open, and an Open that lands on a file the copy lacks.
    let gallery = packaged_gallery();
    let manifest: Vec<Value> =
        serde_json::from_str(&read(gallery.0.join("manifest.json"))).expect("the manifest");
    let unnamable: Vec<String> = manifest
        .iter()
        .map(|entry| entry["id"].as_str().expect("an id").to_owned())
        .filter(|id| trust_runtime::new_project::folder_name_problem(id).is_some())
        .collect();
    assert_eq!(unnamable, Vec::<String>::new());

    let examples = examples_of(&gallery);
    let lesson = open(&gallery, "control-lesson-01", &examples).expect("lesson 1 opens");
    assert_eq!(lesson["created"], json!(true));
    let lesson = examples.join("control-lesson-01");
    assert!(lesson.join("README.md").is_file() && lesson.join("src/Main.st").is_file());
    let cell = open(&gallery, "rust-first-cell", &examples).expect("the press cell opens");
    assert_eq!(cell["created"], json!(true));
    assert!(examples.join("rust-first-cell/src/lib.rs").is_file());
    assert_eq!(names(&examples), ["control-lesson-01", "rust-first-cell"]);
}
