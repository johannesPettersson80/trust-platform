//! Opening a gallery entry in one click (specification 25 §3.1). Each test writes its gallery and
//! opens into an examples folder of its own inside it; the expected copies follow from the files
//! written.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::copy_answer;
use super::open::{examples_folder, move_into_place, place_copy};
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
    let examples = gallery.examples();

    let answer = open(&gallery, "control-lesson-01", &examples).expect("the lesson opens");

    let folder = examples.join("control-lesson-01");
    assert_eq!(
        answer,
        json!({
            "ok": true,
            "folder": folder,
            "created": true,
            "landing": { "kind": "lesson", "file": folder.join("README.md") },
        })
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
    // copies over it, even when the packaged example changed since. The landing is the program's
    // absolute path in this computer's separators. Catches: a second click that resets the
    // learner's program to the packaged one, or makes a second copy beside it, and on Windows a
    // landing of mixed separators, `…\conveyor\src/Main.st` (#1110's first Windows run).
    let gallery = Gallery::new(
        r#"[{"id": "conveyor", "title": "Conveyor demo", "description": "D", "path": "conveyor", "hardware": "none"}]"#,
    );
    gallery.write("conveyor/src/Main.st", PROGRAM);
    let examples = gallery.examples();
    open(&gallery, "conveyor", &examples).expect("the first open");
    let program = examples.join("conveyor").join("src").join("Main.st");
    let learners = "PROGRAM Main\n(* the learner's work *)\nEND_PROGRAM\n";
    std::fs::write(&program, learners).expect("the learner's edit");
    gallery.write(
        "conveyor/src/Main.st",
        "PROGRAM Main\n(* a newer package *)\nEND_PROGRAM\n",
    );

    let answer = open(&gallery, "conveyor", &examples).expect("the second open");

    assert_eq!(
        answer,
        json!({
            "ok": true,
            "folder": examples.join("conveyor"),
            "created": false,
            "landing": { "kind": "starter", "file": program },
        })
    );
    assert_eq!(read(&program), learners);
    assert_eq!(names(&examples), ["conveyor"]);
}

#[test]
fn a_copy_without_its_landing_file_opens_with_no_landing() {
    // Specification 25 §3.1: the answer names the file to land on while the copy holds it; a copy
    // without it opens with no landing. Catches: an Open that lands on the learner's deleted README
    // or program, which then fails in the new window, and one that copies it back.
    let gallery = Gallery::new(LESSONS);
    gallery.write("control/m/01/lesson.json", &real_first_lesson());
    gallery.write("control/m/01/README.md", "Lesson 1.\n");
    gallery.write("control/m/01/src/Main.st", PROGRAM);
    let examples = gallery.examples();
    open(&gallery, "control-lesson-01", &examples).expect("the first open");
    let folder = examples.join("control-lesson-01");
    std::fs::remove_file(folder.join("README.md")).expect("the learner deletes the README");

    let answer = open(&gallery, "control-lesson-01", &examples).expect("the second open");

    assert_eq!(
        answer,
        json!({ "ok": true, "folder": folder, "created": false, "landing": null })
    );
    assert_eq!(names(&folder), ["lesson.json", "src"]);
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
    let examples = gallery.examples();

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
    let examples = gallery.examples();

    let error = open(&gallery, "control-lesson-01", &examples).expect_err("no README to adapt");

    assert!(
        error.starts_with("Could not read ") && error.contains("README.md"),
        "{error}"
    );
    assert_eq!(names(&examples), Vec::<String>::new());
}

#[test]
fn the_copy_moves_into_place_only_once_complete() {
    // Specification 25 §3.1: the first Open copies into a staging folder beside the copy, which
    // moves into place only once complete. Catches: a copy made in its place, which a crash or a
    // second Open meanwhile would find partial and reopen as the learner's.
    let gallery = Gallery::new("[]");
    gallery.write("source/src/Main.st", PROGRAM);
    let examples = gallery.examples();
    let folder = examples.join("conveyor");
    let finished = Cell::new(false);

    let placed = place_copy(&gallery.0.join("source"), &folder, |staged| {
        assert_ne!(staged, folder, "the copy is made in its place");
        assert_eq!(staged.parent(), Some(examples.as_path()));
        assert!(
            !folder.exists(),
            "the copy is in place before it is complete"
        );
        assert_eq!(read(staged.join("src/Main.st")), PROGRAM);
        finished.set(true);
        Ok(())
    });

    assert_eq!(placed, Ok(true));
    assert!(finished.get());
    assert_eq!(names(&examples), ["conveyor"]);
    assert_eq!(read(folder.join("src/Main.st")), PROGRAM);
}

#[test]
fn an_open_that_finds_the_copy_placed_meanwhile_keeps_that_copy() {
    // Specification 25 §3.1: an Open never copies over a copy. Two Opens at once, from two windows,
    // both copy; the later one finds the copy in place when it would move its own. Catches: a later
    // Open that replaces the first copy, fails although the copy is there, or leaves its staging
    // folder behind.
    let gallery = Gallery::new("[]");
    gallery.write("source/src/Main.st", PROGRAM);
    let examples = gallery.examples();
    let folder = examples.join("conveyor");

    let placed = place_copy(&gallery.0.join("source"), &folder, |_| {
        std::fs::create_dir_all(&folder).expect("the other Open's copy");
        std::fs::write(folder.join("theirs.st"), "the other Open's\n").expect("its file");
        Ok(())
    });

    assert_eq!(placed, Ok(false));
    assert_eq!(names(&folder), ["theirs.st"]);
    assert_eq!(names(&examples), ["conveyor"]);
}

