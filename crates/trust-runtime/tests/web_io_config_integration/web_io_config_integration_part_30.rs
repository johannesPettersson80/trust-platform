//! Specification 11, §6.9.7 (checklist G489): the routes that read the project's sources and
//! configuration outside the Web IDE's own file routes read a project file by the IDE's rules of
//! section 6.8.1e. They read a regular file of at most 262,144 bytes and never wait in the read of
//! a named pipe. They follow no symbolic link, and a save never goes through a folder link out of
//! the project. A refusal names the file and the reason.

#[cfg(unix)]
use super::config_ui_io_saves_name_the_revision::{empty_text_revision, revision_of};
use super::web_io_config_integration_part_21::{create_runtime_project, io_toml, runtime_toml};
use super::web_io_config_integration_part_27::{post, JSON};
use super::*;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::sync::mpsc;

/// The IDE's file limit (specification 11, 6.8.1e and 6.9.7).
const LIMIT: usize = 262_144;
/// The program that a source write would save.
#[cfg(unix)]
const CHANGED_SOURCE: &str = "PROGRAM Main\nVAR\n  x : INT := 42;\nEND_VAR\nEND_PROGRAM\n";

/// A workspace with the runtime `runtime-a`, served by the standalone IDE, and the IDE's address.
fn served_workspace(name: &str) -> (PathBuf, String) {
    let workspace = make_project(name);
    create_runtime_project(
        &workspace,
        "runtime-a",
        runtime_toml("runtime-a", "cell-a-edge-ipc", "").as_str(),
        io_toml("mqtt", r#"{ broker = "10.24.10.50:1883" }"#).as_str(),
    );
    let state = control_state_named(source_fixture(), "runtime-a");
    let base = start_test_server_config_ui(state, workspace.clone());
    (workspace, base)
}

/// The status and body of `GET <route>`.
fn get(base: &str, route: &str) -> (u16, String) {
    let mut response = ureq::get(&format!("{base}{route}"))
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .unwrap_or_else(|error| panic!("GET {route}: {error}"));
    let status = response.status().as_u16();
    (
        status,
        response.body_mut().read_to_string().unwrap_or_default(),
    )
}

/// The status and JSON answer of `GET <route>`; an answer that is not JSON is `Value::Null`.
fn get_json(base: &str, route: &str) -> (u16, Value) {
    let (status, body) = get(base, route);
    (status, serde_json::from_str(&body).unwrap_or(Value::Null))
}

/// The status and body of `POST <route>` with the JSON `body`.
#[cfg(unix)]
fn post_raw(base: &str, route: &str, body: &Value) -> (u16, String) {
    let mut response = ureq::post(&format!("{base}{route}"))
        .config()
        .http_status_as_error(false)
        .build()
        .header(JSON.0, JSON.1)
        .send(body.to_string())
        .unwrap_or_else(|error| panic!("POST {route}: {error}"));
    let status = response.status().as_u16();
    (
        status,
        response.body_mut().read_to_string().unwrap_or_default(),
    )
}

/// Makes a named pipe at `path`, in place of what is there.
#[cfg(unix)]
fn make_pipe(path: &Path) {
    let _ = std::fs::remove_file(path);
    let made = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo makes {}", path.display());
}

/// Records in `failures` an answer of a route `name` that never came, as `None`, or that is not
/// `status` with a body that contains `reason`.
#[cfg(unix)]
fn check(
    failures: &mut Vec<String>,
    name: &str,
    answered: Option<(u16, String)>,
    status: u16,
    reason: &str,
) {
    match answered {
        None => failures.push(format!("{name}: waited in the pipe")),
        Some((got, body)) if got != status || !body.contains(reason) => {
            failures.push(format!("{name}: {got} {body}"));
        }
        Some(_) => {}
    }
}

/// The answer of `request`, or `None` when it takes longer than 10 seconds, as a request that waits
/// in the read of a named pipe does. Then a writer opens each of `pipes` and goes, which lets such
/// a request end.
#[cfg(unix)]
fn answer_within<T: Send + 'static>(
    pipes: &[PathBuf],
    request: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (answered, answer) = mpsc::channel();
    thread::spawn(move || {
        let _ = answered.send(request());
    });
    let result = answer.recv_timeout(Duration::from_secs(10)).ok();
    if result.is_none() {
        for pipe in pipes.iter().cloned() {
            thread::spawn(move || drop(std::fs::OpenOptions::new().write(true).open(pipe)));
        }
    }
    result
}

