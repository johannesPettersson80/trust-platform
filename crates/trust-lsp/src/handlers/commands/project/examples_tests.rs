//! The examples gallery (specification 25 §3.1). Each test writes its gallery; the expected entries
//! follow from the files written. The extension's former `loadExamples` isolation cases live here.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub(super) struct Gallery(pub(super) PathBuf);

impl Gallery {
    pub(super) fn new(manifest: &str) -> Self {
        let path = trust_test_support::unique_temp_path(&format!(
            "trust-lsp-examples-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("gallery");
        std::fs::write(path.join("manifest.json"), manifest).expect("manifest");
        Self(path)
    }

    pub(super) fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        std::fs::write(path, text).expect("file");
    }

    /// The gallery's catalog for the stored lesson ids `created`, with the examples folder of the
    /// gallery's own (`examples`), so that no test reads the user's.
    pub(super) fn catalog(&self, created: &[&str]) -> Result<Value, String> {
        catalog_answer(json!({ "root": self.0, "created": created, "examples": self.examples() }))
    }

    /// The gallery's own examples folder, empty until a test fills it.
    pub(super) fn examples(&self) -> PathBuf {
        self.0.join("Documents").join("truST").join("Examples")
    }
}

impl Drop for Gallery {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The gallery the extension packages: its build copies each entry of `examples/catalog.json` and
/// writes the catalog as `manifest.json` (`editors/vscode/scripts/build-examples.js`).
pub(super) fn packaged_gallery() -> Gallery {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let catalog = std::fs::read_to_string(examples.join("catalog.json")).expect("the catalog");
    let gallery = Gallery::new(&catalog);
    let entries: Vec<Value> = serde_json::from_str(&catalog).expect("the catalog's JSON");
    for entry in &entries {
        let path = entry["path"].as_str().expect("an entry's path");
        copy_folder(&examples.join(path), &gallery.0.join(path));
    }
    gallery
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for item in std::fs::read_dir(from).expect("the example's folder") {
        let item = item.expect("a folder entry");
        let target = to.join(item.file_name());
        if item.file_type().expect("its type").is_dir() {
            copy_folder(&item.path(), &target);
        } else {
            std::fs::copy(item.path(), &target).expect("a copy");
        }
    }
}

fn entry(answer: &Value, id: &str) -> Value {
    answer["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|entry| entry["id"] == id)
        .cloned()
        .expect("the entry")
}

/// The packaged first lesson, which holds its complete contract.
pub(super) fn real_first_lesson() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../examples/control/01-feedback-foundations-and-temperature-control/01-cold-storage-loop-anatomy/lesson.json",
        ),
    )
    .expect("lesson.json")
}

const ISOLATION_MANIFEST: &str = r#"[
    {"id": "valid-starter", "title": "Valid starter", "description": "Runs", "path": "valid-starter", "hardware": "none"},
    {"id": "missing-lesson", "title": "Missing", "description": "Unavailable", "path": "missing-lesson", "hardware": "none", "tags": ["control"]},
    {"id": "invalid-json", "title": "Invalid JSON", "description": "Unavailable", "path": "invalid-json", "hardware": "none", "tags": ["control"]},
    {"id": "invalid-schema", "title": "Invalid schema", "description": "Unavailable", "path": "invalid-schema", "hardware": "none", "tags": ["control"]}
]"#;

#[test]
fn a_broken_lesson_is_unavailable_and_every_entry_stays() {
    // Spec 25 §3.1: a missing, unreadable or invalid lesson.json makes only that lesson unavailable,
    // with a concrete reason; the starter has no lesson state. Catches: one bad lesson failing the
    // gallery, or a broken lesson offered as runnable.
    let gallery = Gallery::new(ISOLATION_MANIFEST);
    gallery.write("invalid-json/lesson.json", "{not-json");
    gallery.write("invalid-schema/lesson.json", "{}");
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let ids: Vec<&str> = answer["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "valid-starter",
            "missing-lesson",
            "invalid-json",
            "invalid-schema"
        ]
    );
    let starter = entry(&answer, "valid-starter");
    assert_eq!(starter.get("lessonAvailability"), None);
    assert_eq!(starter.get("lesson"), None);
    assert_eq!(starter["copyable"], json!(true));
    for id in ["missing-lesson", "invalid-json"] {
        let broken = entry(&answer, id);
        assert_eq!(
            broken["lessonAvailability"]["kind"],
            json!("unavailable"),
            "{id}"
        );
        assert!(
            broken["lessonAvailability"]["reason"]
                .as_str()
                .is_some_and(|reason| reason.starts_with("Lesson metadata is unavailable: ")),
            "{id}: {broken}"
        );
        assert_eq!(broken["copyable"], json!(false), "{id}");
        assert_eq!(broken.get("lesson"), None, "{id}");
    }
    let invalid = entry(&answer, "invalid-schema");
    assert_eq!(
        invalid["lessonAvailability"],
        json!({ "kind": "unavailable", "reason": "Missing string 'level'." })
    );
    assert_eq!(invalid["copyable"], json!(false));
}

