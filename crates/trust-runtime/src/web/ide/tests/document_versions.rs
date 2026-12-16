//! A path's versions never repeat while the runtime runs (specification 11, 6.8.1e): a tab that
//! still holds a version of a file that is gone is refused as stale, never taken for a save of the
//! file that is there now. Before checklist G518 a path that the IDE forgot started again at
//! version 1, so that such a tab saved over the new file.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

const OLD: &str = "PROGRAM Main\nEND_PROGRAM\n";
const NEW: &str = "PROGRAM Main\nVAR\n    fresh : INT;\nEND_VAR\nEND_PROGRAM\n";
const STALE: &str = "PROGRAM Main\nVAR\n    stale : INT;\nEND_VAR\nEND_PROGRAM\n";

/// An Editor session's token.
fn editor(state: &WebIdeState) -> String {
    state
        .create_session(IdeRole::Editor)
        .expect("create an editor session")
        .token
}

/// The save of a tab that holds `version` of `path`, which must be refused as a conflict that names
/// `current`; the file still holds `text`.
fn assert_stale_save_refused(
    state: &WebIdeState,
    token: &str,
    project: &Path,
    path: &str,
    version: u64,
    current: u64,
    text: &str,
) {
    let refused = state
        .apply_source(token, path, version, None, STALE.to_string(), true)
        .expect_err("the tab's version is of a file that is gone");
    assert_eq!(
        (refused.status_code(), refused.current_version()),
        (409, Some(current)),
        "{refused}"
    );
    assert_eq!(
        std::fs::read_to_string(project.join(path)).expect("read the file"),
        text,
        "the stale save wrote nothing"
    );
}

/// A tab opens `main.st` (version 1); the file is deleted through the IDE and created again. The
/// new file takes version 2, and the tab's save with version 1 is refused as a conflict that names
/// 2. Catches a path that starts again at 1, where the save wrote over the new file.
#[test]
fn a_file_deleted_and_created_again_takes_a_version_past_the_old_one() {
    let project = project_dir("versions-recreated");
    write_source(&project, "main.st", OLD);
    let state = WebIdeState::new(Some(project.clone()));
    let token = editor(&state);
    assert_eq!(
        state.open_source(&token, "main.st").expect("open").version,
        1
    );

    state.delete_entry(&token, "main.st", true).expect("delete");
    let created = state
        .create_entry(&token, "main.st", false, Some(NEW.to_string()), true)
        .expect("create");
    assert_eq!(created.version, Some(2));
    assert_stale_save_refused(&state, &token, &project, "main.st", 1, 2, NEW);

    let _ = std::fs::remove_dir_all(project);
}

/// A tab opens `main.st` (version 1); the file is deleted outside the IDE, and the analysis, which
/// reads the project again after two seconds, forgets it. The file is then created outside the IDE
/// and opened: it has version 2, and the tab's save with version 1 is refused. Catches the analysis
/// forgetting a path's version, after which the file opened at 1 again.
#[test]
fn a_file_that_the_analysis_forgot_opens_past_its_old_version() {
    let project = project_dir("versions-analysis");
    write_source(&project, "main.st", OLD);
    write_source(&project, "other.st", "PROGRAM Other\nEND_PROGRAM\n");
    let clock = Arc::new(AtomicU64::new(40_000));
    let state = WebIdeState::with_clock(
        Some(project.clone()),
        Arc::new({
            let clock = clock.clone();
            move || clock.load(Ordering::SeqCst)
        }),
    );
    let token = editor(&state);
    assert_eq!(
        state.open_source(&token, "main.st").expect("open").version,
        1
    );
    state
        .diagnostics(&token, "other.st", None)
        .expect("the analysis reads both files");

    std::fs::remove_file(project.join("main.st")).expect("delete outside the IDE");
    clock.fetch_add(ANALYSIS_CACHE_REFRESH_INTERVAL_SECS, Ordering::SeqCst);
    state
        .diagnostics(&token, "other.st", None)
        .expect("the analysis reads the project again");
    std::fs::write(project.join("main.st"), NEW).expect("create outside the IDE");

    assert_eq!(
        state.open_source(&token, "main.st").expect("open").version,
        2
    );
    assert_stale_save_refused(&state, &token, &project, "main.st", 1, 2, NEW);

    let _ = std::fs::remove_dir_all(project);
}