#[cfg(unix)]
#[test]
fn every_project_file_route_answers_at_once_when_its_file_is_a_named_pipe() {
    // Specification 11, §6.9.7: such a route "checks the file before it opens it ... so that no
    // request waits in the read of a named pipe or a device", its refusal names the file and
    // `is not a regular file`, and a write "to a file that a read refuses changes nothing". The
    // runtime's server reads `src/pipe.st`, `runtime.toml` and `io.toml`, here named pipes, and
    // writes `io.toml`; the standalone IDE reads and writes runtime-a's `src/pipe.st` and
    // `io.toml`. `GET /api/setup/defaults` answers the defaults, as for a file that does not
    // parse: no resource of the project's, so a cycle of 100 ms and a setup to do. Wrong
    // behaviour: a read or write that opens the pipe and waits for the other end, as most of these
    // routes did before G489, or a read that takes the pipe for a missing file, as the reads of the
    // I/O configuration did, which answered the defaults or an empty text.
    let project = make_project("g489-pipes-runtime");
    for file in ["src/pipe.st", "runtime.toml", "io.toml"] {
        make_pipe(&project.join(file));
    }
    let runtime_base = start_test_server(control_state(source_fixture()), project.clone());
    let (workspace, config_base) = served_workspace("g489-pipes-workspace");
    let runtime_a = workspace.join("runtime-a");
    for file in ["src/pipe.st", "io.toml"] {
        make_pipe(&runtime_a.join(file));
    }
    let pipes = vec![
        project.join("src/pipe.st"),
        project.join("runtime.toml"),
        project.join("io.toml"),
        runtime_a.join("src/pipe.st"),
        runtime_a.join("io.toml"),
    ];

    let mut failures = Vec::new();
    let base = runtime_base.clone();
    let answered = answer_within(&pipes, move || get(&base, "/api/source?file=pipe.st"));
    check(
        &mut failures,
        "GET /api/source",
        answered,
        404,
        "pipe.st is not a regular file",
    );
    let base = runtime_base.clone();
    let answered = answer_within(&pipes, move || get(&base, "/api/io/config"));
    check(
        &mut failures,
        "GET /api/io/config",
        answered,
        200,
        "io.toml is not a regular file",
    );
    let base = runtime_base.clone();
    let answered = answer_within(&pipes, move || {
        post_raw(
            &base,
            "/api/io/config",
            &json!({ "driver": "loopback", "params": {} }),
        )
    });
    // A refused save is refused as invalid (400), as every I/O configuration route answers it
    // (specification 11, I/O configuration routes).
    check(
        &mut failures,
        "POST /api/io/config",
        answered,
        400,
        "io.toml is not a regular file",
    );
    let base = runtime_base.clone();
    let defaults = answer_within(&pipes, move || get_json(&base, "/api/setup/defaults"));
    match defaults {
        None => failures.push("GET /api/setup/defaults: waited in the pipe".to_string()),
        Some((status, answer)) => {
            if (status, &answer["cycle_ms"], &answer["needs_setup"])
                != (200, &json!(100), &json!(true))
            {
                failures.push(format!("GET /api/setup/defaults: {status} {answer}"));
            }
        }
    }

    let base = config_base.clone();
    let answered = answer_within(&pipes, move || {
        get(
            &base,
            "/api/config-ui/st/file?runtime_id=runtime-a&path=pipe.st",
        )
    });
    check(
        &mut failures,
        "GET /api/config-ui/st/file",
        answered,
        400,
        "pipe.st is not a regular file",
    );
    let base = config_base.clone();
    let answered = answer_within(&pipes, move || {
        get(&base, "/api/config-ui/io/config?runtime_id=runtime-a")
    });
    check(
        &mut failures,
        "GET /api/config-ui/io/config",
        answered,
        400,
        "io.toml is not a regular file",
    );
    let base = config_base.clone();
    let answered = answer_within(&pipes, move || get(&base, "/api/config-ui/project/state"));
    check(
        &mut failures,
        "GET /api/config-ui/project/state",
        answered,
        400,
        "io.toml is not a regular file",
    );
    for route in [
        "/api/io/config",
        "/api/runtime-cloud/io/config?target=runtime-a",
    ] {
        let base = config_base.clone();
        let answered = answer_within(&pipes, move || get(&base, route));
        check(
            &mut failures,
            &format!("GET {route} of the standalone IDE"),
            answered,
            400,
            "io.toml is not a regular file",
        );
    }
    for (route, body, reason) in [
        (
            "/api/config-ui/st/file",
            json!({ "runtime_id": "runtime-a", "path": "pipe.st", "text": CHANGED_SOURCE }),
            "pipe.st is not a regular file",
        ),
        (
            "/api/config-ui/st/validate",
            json!({ "runtime_id": "runtime-a", "path": "pipe.st" }),
            "pipe.st is not a regular file",
        ),
        (
            "/api/config-ui/io/config",
            json!({
                "runtime_id": "runtime-a",
                "text": io_toml("loopback", "{}"),
                "expected_revision": empty_text_revision(),
            }),
            "io.toml is not a regular file",
        ),
        (
            "/api/config-ui/io/edit",
            json!({
                "runtime_id": "runtime-a",
                "expected_revision": empty_text_revision(),
                "edit": { "set": { "driver": 0, "name": "loopback", "params": { "note": "line A" } } },
            }),
            "io.toml is not a regular file",
        ),
    ] {
        let base = config_base.clone();
        let answered = answer_within(&pipes, move || {
            let (status, answer) = post(&base, route, &[JSON], &body);
            (status, answer.to_string())
        });
        check(
            &mut failures,
            &format!("POST {route}"),
            answered,
            400,
            reason,
        );
    }

    let _ = std::fs::remove_dir_all(&project);
    let _ = std::fs::remove_dir_all(&workspace);
    assert!(failures.is_empty(), "{failures:#?}");
}