#[test]
fn a_complete_lesson_is_available_and_carries_its_contract() {
    let gallery = Gallery::new(
        r#"[{"id": "control-lesson-01", "title": "1. Control-loop elements", "description": "D", "path": "control/m/01", "hardware": "none", "tags": ["control", "simulator"]}]"#,
    );
    let lesson = real_first_lesson();
    gallery.write("control/m/01/lesson.json", &lesson);
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let first = entry(&answer, "control-lesson-01");
    assert_eq!(first["lessonAvailability"], json!({ "kind": "available" }));
    assert_eq!(first["copyable"], json!(true));
    assert_eq!(
        first["lesson"],
        serde_json::from_str::<Value>(&lesson).expect("JSON")
    );
    assert_eq!(first["tags"], json!(["control", "simulator"]));
}

#[test]
fn a_malformed_manifest_fails_the_gallery() {
    // Spec 25 §3.1: entry-level isolation never hides catalog corruption.
    let not_json = Gallery::new("not-json").catalog(&[]).expect_err("refused");
    assert!(
        not_json.starts_with("The examples manifest is not valid JSON: "),
        "{not_json}"
    );
    assert_eq!(
        Gallery::new("{}").catalog(&[]).expect_err("refused"),
        "examples manifest must be an array"
    );
    assert_eq!(
        Gallery::new("[1]").catalog(&[]).expect_err("refused"),
        "examples manifest entry 0 is not an object"
    );
    assert_eq!(
        Gallery::new(
            r#"[{"id": "a", "title": "", "description": "d", "path": "p", "hardware": "none"}]"#
        )
        .catalog(&[])
        .expect_err("refused"),
        "examples manifest entry 0 missing string 'title'"
    );
    let missing =
        catalog_answer(json!({ "root": "/nonexistent/trust-examples" })).expect_err("refused");
    assert!(
        missing.starts_with("Could not read the examples manifest: "),
        "{missing}"
    );
}

#[test]
fn progress_keeps_every_listed_lesson_and_drops_ids_the_gallery_no_longer_lists() {
    // Progress belongs to a stable lesson id: an unavailable lesson whose summary still orders the
    // course keeps it; a removed lesson and a starter (no lesson) drop. The stored order stays.
    // Catches: progress lost while a lesson is temporarily invalid, or kept for a removed lesson.
    let gallery = Gallery::new(
        r#"[
            {"id": "starter", "title": "S", "description": "d", "path": "starter", "hardware": "none"},
            {"id": "summary-only", "title": "2", "description": "d", "path": "control/m/02", "hardware": "none", "tags": ["control"]},
            {"id": "broken", "title": "3", "description": "d", "path": "control/m/03", "hardware": "none", "tags": ["control"]}
        ]"#,
    );
    gallery.write(
        "control/m/02/lesson.json",
        r#"{"schemaVersion": 2, "sequence": 2, "level": "Foundation", "equipment": "Room", "principalTechnique": "P", "prerequisites": []}"#,
    );
    gallery.write("control/m/03/lesson.json", "{");
    let answer = gallery
        .catalog(&["summary-only", "removed", "starter", "broken"])
        .expect("the gallery loads");
    assert_eq!(answer["createdLessonIds"], json!(["summary-only"]));
    let summary = entry(&answer, "summary-only");
    assert_eq!(summary["copyable"], json!(false));
    assert_eq!(summary["lesson"]["sequence"], json!(2));
}

