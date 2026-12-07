//! Whether a task of the web IDE may start on the saved files (specification 11, "Unified Web IDE
//! task contract"). Each refusal below is the contract's error, worked out by hand for its tabs.

use serde_json::json;

use super::*;

/// `src/Main.st` as saved, 25 bytes.
const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";
/// `src/Main.st` as an open tab shows it, edited after the save.
const EDITED: &str = "PROGRAM Main\nVAR\n    Counter : INT;\nEND_VAR\nEND_PROGRAM\n";
/// `src/Pump.st` as saved, 25 bytes.
const PUMP: &str = "PROGRAM Pump\nEND_PROGRAM\n";
/// `io.toml` as saved, with the password of its MQTT driver.
const IO: &str = "[io]\ndriver = \"mqtt\"\n\n[io.params]\nbroker = \"127.0.0.1:1883\"\n\
                  password = \"secret-value\"\n";
/// `io.toml` as the IDE shows it: each stored secret replaced with `<redacted>` (specification 11
/// §6.9.7).
const IO_SHOWN: &str = "[io]\ndriver = \"mqtt\"\n\n[io.params]\nbroker = \"127.0.0.1:1883\"\n\
                        password = \"<redacted>\"\n";
/// The refusal while only `src/Main.st` holds other text than its file.
const MAIN_REFUSAL: &str = "1 open tab holds changes that are not saved: src/Main.st; the task \
                            runs on the saved files, so save or undo them first";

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
    assert!(state.require_saved_tabs(&root, &[]).is_ok());
    assert!(state
        .require_saved_tabs(&root, &tabs(&[("src/Main.st", MAIN)]))
        .is_ok());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_tab_whose_text_is_not_its_files_text_refuses_the_task_naming_the_file() {
    // A save that failed left the edit in the tab only: the build would compile the older file.
    // Wrong behaviour: the build starts on the saved file, older than the tab shows.
    let (root, state) = project("edited", &[("src/Main.st", MAIN)]);
    let refusal = state
        .require_saved_tabs(&root, &tabs(&[("src/Main.st", EDITED)]))
        .expect_err("the tab's edit is not saved");
    assert_eq!(refusal.status_code(), 409);
    assert_eq!(refusal.to_string(), MAIN_REFUSAL);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn every_tab_that_differs_is_named_once_sorted_and_a_file_that_does_not_exist_differs() {
    // `src/Pump.st` edited into text of its own length (both 25 bytes) and sent a second time as
    // `./src/Pump.st`, `src/New.st` never saved and `src/Main.st` as saved: the two files that
    // differ, each once by its path in the project, sorted, and not the third. Wrong behaviour:
    // naming the first tab alone, in the tabs' order, a file twice or by the request's spelling,
    // comparing lengths only, or passing a tab whose file does not exist, which the task would not
    // compile at all.
    let (root, state) = project("several", &[("src/Main.st", MAIN), ("src/Pump.st", PUMP)]);
    let refusal = state
        .require_saved_tabs(
            &root,
            &tabs(&[
                ("src/Pump.st", MAIN),
                ("src/Main.st", MAIN),
                ("src/New.st", PUMP),
                ("./src/Pump.st", MAIN),
            ]),
        )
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
fn the_tabs_are_compared_with_the_files_of_the_tasks_project() {
    // The route takes its task's project when the request comes, and another session may open
    // another folder before the tabs are compared: they are compared with the task's project.
    // Wrong behaviour: comparing them with the project active at that moment, here the first.
    let (active, state) = project("active", &[("src/Main.st", MAIN)]);
    let (task, _) = project("task", &[("src/Main.st", EDITED)]);
    assert!(state
        .require_saved_tabs(&task, &tabs(&[("src/Main.st", EDITED)]))
        .is_ok());
    let refusal = state
        .require_saved_tabs(&active, &tabs(&[("src/Main.st", EDITED)]))
        .expect_err("the first project's file holds other text");
    assert_eq!(refusal.to_string(), MAIN_REFUSAL);
    let _ = std::fs::remove_dir_all(active);
    let _ = std::fs::remove_dir_all(task);
}

#[test]
fn an_unsaved_text_longer_than_a_file_may_be_is_refused_as_too_large() {
    // As the sync status refuses it: 413 for a text one byte over the IDE's file limit, before any
    // file is read; a text of the limit's length is compared, and differs. Wrong behaviour:
    // comparing a text that no save could write, or refusing one that a save could.
    let (root, state) = project("large", &[("src/Main.st", MAIN)]);
    let longest = "x".repeat(state.limits.max_file_bytes);
    let refusal = state
        .require_saved_tabs(&root, &tabs(&[("src/Main.st", longest.as_str())]))
        .expect_err("the text is not the file's");
    assert_eq!(refusal.status_code(), 409);
    assert_eq!(refusal.to_string(), MAIN_REFUSAL);
    let text = "x".repeat(state.limits.max_file_bytes + 1);
    let refusal = state
        .require_saved_tabs(&root, &tabs(&[("src/Main.st", text.as_str())]))
        .expect_err("the text is over the limit");
    assert_eq!(refusal.status_code(), 413);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn io_toml_is_compared_as_the_ide_shows_it_and_never_with_its_secrets() {
    // The IDE shows `io.toml` with each stored secret replaced, so its tab holds that text, which
    // does not stop the task. A tab that holds the stored secret itself, or a wrong guess of it, is
    // refused alike, so that a request cannot test a guess. Wrong behaviour: comparing the tab with
    // the stored text, which refuses every tab of an `io.toml` that holds a secret and starts the
    // task when a guess of the secret is right.
    let (root, state) = project("io", &[("io.toml", IO)]);
    let session = state
        .create_session(IdeRole::Editor)
        .expect("an editor session");
    let shown = state
        .open_source(&session.token, "io.toml")
        .expect("the IDE opens io.toml");
    assert_eq!(shown.content, IO_SHOWN);
    assert!(state
        .require_saved_tabs(&root, &tabs(&[("io.toml", IO_SHOWN)]))
        .is_ok());
    let wrong = IO.replace("secret-value", "secret-guess");
    for text in [IO, wrong.as_str()] {
        let refusal = state
            .require_saved_tabs(&root, &tabs(&[("io.toml", text)]))
            .expect_err("the IDE shows no secret");
        assert_eq!(
            refusal.to_string(),
            "1 open tab holds changes that are not saved: io.toml; the task runs on the saved \
             files, so save or undo them first"
        );
    }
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
        .require_saved_tabs(&root, &tabs(&[("../outside.st", MAIN)]))
        .expect_err("the path leaves the project");
    assert_eq!(refusal.status_code(), 403);
    assert_eq!(refusal.to_string(), opening.to_string());
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_refused_as_opening_it_is() {
    // A link in the project to a file outside it, and a folder link to a folder outside it, each
    // to a file of the tab's text: the IDE opens neither, and each is refused with the error that
    // opening it gives, 403. Wrong behaviour: comparing the tab with a file outside the project
    // through the link, which tells whether a guess of that file's text is right.
    let (root, state) = project("links", &[("src/Main.st", MAIN)]);
    let outside = trust_test_support::unique_temp_path("trust-runtime-web-ide-task-outside");
    std::fs::create_dir_all(&outside).expect("create the outside folder");
    std::fs::write(outside.join("Other.st"), MAIN).expect("write the outside file");
    std::os::unix::fs::symlink(outside.join("Other.st"), root.join("src/Link.st"))
        .expect("link the file");
    std::os::unix::fs::symlink(&outside, root.join("lib")).expect("link the folder");
    let session = state
        .create_session(IdeRole::Editor)
        .expect("an editor session");
    for path in ["src/Link.st", "lib/Other.st"] {
        let opening = state
            .open_source(&session.token, path)
            .expect_err("the IDE opens no file outside the project");
        let refusal = state
            .require_saved_tabs(&root, &tabs(&[(path, MAIN)]))
            .expect_err("the file lies outside the project");
        assert_eq!(refusal.status_code(), 403, "{path}");
        assert_eq!(refusal.to_string(), opening.to_string(), "{path}");
    }
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(outside);
}

#[test]
fn only_a_regular_file_of_the_texts_length_is_read() {
    // The server reads a tab's file only when it is a regular file whose size is the length of the
    // tab's text (a named pipe: the next test). `src/Main.st` holds 25 bytes: it is read for
    // `PUMP`, 25 bytes of other text, and not for a 1-byte text. Wrong behaviour: reading a file of
    // another size, here as much as the IDE's file limit for each 1-byte text that a request sends.
    let (root, _state) = project("size", &[("src/Main.st", MAIN)]);
    let metadata = std::fs::metadata(root.join("src/Main.st")).expect("the file's metadata");
    assert!(worth_reading(&metadata, PUMP));
    assert!(!worth_reading(&metadata, "x"));
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn a_tab_whose_file_is_a_named_pipe_is_answered_without_reading_it() {
    // A named pipe shows a read, which waits for a writer. Its size is 0: the empty text has that
    // length, so only the pipe's kind keeps it unread, and the text "x" has another. Each tab
    // differs without a read. Wrong behaviour: reading a file that is not a regular file, or each
    // tab's file whole, which here waits for a writer that never comes.
    let (root, state) = project("pipe", &[("src/Main.st", MAIN)]);
    let pipe = root.join("src/Pipe.st");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo makes the pipe");
    let state = std::sync::Arc::new(state);
    for text in ["", "x"] {
        let (answered, answer) = std::sync::mpsc::channel();
        let (state, root) = (std::sync::Arc::clone(&state), root.clone());
        std::thread::spawn(move || {
            let result = state
                .require_saved_tabs(&root, &tabs(&[("src/Pipe.st", text)]))
                .map_err(|error| error.to_string());
            let _ = answered.send(result);
        });
        let Ok(result) = answer.recv_timeout(std::time::Duration::from_secs(10)) else {
            // The check waits in the pipe's read: a writer that comes and goes lets its thread end.
            drop(std::fs::OpenOptions::new().write(true).open(&pipe));
            panic!("the check read the pipe for the text {text:?}");
        };
        assert_eq!(
            result,
            Err(
                "1 open tab holds changes that are not saved: src/Pipe.st; the task runs on the \
                 saved files, so save or undo them first"
                    .to_string()
            ),
            "{text:?}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}