#[cfg(unix)]
#[test]
fn a_source_save_through_a_folder_link_writes_nothing_outside_the_project() {
    // Specification 11, §6.9.7: the routes refuse "a file whose closest existing folder lies
    // outside the project, as through a folder link", and "a source write creates missing folders
    // only inside the project". runtime-a's `src/linked` leads to the `src` folder of another
    // project, outside the workspace, which holds a `main.st`. Wrong behaviour: the save that
    // overwrote that `main.st`, and created `new` beside it, because the path's text stays under
    // `src` (before G489).
    let (workspace, base) = served_workspace("g489-folder-link");
    let outside = make_project("g489-folder-link-outside");
    std::os::unix::fs::symlink(outside.join("src"), workspace.join("runtime-a/src/linked"))
        .expect("link a folder of src outside the project");
    let mut answers = Vec::new();
    for path in ["linked/main.st", "linked/new/main.st"] {
        answers.push(post(
            &base,
            "/api/config-ui/st/file",
            &[JSON],
            &json!({ "runtime_id": "runtime-a", "path": path, "text": CHANGED_SOURCE }),
        ));
    }
    let outside_main = std::fs::read_to_string(outside.join("src/main.st")).ok();
    let wrote_outside = outside.join("src/new").exists();
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&outside);
    for ((status, answer), path) in answers.iter().zip(["linked/main.st", "linked/new/main.st"]) {
        assert_eq!(
            (*status, answer["error_code"].as_str()),
            (400, Some("st_write_failed")),
            "{path}: {answer}"
        );
        let message = answer["message"].as_str().unwrap_or_default();
        assert!(
            message.contains(&format!("{path} lies outside the project")),
            "{path}: {message}"
        );
    }
    assert!(!wrote_outside, "the save wrote outside the project");
    assert_eq!(
        outside_main.as_deref(),
        Some("PROGRAM Main\nVAR\nx : INT := 0;\nEND_VAR\nEND_PROGRAM\n"),
        "the outside folder's file stays as it was"
    );
}

