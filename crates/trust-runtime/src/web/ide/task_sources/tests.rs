//! Whether a task of the web IDE may start on the saved files (specification 11, "Unified Web IDE
//! task contract"). Each refusal below is the contract's error, worked out by hand for its tabs.

use serde_json::json;

use super::*;

/// `src/Main.st` as saved, 25 bytes.
const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";
/// `src/Main.st` as an open tab shows it, edited after the save.
const EDITED: &str = "PROGRAM Main\nVAR\n    Counter : INT;\nEND_VAR\nEND_PROGRAM\n";
/// `src/Pump.st` as saved.
const PUMP: &str = "PROGRAM Pump\nEND_PROGRAM\n";

/// The folder of a project holding `files`, each a path under the folder and its text, and the
/// IDE's state with that project active.
fn project(name: &str, files: &[(&str, &str)]) -> (PathBuf, WebIdeState) {
    let root = trust_test_support::unique_temp_path(&format!("trust-runtime-web-ide-task-{name}"));
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("a file in a folder"))
            .expect("create the folder");
        std::fs::write(path, text).expect("write the file");
    }
    let state = WebIdeState::new(Some(root.clone()));
    (root, state)
}

/// The tabs of a request, each a path and the text that the tab shows.
fn tabs(tabs: &[(&str, &str)]) -> Vec<UnsavedTab> {
    let tabs: Vec<_> = tabs
        .iter()
        .map(|(path, content)| json!({"path": path, "content": content}))
        .collect();
    serde_json::from_value(json!({ "unsaved": tabs }))
        .map(|request: IdeTaskRequest| request.unsaved)
        .expect("a task request")
}

#[test]
fn a_tab_whose_text_is_its_files_text_does_not_stop_the_task() {
    // The task runs on the saved files, so a tab that still counts as unsaved but whose text the
    // file holds (another session saved the same text) changes nothing. Wrong behaviour: refusing
    // every unsaved tab, which no save of another session could clear.
    let (root, state) = project("same", &[("src/Main.st", MAIN)]);
    assert!(state.require_saved_tabs(&[]).is_ok());
    assert!(state
        .require_saved_tabs(&tabs(&[("src/Main.st", MAIN)]))
        .is_ok());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_tab_whose_text_is_not_its_files_text_refuses_the_task_naming_the_file() {
    // A save that failed left the edit in the tab only: the build would compile the older file.
    // Wrong behaviour: the build starts on the saved file, older than the tab shows.
    let (root, state) = project("edited", &[("src/Main.st", MAIN)]);
    let refusal = state
        .require_saved_tabs(&tabs(&[("src/Main.st", EDITED)]))
        .expect_err("the tab's edit is not saved");
    assert_eq!(refusal.status_code(), 409);
    assert_eq!(
        refusal.to_string(),
        "1 open tab holds changes that are not saved: src/Main.st; the task runs on the saved \
         files, so save or undo them first"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn every_tab_that_differs_is_named_sorted_and_a_file_that_does_not_exist_differs() {
    // `src/Pump.st` edited into text of its own length (both 25 bytes), `src/New.st` never saved
    // and `src/Main.st` as saved: the two that differ, sorted, and not the third. Wrong behaviour:
    // naming the first tab alone, in the tabs' order, comparing lengths only, or passing a tab
    // whose file does not exist, which the task would not compile at all.
    let (root, state) = project("several", &[("src/Main.st", MAIN), ("src/Pump.st", PUMP)]);
    let refusal = state
        .require_saved_tabs(&tabs(&[
            ("src/Pump.st", MAIN),
            ("src/Main.st", MAIN),
            ("src/New.st", PUMP),
        ]))
        .expect_err("two tabs are not saved");
    assert_eq!(refusal.status_code(), 409);
    assert_eq!(
        refusal.to_string(),
        "2 open tabs hold changes that are not saved: src/New.st, src/Pump.st; the task runs on \
         the saved files, so save or undo them first"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_unsaved_text_longer_than_a_file_may_be_is_refused_as_too_large() {
    // As the sync status refuses it: 413 for a text one byte over the IDE's file limit, before any
    // file is read. Wrong behaviour: comparing a text that no save could write.
    let (root, state) = project("large", &[("src/Main.st", MAIN)]);
    let text = "x".repeat(state.limits.max_file_bytes + 1);
    let refusal = state
        .require_saved_tabs(&tabs(&[("src/Main.st", text.as_str())]))
        .expect_err("the text is over the limit");
    assert_eq!(refusal.status_code(), 413);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_path_that_the_ide_would_not_open_is_refused_as_opening_it_is() {
    // A path that leaves the project is refused with the error that opening it gives, 403. Wrong
    // behaviour: reading a file outside the project to compare it.
    let (root, state) = project("outside", &[("src/Main.st", MAIN)]);
    let session = state
        .create_session(IdeRole::Editor)
        .expect("an editor session");
    let opening = state
        .open_source(&session.token, "../outside.st")
        .expect_err("the IDE opens no file outside the project");
    let refusal = state
        .require_saved_tabs(&tabs(&[("../outside.st", MAIN)]))
        .expect_err("the path leaves the project");
    assert_eq!(refusal.status_code(), 403);
    assert_eq!(refusal.to_string(), opening.to_string());
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_tab_whose_file_has_another_size_is_answered_without_reading_the_file() {
    // The server reads a tab's file only when the file's size is the length of the tab's text, so
    // a request reads no more of the project's files than the texts that it sends. A named pipe
    // shows a read, which waits for a writer: its size is 0 and the tab's text 1 byte, so the tab
    // differs without one. Wrong behaviour: reading each tab's file whole to compare it, which
    // here waits for a writer that never comes.
    let (root, state) = project("pipe", &[("src/Main.st", MAIN)]);
    let pipe = root.join("src/Pipe.st");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo makes the pipe");
    let (answered, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = state
            .require_saved_tabs(&tabs(&[("src/Pipe.st", "x")]))
            .map_err(|error| error.to_string());
        let _ = answered.send(result);
    });
    let Ok(result) = answer.recv_timeout(std::time::Duration::from_secs(10)) else {
        // The check waits in the pipe's read: a writer that comes and goes lets its thread end.
        drop(std::fs::OpenOptions::new().write(true).open(&pipe));
        panic!("the check read the pipe, whose size is not the length of the tab's text");
    };
    assert_eq!(
        result,
        Err(
            "1 open tab holds changes that are not saved: src/Pipe.st; the task runs on the \
             saved files, so save or undo them first"
                .to_string()
        )
    );
    let _ = std::fs::remove_dir_all(root);
}