#[test]
fn a_lesson_whose_own_copy_is_in_the_examples_folder_counts_as_opened() {
    // Specification 25 §3.1: a lesson counts as opened while its own copy is in the examples
    // folder, after the stored ids the progress keeps; a starter's copy, a file in a lesson's place
    // and a lesson's id already stored add nothing. Catches: progress lost when the window turns
    // to the copy before the stored ids are saved, a starter counted as a lesson, a file taken for
    // a copy, and a lesson counted twice.
    let gallery = Gallery::new(
        r#"[
            {"id": "starter", "title": "S", "description": "d", "path": "starter", "hardware": "none"},
            {"id": "control-lesson-01", "title": "1", "description": "d", "path": "control/m/01", "hardware": "none", "tags": ["control"]},
            {"id": "control-lesson-02", "title": "2", "description": "d", "path": "control/m/02", "hardware": "none", "tags": ["control"]},
            {"id": "control-lesson-03", "title": "3", "description": "d", "path": "control/m/03", "hardware": "none", "tags": ["control"]},
            {"id": "control-lesson-04", "title": "4", "description": "d", "path": "control/m/04", "hardware": "none", "tags": ["control"]}
        ]"#,
    );
    for sequence in 1..=4 {
        gallery.write(
            &format!("control/m/0{sequence}/lesson.json"),
            &format!(
                r#"{{"schemaVersion": 2, "sequence": {sequence}, "level": "Foundation", "equipment": "Room", "principalTechnique": "P", "prerequisites": []}}"#
            ),
        );
    }
    let examples = gallery.examples();
    for copy in ["starter", "control-lesson-03", "control-lesson-02"] {
        std::fs::create_dir_all(examples.join(copy)).expect("a copy");
    }
    std::fs::write(examples.join("control-lesson-04"), "a note\n").expect("a file");

    let answer = gallery
        .catalog(&["control-lesson-02"])
        .expect("the gallery loads");

    assert_eq!(
        answer["createdLessonIds"],
        json!(["control-lesson-02", "control-lesson-03"])
    );
}

#[test]
fn every_lesson_of_the_packaged_gallery_can_be_copied() {
    // The VS Code extension's packaged gallery: 101 entries, of which the 89 course lessons hold
    // their complete contracts. Catches: a shipped lesson the gallery would show as unavailable.
    let gallery = packaged_gallery();
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let entries = answer["entries"].as_array().expect("entries");
    let lessons: Vec<&Value> = entries
        .iter()
        .filter(|entry| entry.get("lessonAvailability").is_some())
        .collect();
    assert_eq!(lessons.len(), 89);
    let refused: Vec<String> = lessons
        .iter()
        .filter(|entry| entry["copyable"] != json!(true))
        .map(|entry| format!("{}: {}", entry["id"], entry["lessonAvailability"]["reason"]))
        .collect();
    assert_eq!(refused, Vec::<String>::new());
    assert!(entries.iter().all(|entry| entry["copyable"] == json!(true)));
}

#[test]
fn a_card_says_what_its_packaged_default_needs() {
    // Specification 25 §3.1: a card of an example that is not a course lesson says `Runs in
    // simulator` when its packaged io.toml uses the simulated driver, and then its hardware is
    // optional; without that default its hardware is required. Catches: the badge decided by a
    // list of ids (rust-function-block, simulated, showed none), a hardware example that runs in the
    // simulator shown as requiring its hardware, and a lesson given a starter's badge.
    let gallery = Gallery::new(
        r#"[
          {"id":"sim","title":"Sim","description":"d","path":"sim","hardware":"none","tags":["simulator"]},
          {"id":"ads","title":"ADS","description":"d","path":"ads","hardware":"twincat","tags":["ads"]},
          {"id":"other","title":"Other","description":"d","path":"other","hardware":"profinet"},
          {"id":"pi-field","title":"Pi","description":"d","path":"pi-field","hardware":"raspberrypi"},
          {"id":"plain","title":"Plain","description":"d","path":"plain","hardware":"none"},
          {"id":"control-lesson","title":"Lesson","description":"d","path":"control/lesson","hardware":"none","tags":["control"]}
        ]"#,
    );
    let simulated = "[io]\ndriver = \"simulated\"\nparams = {}\n";
    gallery.write("sim/io.toml", simulated);
    gallery.write("ads/io.toml", simulated);
    gallery.write("other/io.toml", simulated);
    gallery.write("pi-field/io.toml", "[io]\ndriver = \"gpio\"\nparams = {}\n");
    gallery.write("plain/src/Main.st", "PROGRAM Main\nEND_PROGRAM\n");
    gallery.write("control/lesson/io.toml", simulated);
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let badges = |id: &str| {
        let entry = entry(&answer, id);
        (
            entry.get("execution").cloned(),
            entry["hardwareLabel"].clone(),
            entry["hardwareRequired"].clone(),
        )
    };
    let runs = Some(json!("Runs in simulator"));
    assert_eq!(
        badges("sim"),
        (runs.clone(), json!("No hardware needed"), json!(false))
    );
    assert_eq!(
        badges("ads"),
        (
            runs.clone(),
            json!("Hardware optional: TwinCAT"),
            json!(false)
        )
    );
    assert_eq!(
        badges("other"),
        (runs, json!("Hardware optional: profinet"), json!(false))
    );
    assert_eq!(
        badges("pi-field"),
        (None, json!("Requires Raspberry Pi"), json!(true))
    );
    assert_eq!(badges("plain"), (None, json!("No hardware"), json!(false)));
    assert_eq!(
        badges("control-lesson"),
        (None, json!("No hardware"), json!(false))
    );
}