#[cfg(unix)]
#[test]
fn a_source_route_reads_and_writes_only_in_src() {
    // Specification 11, §6.9.7: "a source must also lie in `src`, so a folder link under `src`
    // that leads elsewhere in the project is refused too". runtime-a's `src/up` leads to the
    // runtime's own folder, which holds `runtime.toml`. Wrong behaviour: a source route that
    // checks only that the path stays in the project, which serves `runtime.toml`, the deploy keys
    // and the endpoint file as sources, and saves a source beside them.
    let (workspace, base) = served_workspace("g489-up-link");
    let runtime_a = workspace.join("runtime-a");
    std::os::unix::fs::symlink("..", runtime_a.join("src/up")).expect("link src/up");
    let runtime_base = start_test_server(control_state(source_fixture()), runtime_a.clone());
    let (source_status, source_body) = get(&runtime_base, "/api/source?file=up/runtime.toml");
    let (read_status, read) = get_json(
        &base,
        "/api/config-ui/st/file?runtime_id=runtime-a&path=up/runtime.toml",
    );
    let (save_status, save) = post(
        &base,
        "/api/config-ui/st/file",
        &[JSON],
        &json!({ "runtime_id": "runtime-a", "path": "up/beside.st", "text": CHANGED_SOURCE }),
    );
    let saved_beside = runtime_a.join("beside.st").exists();
    let _ = std::fs::remove_dir_all(&workspace);

    assert_eq!(source_status, 404, "{source_body}");
    assert!(
        source_body.contains("up/runtime.toml lies outside src")
            && !source_body.contains("cell-a-edge-ipc"),
        "{source_body}"
    );
    assert_eq!(
        (read_status, read["error_code"].as_str()),
        (400, Some("st_read_failed")),
        "{read}"
    );
    assert!(
        read["message"]
            .as_str()
            .is_some_and(|message| message.contains("up/runtime.toml lies outside src")),
        "{read}"
    );
    assert_eq!(
        (save_status, save["error_code"].as_str()),
        (400, Some("st_write_failed")),
        "{save}"
    );
    assert!(
        save["message"]
            .as_str()
            .is_some_and(|message| message.contains("up/beside.st lies outside src")),
        "{save}"
    );
    assert!(!saved_beside, "the save wrote beside runtime.toml");
}