/// A tab opens `main.st` (version 1), which is renamed to `moved.st` (version 2) and created again:
/// the new `main.st` takes version 2 and the tab's save with 1 is refused. Then a tab saves
/// `other.st` (version 2), which is deleted; `spare.st` (version 1) is renamed onto `other.st` and
/// takes version 3, above both its own and every version of `other.st`, so the save with 2 is
/// refused. Catches a rename that leaves the old path's version behind, and one that gives the
/// moved file a version that its new path had (2), so that the stale save wrote over it.
#[test]
fn a_rename_leaves_no_version_to_be_taken_again() {
    let project = project_dir("versions-renamed");
    write_source(&project, "main.st", OLD);
    write_source(&project, "other.st", OLD);
    write_source(&project, "spare.st", NEW);
    let state = WebIdeState::new(Some(project.clone()));
    let token = editor(&state);

    assert_eq!(
        state.open_source(&token, "main.st").expect("open").version,
        1
    );
    state
        .rename_entry(&token, "main.st", "moved.st", true)
        .expect("rename");
    assert_eq!(
        state.open_source(&token, "moved.st").expect("open").version,
        2
    );
    let created = state
        .create_entry(&token, "main.st", false, Some(NEW.to_string()), true)
        .expect("create");
    assert_eq!(created.version, Some(2));
    assert_stale_save_refused(&state, &token, &project, "main.st", 1, 2, NEW);

    assert_eq!(
        state.open_source(&token, "other.st").expect("open").version,
        1
    );
    let saved = state
        .apply_source(
            &token,
            "other.st",
            1,
            None,
            OLD.replace("Main", "Other"),
            true,
        )
        .expect("save");
    assert_eq!(saved.version, 2);
    state
        .delete_entry(&token, "other.st", true)
        .expect("delete");
    assert_eq!(
        state.open_source(&token, "spare.st").expect("open").version,
        1
    );
    state
        .rename_entry(&token, "spare.st", "other.st", true)
        .expect("rename onto the deleted file's path");
    assert_eq!(
        state.open_source(&token, "other.st").expect("open").version,
        3
    );
    assert_stale_save_refused(&state, &token, &project, "other.st", 2, 3, NEW);

    let _ = std::fs::remove_dir_all(project);
}

/// A save `save-1` writes `main.st` (version 2); the file is deleted outside the IDE, whose record
/// stays, and created again through the IDE with the same text. The created file is a new file: it
/// takes version 3, and the save sent again, as a tab sends a save whose answer it lost, is refused
/// as a conflict, since the file's last change was the create (6.8.1e: a resend is answered only
/// when "the file's last change was the write of the save"). Catches a create that keeps the
/// record's version and last save, which answered the resend as written.
#[test]
fn a_save_sent_again_after_its_file_was_created_again_is_a_conflict() {
    let project = project_dir("versions-resend");
    write_source(&project, "main.st", OLD);
    let state = WebIdeState::new(Some(project.clone()));
    let token = editor(&state);
    assert_eq!(
        state.open_source(&token, "main.st").expect("open").version,
        1
    );
    let saved = state
        .apply_source(&token, "main.st", 1, Some("save-1"), NEW.to_string(), true)
        .expect("save");
    assert_eq!(saved.version, 2);

    std::fs::remove_file(project.join("main.st")).expect("delete outside the IDE");
    let created = state
        .create_entry(&token, "main.st", false, Some(NEW.to_string()), true)
        .expect("create");
    assert_eq!(created.version, Some(3));
    let resent = state
        .apply_source(&token, "main.st", 1, Some("save-1"), NEW.to_string(), true)
        .expect_err("the file's last change is the create");
    assert_eq!(
        (resent.status_code(), resent.current_version()),
        (409, Some(3)),
        "{resent}"
    );

    let _ = std::fs::remove_dir_all(project);
}