#[test]
fn a_copied_starter_opens_its_program_and_a_rust_first_one_its_crate() {
    // Specification 25 §3.2 and specification 48 RU-65: the gallery names each entry's program, the
    // file a copied starter opens, as Create Project opens a new project's. A Rust-first project,
    // whose trust.toml makes the project's own folder its crate, has it in `src/lib.rs`; a
    // Structured Text project, and one whose crate lies in `rust/` and is called from
    // `src/Main.st`, in `src/Main.st`. Catches a Rust-first starter that would land on a
    // `src/Main.st` it does not have, and a project with Rust in `rust/` taken for a Rust-first one.
    let gallery = Gallery::new(
        r#"[
          {"id":"st","title":"ST","description":"d","path":"st","hardware":"none"},
          {"id":"with-rust","title":"With Rust","description":"d","path":"with-rust","hardware":"none"},
          {"id":"rust-first","title":"Rust-first","description":"d","path":"rust-first","hardware":"none"}
        ]"#,
    );
    gallery.write("st/src/Main.st", "PROGRAM Main\nEND_PROGRAM\n");
    gallery.write("with-rust/trust.toml", "[rust]\ncrate = \"rust\"\n");
    gallery.write(
        "rust-first/trust.toml",
        "[rust]\ncrate = \".\"\n\n[resource]\nname = \"CellRes\"\n",
    );
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let program = |id: &str| entry(&answer, id)["program"].clone();
    assert_eq!(program("st"), json!("src/Main.st"));
    assert_eq!(program("with-rust"), json!("src/Main.st"));
    assert_eq!(program("rust-first"), json!("src/lib.rs"));
}

#[test]
fn every_example_of_the_packaged_gallery_holds_the_program_it_opens() {
    // Specification 25 §3.2: every packaged entry holds the program that the gallery names for it,
    // so a copied starter opens a file that is there; the Rust-first press cell's is its crate's
    // `src/lib.rs`. Catches an example packaged without its program, and a Rust-first example sent
    // to a `src/Main.st` it does not have.
    let gallery = packaged_gallery();
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let entries = answer["entries"].as_array().expect("entries");
    let missing: Vec<String> = entries
        .iter()
        .filter_map(|entry| {
            let path = entry["path"].as_str().expect("a path");
            let program = entry["program"].as_str().expect("a program");
            (!gallery.0.join(path).join(program).is_file()).then(|| format!("{path}/{program}"))
        })
        .collect();
    assert_eq!(missing, Vec::<String>::new());
    assert_eq!(
        entry(&answer, "rust-first-cell")["program"],
        json!("src/lib.rs")
    );
    assert_eq!(
        entry(&answer, "rust-service")["program"],
        json!("src/Main.st")
    );
}