#[cfg(unix)]
#[test]
fn the_project_file_routes_refuse_a_file_that_is_a_symbolic_link() {
    // Specification 11, §6.9.7: the routes refuse "a file that is a symbolic link", and the
    // refusal names it: `<file> is a symbolic link`. runtime-a's `io.toml` leads to a file outside
    // the project, whose broker and password a read through the link would serve, and a save
    // would copy into the project; a second workspace's `runtime.toml` leads outside as well; the
    // runtime's `src/alias.st` leads to its `main.st`, and its `io.toml` to the outside file too.
    // Wrong behaviour: following the links, which the I/O and runtime configuration routes did,
    // the runtime's I/O save writing the outside file, and the source route following a link that
    // stays in `src` (before G489).
    let outside = make_project("g489-links-outside");
    let outside_io = io_toml(
        "mqtt",
        r#"{ broker = "10.99.0.7:1883", password = "outside-secret" }"#,
    );
    std::fs::write(outside.join("io.toml"), &outside_io).expect("write the outside io.toml");
    std::fs::write(
        outside.join("runtime.toml"),
        runtime_toml("runtime-a", "cell-a-edge-ipc", ""),
    )
    .expect("write the outside runtime.toml");

    let (workspace, base) = served_workspace("g489-io-link");
    let io_path = workspace.join("runtime-a/io.toml");
    std::fs::remove_file(&io_path).expect("remove io.toml");
    std::os::unix::fs::symlink(outside.join("io.toml"), &io_path).expect("link io.toml");
    let (read_status, read_answer) =
        get_json(&base, "/api/config-ui/io/config?runtime_id=runtime-a");
    let (save_status, save_answer) = post(
        &base,
        "/api/config-ui/io/config",
        &[JSON],
        &json!({
            "runtime_id": "runtime-a",
            "text": io_toml("loopback", "{}"),
            "expected_revision": empty_text_revision(),
        }),
    );
    // An edit of a module's field takes the same rules (checklist G524), at the linked file's own
    // revision, at which an edit that followed the link would write the outside file.
    let (edit_status, edit_answer) = post(
        &base,
        "/api/config-ui/io/edit",
        &[JSON],
        &json!({
            "runtime_id": "runtime-a",
            "expected_revision": revision_of(&outside_io),
            "edit": { "set": { "driver": 0, "name": "mqtt", "params": { "keep_alive_s": 10 } } },
        }),
    );
    let io_still_linked =
        std::fs::symlink_metadata(&io_path).is_ok_and(|metadata| metadata.file_type().is_symlink());

    let linked_workspace = make_project("g489-runtime-link");
    create_runtime_project(
        &linked_workspace,
        "runtime-a",
        "placeholder",
        io_toml("mqtt", r#"{ broker = "10.24.10.50:1883" }"#).as_str(),
    );
    let runtime_path = linked_workspace.join("runtime-a/runtime.toml");
    std::fs::remove_file(&runtime_path).expect("remove runtime.toml");
    std::os::unix::fs::symlink(outside.join("runtime.toml"), &runtime_path)
        .expect("link runtime.toml");
    let linked_base = start_test_server_config_ui(
        control_state_named(source_fixture(), "runtime-a"),
        linked_workspace.clone(),
    );
    let (runtime_status, runtime_answer) = get_json(
        &linked_base,
        "/api/config-ui/runtime/config?runtime_id=runtime-a",
    );
    let (listing_status, listing_answer) =
        get_json(&linked_base, "/api/config-ui/st/files?runtime_id=runtime-a");

    let project = make_project("g489-source-link");
    std::os::unix::fs::symlink("main.st", project.join("src/alias.st")).expect("link alias.st");
    std::os::unix::fs::symlink(outside.join("io.toml"), project.join("io.toml"))
        .expect("link the runtime's io.toml");
    let runtime_base = start_test_server(control_state(source_fixture()), project.clone());
    let (source_status, source_body) = get(&runtime_base, "/api/source?file=alias.st");
    let (runtime_io_status, runtime_io_body) = get(&runtime_base, "/api/io/config");
    let (runtime_save_status, runtime_save_body) = post_raw(
        &runtime_base,
        "/api/io/config",
        &json!({ "driver": "loopback", "params": {} }),
    );
    let runtime_io_still_linked = std::fs::symlink_metadata(project.join("io.toml"))
        .is_ok_and(|metadata| metadata.file_type().is_symlink());

    let outside_after = std::fs::read_to_string(outside.join("io.toml")).unwrap_or_default();
    for folder in [&outside, &workspace, &linked_workspace, &project] {
        let _ = std::fs::remove_dir_all(folder);
    }
    assert_eq!(
        (read_status, read_answer["error_code"].as_str()),
        (400, Some("io_read_failed")),
        "{read_answer}"
    );
    assert!(
        read_answer["message"]
            .as_str()
            .is_some_and(|message| message.contains("io.toml is a symbolic link")),
        "{read_answer}"
    );
    assert!(
        !read_answer.to_string().contains("10.99.0.7"),
        "the read served the linked file: {read_answer}"
    );
    assert_eq!(
        (save_status, save_answer["error_code"].as_str()),
        (400, Some("io_write_failed")),
        "{save_answer}"
    );
    assert!(
        save_answer["message"]
            .as_str()
            .is_some_and(|message| message.contains("io.toml is a symbolic link")),
        "{save_answer}"
    );
    assert_eq!(
        (edit_status, edit_answer["error_code"].as_str()),
        (400, Some("io_write_failed")),
        "{edit_answer}"
    );
    assert!(
        edit_answer["message"]
            .as_str()
            .is_some_and(|message| message.contains("io.toml is a symbolic link")),
        "{edit_answer}"
    );
    assert!(io_still_linked, "the save replaced the link with a file");
    assert_eq!(outside_after, outside_io, "the linked file stays as it was");
    assert_eq!(
        (runtime_status, runtime_answer["error_code"].as_str()),
        (400, Some("runtime_read_failed")),
        "{runtime_answer}"
    );
    assert!(
        runtime_answer["message"]
            .as_str()
            .is_some_and(|message| message.contains("runtime.toml is a symbolic link")),
        "{runtime_answer}"
    );
    assert_eq!(
        (listing_status, listing_answer["error_code"].as_str()),
        (400, Some("st_list_failed")),
        "{listing_answer}"
    );
    assert!(
        listing_answer["message"]
            .as_str()
            .is_some_and(|message| message.contains("runtime.toml is a symbolic link")),
        "the workspace's runtime.toml is read by the rules for every route: {listing_answer}"
    );
    assert_eq!(source_status, 404, "{source_body}");
    assert!(
        source_body.contains("alias.st is a symbolic link"),
        "{source_body}"
    );
    assert_eq!(runtime_io_status, 200, "{runtime_io_body}");
    assert!(
        runtime_io_body.contains("io.toml is a symbolic link")
            && !runtime_io_body.contains("10.99.0.7"),
        "the runtime's I/O read refuses the link and serves nothing of its file: {runtime_io_body}"
    );
    // A refused save is refused as invalid (400) (specification 11, I/O configuration routes).
    assert_eq!(runtime_save_status, 400, "{runtime_save_body}");
    assert!(
        runtime_save_body.contains("io.toml is a symbolic link"),
        "{runtime_save_body}"
    );
    assert!(
        runtime_io_still_linked,
        "the runtime's I/O save replaced the link"
    );
}

#[test]
fn a_project_file_over_the_limit_is_refused_and_one_at_the_limit_is_read() {
    // Specification 11, §6.9.7: a route reads "a regular file of at most 262,144 bytes"; a larger
    // one is refused with `<file> exceeds the file limit (<size> > 262144 bytes)`, `st/files` lists
    // it "with a null `revision` and `bytes` and an `error` that gives the reason", and a text over
    // the limit "is refused unwritten (`<file> would exceed the file limit (<size> > 262144
    // bytes)`)". `edge.st` holds exactly 262,144 bytes and `big.st` one more; both are a comment
    // of `x`s, so a byte is a character. `st/validate` "refuses a project that holds" `big.st`,
    // and a `runtime.toml` of 262,145 bytes is not saved. Wrong behaviour: reading a file whole
    // whatever its size (before G489), a limit off by one either way, a listing that reports a
    // refused file as an empty one, or a configuration save without the limit.
    let (workspace, base) = served_workspace("g489-limit");
    let src = workspace.join("runtime-a/src");
    let at_limit = format!("(*{}*)", "x".repeat(LIMIT - 4));
    let over_limit = format!("(*{}*)", "x".repeat(LIMIT - 3));
    assert_eq!((at_limit.len(), over_limit.len()), (LIMIT, LIMIT + 1));
    std::fs::write(src.join("edge.st"), &at_limit).expect("write edge.st");
    std::fs::write(src.join("big.st"), &over_limit).expect("write big.st");
    let runtime_base =
        start_test_server(control_state(source_fixture()), workspace.join("runtime-a"));

    let (edge_status, edge) = get_json(
        &base,
        "/api/config-ui/st/file?runtime_id=runtime-a&path=edge.st",
    );
    let (big_status, big) = get_json(
        &base,
        "/api/config-ui/st/file?runtime_id=runtime-a&path=big.st",
    );
    let (_, files) = get_json(&base, "/api/config-ui/st/files?runtime_id=runtime-a");
    let (source_status, source_body) = get(&runtime_base, "/api/source?file=big.st");
    let (over_status, over) = post(
        &base,
        "/api/config-ui/st/file",
        &[JSON],
        &json!({ "runtime_id": "runtime-a", "path": "new.st", "text": over_limit }),
    );
    let over_written = src.join("new.st").exists();
    let (validate_status, validate) = post(
        &base,
        "/api/config-ui/st/validate",
        &[JSON],
        &json!({ "runtime_id": "runtime-a" }),
    );
    let runtime_path = workspace.join("runtime-a/runtime.toml");
    let runtime_before = std::fs::read_to_string(&runtime_path).expect("read runtime.toml");
    let mut runtime_over = runtime_before.clone();
    runtime_over.push('#');
    runtime_over.push_str(&"x".repeat(LIMIT + 1 - runtime_over.len()));
    let (runtime_status, runtime_save) = post(
        &base,
        "/api/config-ui/runtime/config",
        &[JSON],
        &json!({ "runtime_id": "runtime-a", "text": runtime_over }),
    );
    let runtime_after = std::fs::read_to_string(&runtime_path).expect("read runtime.toml");
    let (at_status, at) = post(
        &base,
        "/api/config-ui/st/file",
        &[JSON],
        &json!({ "runtime_id": "runtime-a", "path": "new.st", "text": at_limit }),
    );
    let at_written = std::fs::read_to_string(src.join("new.st")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&workspace);

    assert_eq!(edge_status, 200, "{edge}");
    assert_eq!(edge["text"].as_str().map(str::len), Some(LIMIT));
    assert_eq!(
        (big_status, big["error_code"].as_str()),
        (400, Some("st_read_failed")),
        "{big}"
    );
    let refusal = "big.st exceeds the file limit (262145 > 262144 bytes)";
    assert!(
        big["message"]
            .as_str()
            .is_some_and(|message| message.contains(refusal)),
        "{big}"
    );
    let listed = |name: &str| {
        files["files"]
            .as_array()
            .and_then(|files| files.iter().find(|file| file["path"] == name))
            .cloned()
            .unwrap_or_else(|| panic!("{name} listed: {files}"))
    };
    let big_listed = listed("big.st");
    assert_eq!(
        (&big_listed["revision"], &big_listed["bytes"]),
        (&Value::Null, &Value::Null),
        "{big_listed}"
    );
    assert!(
        big_listed["error"]
            .as_str()
            .is_some_and(|error| error.contains(refusal)),
        "{big_listed}"
    );
    let edge_listed = listed("edge.st");
    assert_eq!(edge_listed["bytes"], json!(LIMIT), "{edge_listed}");
    assert_eq!(edge_listed["revision"], edge["revision"], "{edge_listed}");
    assert_eq!(source_status, 404, "{source_body}");
    assert!(source_body.contains(refusal), "{source_body}");
    assert_eq!(
        (over_status, over["error_code"].as_str()),
        (400, Some("st_write_failed")),
        "{over}"
    );
    assert!(
        over["message"].as_str().is_some_and(|message| {
            message.contains("new.st would exceed the file limit (262145 > 262144 bytes)")
        }),
        "{over}"
    );
    assert!(!over_written, "the text over the limit was written");
    assert_eq!(
        (validate_status, validate["error_code"].as_str()),
        (400, Some("st_validation_failed")),
        "the project holds a source that a read refuses: {validate}"
    );
    assert!(
        validate["message"]
            .as_str()
            .is_some_and(|message| message.contains(refusal)),
        "{validate}"
    );
    assert_eq!(
        (runtime_status, runtime_save["error_code"].as_str()),
        (400, Some("runtime_write_failed")),
        "{runtime_save}"
    );
    assert!(
        runtime_save["message"].as_str().is_some_and(|message| {
            message.contains("runtime.toml would exceed the file limit (262145 > 262144 bytes)")
        }),
        "{runtime_save}"
    );
    assert_eq!(
        runtime_after, runtime_before,
        "runtime.toml stays as it was"
    );
    assert_eq!(at_status, 200, "{at}");
    assert_eq!(at_written, at_limit, "the text at the limit is written");
}