#[test]
fn a_move_the_system_refuses_for_a_moment_is_tried_again_for_about_five_seconds() {
    // Specification 25 §3.1: a move into place that the system refuses for a moment, as Windows
    // does while a virus scanner still reads a copied file, is tried again for about five seconds.
    // Catches: a first Open that fails at once on Windows, one that waits on for good, and one that
    // waits on another error or on a copy another Open placed meanwhile.
    let gallery = Gallery::new("[]");
    let staging = gallery.0.join(".conveyor.opening");
    let free = gallery.0.join("conveyor");
    let moves = |refusals: usize, error: fn() -> io::Error, folder: &Path| {
        let tries = Cell::new(0);
        let waited = RefCell::new(Vec::new());
        let moved = move_into_place(
            &staging,
            folder,
            |_, _| {
                tries.set(tries.get() + 1);
                if tries.get() <= refusals {
                    Err(error())
                } else {
                    Ok(())
                }
            },
            |wait| waited.borrow_mut().push(wait.as_millis()),
        );
        (
            moved.map_err(|error| error.kind()),
            tries.get(),
            waited.take(),
        )
    };
    let denied = || io::Error::from(io::ErrorKind::PermissionDenied);

    let (moved, tries, waited) = moves(2, denied, &free);
    assert_eq!((moved, tries, waited.len()), (Ok(()), 3, 2));

    let (moved, tries, waited) = moves(usize::MAX, denied, &free);
    assert_eq!(moved, Err(io::ErrorKind::PermissionDenied));
    assert_eq!(tries, waited.len() + 1);
    let total: u128 = waited.iter().sum();
    assert!((4_000..=6_000).contains(&total), "waited {total} ms");

    let (moved, tries, waited) = moves(1, || io::Error::from(io::ErrorKind::NotFound), &free);
    assert_eq!(
        (moved, tries, waited.len()),
        (Err(io::ErrorKind::NotFound), 1, 0)
    );

    let taken = gallery.0.join("taken");
    std::fs::create_dir(&taken).expect("a copy another Open placed");
    let (moved, tries, waited) = moves(1, denied, &taken);
    assert_eq!(
        (moved, tries, waited.len()),
        (Err(io::ErrorKind::PermissionDenied), 1, 0)
    );

    // Windows names a file another program holds a sharing violation, error 32.
    #[cfg(windows)]
    {
        let (moved, tries, _) = moves(1, || io::Error::from_raw_os_error(32), &free);
        assert_eq!((moved, tries), (Ok(()), 2));
    }
}

#[cfg(unix)]
#[test]
fn an_examples_folder_vs_code_cannot_open_is_refused_before_anything_is_copied() {
    // Specification 25 §3.1: an examples folder whose path VS Code cannot open, which only a
    // Documents or home folder named in bytes that are no text gives, is refused before anything
    // is copied. Catches: a copy made first, which every later Open then fails to open.
    use std::os::unix::ffi::OsStrExt;

    let gallery = Gallery::new(
        r#"[{"id": "conveyor", "title": "Conveyor demo", "description": "D", "path": "conveyor", "hardware": "none"}]"#,
    );
    gallery.write("conveyor/src/Main.st", PROGRAM);
    let examples = gallery
        .0
        .join(std::ffi::OsStr::from_bytes(b"Examples-\xff"));

    let error = super::open::open_answer(&gallery.0, "conveyor", Some(examples.clone()))
        .expect_err("a path VS Code cannot open");

    assert_eq!(
        error,
        format!(
            "{} is not a path VS Code can open; use Copy to folder… instead.",
            examples.join("conveyor").display()
        )
    );
    assert!(
        !examples.exists(),
        "a refused Open made the examples folder"
    );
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
fn every_packaged_entry_opens_on_a_file_its_copy_holds() {
    // The extension's packaged gallery, whose every lesson is available: one click opens every
    // entry, each into the folder named by its id, landing on a file its copy holds (§3.2): a
    // lesson's README and every other entry's program, such as lesson 1's README and the Rust-first
    // press cell's `src/lib.rs`. Catches: a packaged entry that one click cannot open, an id that
    // names no folder, and an Open that lands on a file the copy lacks or on the wrong kind.
    let gallery = packaged_gallery();
    let manifest: Vec<Value> =
        serde_json::from_str(&read(gallery.0.join("manifest.json"))).expect("the manifest");
    let examples = gallery.examples();
    let mut ids = Vec::new();
    for entry in &manifest {
        let id = entry["id"].as_str().expect("an id");
        let answer = open(&gallery, id, &examples)
            .unwrap_or_else(|error| panic!("{id} does not open: {error}"));
        let folder = examples.join(id);
        assert_eq!(answer["folder"], json!(folder), "{id}");
        assert_eq!(answer["created"], json!(true), "{id}");
        let lesson = entry["tags"]
            .as_array()
            .is_some_and(|tags| tags.iter().any(|tag| tag == "control"));
        assert_eq!(
            answer["landing"]["kind"],
            json!(if lesson { "lesson" } else { "starter" }),
            "{id}"
        );
        let file = PathBuf::from(answer["landing"]["file"].as_str().expect("a landing file"));
        assert!(
            file.starts_with(&folder) && file.is_file(),
            "{id}: {file:?}"
        );
        ids.push(id.to_owned());
    }
    ids.sort();
    assert_eq!(names(&examples), ids);
    let lands =
        |id: &str| open(&gallery, id, &examples).expect("a later open")["landing"]["file"].clone();
    assert_eq!(
        lands("control-lesson-01"),
        json!(examples.join("control-lesson-01").join("README.md"))
    );
    assert_eq!(
        lands("rust-first-cell"),
        json!(examples.join("rust-first-cell").join("src").join("lib.rs"))
    );
}
