//! The save contract when a save's answer is lost (specification 11, "Unified Web IDE editor save
//! contract"): the tab sends the save again, unchanged and with its id, and the server answers it
//! with the version that it wrote. Until 7 December 2026 (checklist G488) the server refused it as a
//! conflict with its own write, and refused the tab's next save so too.
use super::*;

const FIRST: &str = "PROGRAM Main\nVAR\nA : INT;\nEND_VAR\nEND_PROGRAM\n";
const TYPED: &str = "PROGRAM Main\nVAR\nA : INT;\nB : INT;\nEND_VAR\nEND_PROGRAM\n";

/// A project with `main.st`, an Editor session's token and the version at which it opened the file.
fn opened_project(name: &str) -> (PathBuf, WebIdeState, String, u64) {
    let project = project_dir(name);
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let opened = state
        .open_source(&session.token, "main.st")
        .expect("open main.st");
    (project, state, session.token, opened.version)
}

fn save(
    state: &WebIdeState,
    token: &str,
    version: u64,
    id: Option<&str>,
    text: &str,
) -> Result<IdeWriteResult, IdeError> {
    state.apply_source(token, "main.st", version, id, text.to_string(), true)
}

fn main_text(project: &Path) -> String {
    std::fs::read_to_string(project.join("main.st")).expect("read main.st")
}

#[test]
fn a_save_sent_again_after_its_answer_was_lost_is_answered_with_the_version_that_it_wrote() {
    let (project, state, token, opened) = opened_project("lost-answer");
    let written = save(&state, &token, opened, Some("save-1"), FIRST).expect("the first save");
    let writes = state.fs_audit(&token, 100).expect("read the audit").len();

    // The browser heard nothing of the first save and sends it again, unchanged: the server answers
    // with the version that the save wrote, and writes nothing.
    let again = save(&state, &token, opened, Some("save-1"), FIRST)
        .expect("the save sent again is answered as written");
    assert_eq!(again.version, written.version);
    assert_eq!(
        state.fs_audit(&token, 100).expect("read the audit").len(),
        writes,
        "the save sent again wrote the file"
    );
    assert_eq!(main_text(&project), FIRST);

    // The tab's next save carries that version and writes the keys typed meanwhile.
    let next = save(&state, &token, again.version, Some("save-2"), TYPED).expect("the next save");
    assert!(next.version > written.version);
    assert_eq!(main_text(&project), TYPED);

    // Sent again now, the first save is refused: the file has changed since its write, and
    // writing it would undo the next save.
    let late = save(&state, &token, opened, Some("save-1"), FIRST)
        .expect_err("the first save sent again after the next one");
    assert_eq!(late.kind(), IdeErrorKind::Conflict);
    assert_eq!(late.current_version(), Some(next.version));
    assert_eq!(main_text(&project), TYPED);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn a_stale_save_is_answered_as_written_only_when_the_files_last_change_was_its_write() {
    let (project, state, token, opened) = opened_project("stale-save-ids");
    let written = save(&state, &token, opened, Some("save-1"), FIRST).expect("the first save");

    // A save without an id, or with another one, is not the save that wrote the file, even with the
    // file's text; the last save's id with other text asks for a text that the file does not hold.
    for (id, text, case) in [
        (None, FIRST, "a save without an id"),
        (Some("save-2"), FIRST, "another save with the file's text"),
        (Some("save-1"), TYPED, "the last save's id with other text"),
    ] {
        let refused = save(&state, &token, opened, id, text).expect_err(case);
        assert_eq!(refused.kind(), IdeErrorKind::Conflict, "{case}");
        assert_eq!(refused.current_version(), Some(written.version), "{case}");
    }
    assert_eq!(main_text(&project), FIRST);

    // The file changes on disk and back: it holds the first save's text again, but its last change
    // was not that save's write.
    write_source(&project, "main.st", TYPED);
    let changed = state
        .open_source(&token, "main.st")
        .expect("open the changed file");
    assert!(changed.version > written.version);
    write_source(&project, "main.st", FIRST);
    let refused = save(&state, &token, opened, Some("save-1"), FIRST)
        .expect_err("the first save sent again after the file changed");
    assert_eq!(refused.kind(), IdeErrorKind::Conflict);
    let current = refused
        .current_version()
        .expect("a conflict names the version");
    assert!(current > changed.version);
    assert_eq!(main_text(&project), FIRST);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn an_io_config_save_sent_again_after_its_answer_was_lost_is_answered_with_its_version() {
    // The browser's text of io.toml hides the stored secrets: the save sent again is compared with
    // the file's text after its secrets are restored, as the save wrote it.
    let project = project_dir("io-lost-answer");
    let original = "[io]\ndriver = \"mqtt\"\n[io.params]\nbroker = \"localhost:1883\"\nusername = \"plant\"\npassword = \"stored-secret\"\ntopic_in = \"before\"\n";
    write_source(&project, "io.toml", original);
    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let snapshot = state
        .open_source(&session.token, "io.toml")
        .expect("open io.toml");
    assert!(snapshot.content.contains("<redacted>"));
    let edited = snapshot.content.replace("before", "after");
    let save = |text: &str| {
        state.apply_source(
            &session.token,
            "io.toml",
            snapshot.version,
            Some("io-save-1"),
            text.to_string(),
            true,
        )
    };
    let written = save(&edited).expect("the first save");
    let stored = std::fs::read_to_string(project.join("io.toml")).expect("read io.toml");
    assert!(stored.contains("password = \"stored-secret\""));
    assert!(stored.contains("topic_in = \"after\""));

    let again = save(&edited).expect("the save sent again is answered as written");
    assert_eq!(again.version, written.version);
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        stored
    );

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn a_save_id_of_no_bytes_or_more_than_64_is_refused_as_invalid_input() {
    let (project, state, token, opened) = opened_project("save-id-bounds");
    let longest = "a".repeat(64);
    let written =
        save(&state, &token, opened, Some(longest.as_str()), FIRST).expect("an id of 64 bytes");
    for id in [String::new(), "a".repeat(65)] {
        let refused = save(&state, &token, written.version, Some(id.as_str()), TYPED)
            .expect_err("an id outside 1 to 64 bytes");
        assert_eq!(
            refused.kind(),
            IdeErrorKind::InvalidInput,
            "an id of {} bytes",
            id.len()
        );
    }
    assert_eq!(main_text(&project), FIRST);

    let _ = std::fs::remove_dir_all(project);
}
