//! The Web IDE's create, rename, move and delete of a project's files and folders check the
//! session, and the Editor role, before they look at or change a file (specification 11, 6.9.7).

use super::*;

/// Specification 11, 6.9.7: a request whose session is unknown or expired is refused before the
/// IDE looks at a project file. With a token that no session holds, creating, renaming (a move is
/// a rename) and deleting a file that exists, one that does not and, on Unix, a symbolic link each
/// answer `unauthorized` (401), and nothing changes on disk. Catches a route that looks at the path
/// first (checklist G517), which answers `conflict` (409) for a create of a file that is there or a
/// rename onto it, `not_found` (404) for a rename or delete of a file that is not, and `forbidden`
/// (403) for a link, and so tells a client without a session which files the project holds; and a
/// rename that makes its destination's folders before it checks the session.
#[test]
fn creating_renaming_and_deleting_without_a_session_learn_nothing_of_the_project_files() {
    let project = project_dir("no-session-entries");
    let main = "PROGRAM Main\nEND_PROGRAM\n";
    write_source(&project, "main.st", main);
    write_source(&project, "other.st", main);
    #[cfg(unix)]
    std::os::unix::fs::symlink(project.join("other.st"), project.join("link.st"))
        .expect("link a source");
    let paths = if cfg!(unix) {
        vec!["main.st", "missing.st", "link.st"]
    } else {
        vec!["main.st", "missing.st"]
    };

    let state = WebIdeState::new(Some(project.clone()));
    let token = "no-such-session";
    for path in paths {
        let creating = state
            .create_entry(token, path, false, Some("x".to_string()), true)
            .expect_err("a request without a session is refused");
        assert_eq!(creating.status_code(), 401, "create {path}");
        let renaming = state
            .rename_entry(token, path, "made/renamed.st", true)
            .expect_err("a request without a session is refused");
        assert_eq!(renaming.status_code(), 401, "rename {path}");
        let renaming_onto = state
            .rename_entry(token, "other.st", path, true)
            .expect_err("a request without a session is refused");
        assert_eq!(renaming_onto.status_code(), 401, "rename onto {path}");
        let deleting = state
            .delete_entry(token, path, true)
            .expect_err("a request without a session is refused");
        assert_eq!(deleting.status_code(), 401, "delete {path}");
    }
    for name in ["main.st", "other.st"] {
        assert_eq!(
            std::fs::read_to_string(project.join(name)).expect("read the source"),
            main,
            "{name} is unchanged"
        );
    }
    assert!(!project.join("missing.st").exists(), "no file is created");
    assert!(!project.join("made").exists(), "no folder is made");

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.9.7: changing the project's files requires an Editor session. A Viewer's
/// rename of a file into folders that do not exist yet is refused with `forbidden` (403), and the
/// folders are not made. Catches a rename that makes its destination's folders before it checks
/// the session's role (checklist G517), which left `made/by/viewer` behind.
#[test]
fn a_viewers_rename_makes_no_folder() {
    let project = project_dir("viewer-rename");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let state = WebIdeState::new(Some(project.clone()));
    let viewer = state
        .create_session(IdeRole::Viewer)
        .expect("create a viewer session");

    let renaming = state
        .rename_entry(&viewer.token, "main.st", "made/by/viewer/main.st", true)
        .expect_err("a Viewer changes no file");
    assert_eq!(renaming.status_code(), 403, "{renaming}");
    assert!(project.join("main.st").is_file(), "the file stays");
    assert!(!project.join("made").exists(), "no folder is made");

    let _ = std::fs::remove_dir_all(project);
}