#[test]
fn every_example_of_the_packaged_gallery_says_it_runs_in_the_simulator() {
    // The examples the extension packages, other than the course lessons, all ship the simulated
    // driver, so each card says `Runs in simulator`; TwinCAT ADS and Raspberry Pi keep their
    // hardware optional, the others need none (specification 25 §3.1). Catches: an example that
    // runs in the simulator without its badge, as rust-function-block had.
    let gallery = packaged_gallery();
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let examples: Vec<&Value> = answer["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|entry| entry.get("lessonAvailability").is_none())
        .collect();
    assert!(examples
        .iter()
        .any(|entry| entry["id"] == "rust-function-block"));
    for example in &examples {
        assert_eq!(
            example["execution"], "Runs in simulator",
            "{}",
            example["id"]
        );
        assert_eq!(example["hardwareRequired"], false, "{}", example["id"]);
        let expected = match example["id"].as_str() {
            Some("twincat-ads") => "Hardware optional: TwinCAT",
            Some("raspberry-pi") => "Hardware optional: Raspberry Pi",
            _ => "No hardware needed",
        };
        assert_eq!(example["hardwareLabel"], expected, "{}", example["id"]);
    }
}

/// The rows of the table under "## The bundled starters" of the page `start-from-example.md`: each
/// example's title, in bold in the first column, and the hardware badge in the second.
fn starter_rows(page: &str) -> BTreeMap<String, String> {
    let mut rows = BTreeMap::new();
    let mut inside = false;
    for line in page.lines() {
        if line.starts_with('#') {
            inside = line.trim_end() == "## The bundled starters";
            continue;
        }
        let Some(row) = line.strip_prefix("| **").filter(|_| inside) else {
            continue;
        };
        let cells: Vec<&str> = row.split('|').collect();
        if let (Some(title), Some(hardware)) = (cells[0].split("**").next(), cells.get(1)) {
            rows.insert(title.to_owned(), hardware.trim().to_owned());
        }
    }
    rows
}

#[test]
fn the_start_from_example_page_names_every_starter_with_its_cards_badge() {
    // The page "Start From An Example" names, in its table of the bundled starters, every example
    // of the packaged gallery that is no course lesson, by the title its card shows and with the
    // hardware badge its card shows, and no other (checklist G282c; specification 25 §3.1). Catches
    // a starter added to the catalog without its row, a renamed or removed one that stays, and a
    // badge that the page states otherwise than the card.
    let gallery = packaged_gallery();
    let answer = gallery.catalog(&[]).expect("the gallery loads");
    let cards: BTreeMap<String, String> = answer["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|entry| entry.get("lessonAvailability").is_none())
        .map(|entry| {
            (
                entry["title"].as_str().expect("a title").to_owned(),
                entry["hardwareLabel"].as_str().expect("a badge").to_owned(),
            )
        })
        .collect();
    let page = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/public/start/start-from-example.md"),
    )
    .expect("the page");
    let rows = starter_rows(&page);
    let missing: Vec<&String> = cards
        .keys()
        .filter(|title| !rows.contains_key(*title))
        .collect();
    let unknown: Vec<&String> = rows
        .keys()
        .filter(|title| !cards.contains_key(*title))
        .collect();
    let badges: Vec<String> = rows
        .iter()
        .filter_map(|(title, badge)| {
            cards
                .get(title)
                .filter(|card| *card != badge)
                .map(|card| format!("{title}: the page says {badge:?}, the card {card:?}"))
        })
        .collect();
    assert!(
        missing.is_empty() && unknown.is_empty() && badges.is_empty(),
        "the page lacks {missing:?}, names {unknown:?}, which no card shows, and states other \
         badges: {badges:?}"
    );
}

#[test]
fn the_readme_action_reports_whether_it_changed_the_copy() {
    let gallery = Gallery::new(
        r#"[{"id": "a", "title": "A", "description": "d", "path": "control/m/01", "hardware": "none", "tags": ["control"]}]"#,
    );
    gallery.write("copy/README.md", "No links here.\n");
    let answer = copy_answer(json!({
        "action": "readme",
        "root": gallery.0,
        "entryPath": "control/m/01",
        "destination": gallery.0.join("copy"),
    }))
    .expect("answer");
    assert_eq!(answer, json!({ "ok": true, "changed": false }));
    let missing = copy_answer(json!({
        "action": "readme",
        "root": gallery.0,
        "entryPath": "control/m/01",
        "destination": gallery.0.join("nowhere"),
    }))
    .expect_err("no README");
    assert!(missing.starts_with("Could not read "), "{missing}");
}

#[test]
fn a_copy_takes_a_folder_name_by_the_rule_of_a_new_project() {
    // The extension's former `validateExampleFolderName` cases (specification 25 §3.1): empty, a path
    // marker, a separator, a character Windows refuses and a reserved device name are refused; a plain
    // name passes, trimmed. Catches: a copy into a folder outside the destination or one Windows
    // cannot open.
    for invalid in [
        "",
        ".",
        "..",
        "lesson/name",
        "lesson\\name",
        "lesson<1>",
        "CON",
        "nul.txt",
        "lesson.",
    ] {
        let answer = copy_answer(json!({ "action": "name", "name": invalid })).expect("answer");
        let problem = answer["problem"].as_str().unwrap_or_default();
        assert!(
            problem.starts_with("The project name ") && problem.ends_with('.'),
            "{invalid:?}: {answer}"
        );
    }
    let answer =
        copy_answer(json!({ "action": "name", "name": "  cold-storage-lesson " })).expect("answer");
    assert_eq!(answer["problem"], Value::Null);
    assert_eq!(answer["name"], json!("cold-storage-lesson"));
}
