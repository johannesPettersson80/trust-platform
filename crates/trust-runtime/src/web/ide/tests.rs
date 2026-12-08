use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

mod save_contract;

fn project_dir(name: &str) -> PathBuf {
    let path = trust_test_support::unique_temp_path(&format!("trust-runtime-web-ide-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("create project dir");
    path
}

fn project_dir_in_current_dir(name: &str) -> PathBuf {
    let path = std::env::current_dir()
        .expect("current dir")
        .join("target")
        .join("trust-runtime-web-ide")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("create project dir");
    path
}

fn write_source(project: &Path, rel: &str, content: &str) {
    let path = project.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create source parent");
    }
    std::fs::write(path, content).expect("write source");
}

#[test]
fn rooted_workspace_paths_are_rejected_as_absolute() {
    let err = normalize_workspace_file_path("/etc/passwd")
        .expect_err("rooted workspace path must be rejected before resolution");
    assert_eq!(err.kind(), IdeErrorKind::Forbidden);
    assert!(err
        .to_string()
        .contains("absolute workspace paths are not allowed"));
}

#[test]
fn auth_and_session_lifecycle_contract() {
    let project = project_dir("session");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let clock = Arc::new(AtomicU64::new(10_000));
    let state = WebIdeState::with_clock(
        Some(project.clone()),
        Arc::new({
            let clock = clock.clone();
            move || clock.load(Ordering::SeqCst)
        }),
    );

    let err = state.list_sources("missing").expect_err("missing session");
    assert_eq!(err.kind(), IdeErrorKind::Unauthorized);

    let session = state
        .create_session(IdeRole::Viewer)
        .expect("create viewer session");
    let files = state
        .list_sources(&session.token)
        .expect("list files with session");
    assert_eq!(files, vec!["main.st".to_string()]);

    clock.store(10_000 + SESSION_TTL_SECS + 1, Ordering::SeqCst);
    let expired_err = state
        .open_source(&session.token, "main.st")
        .expect_err("session should be expired");
    assert_eq!(expired_err.kind(), IdeErrorKind::Unauthorized);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn session_activity_renews_ttl_and_idle_expiry_still_applies() {
    let project = project_dir("sliding-ttl");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let clock = Arc::new(AtomicU64::new(20_000));
    let state = WebIdeState::with_clock(
        Some(project.clone()),
        Arc::new({
            let clock = clock.clone();
            move || clock.load(Ordering::SeqCst)
        }),
    );

    let session = state
        .create_session(IdeRole::Viewer)
        .expect("create viewer session");

    clock.store(20_000 + (SESSION_TTL_SECS / 2), Ordering::SeqCst);
    let _ = state
        .list_sources(&session.token)
        .expect("active request should renew ttl");

    clock.store(20_000 + SESSION_TTL_SECS + 5, Ordering::SeqCst);
    let _ = state
        .open_source(&session.token, "main.st")
        .expect("session should still be valid after renewal");

    clock.store(20_000 + (2 * SESSION_TTL_SECS) + 10, Ordering::SeqCst);
    let expired = state
        .list_sources(&session.token)
        .expect_err("idle session should expire");
    assert_eq!(expired.kind(), IdeErrorKind::Unauthorized);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn session_limit_evicts_oldest_inactive_session() {
    let clock = Arc::new(AtomicU64::new(30_000));
    let state = WebIdeState::with_clock(
        None,
        Arc::new({
            let clock = clock.clone();
            move || clock.load(Ordering::SeqCst)
        }),
    );

    let mut tokens = Vec::new();
    for _ in 0..MAX_SESSIONS {
        let session = state
            .create_session(IdeRole::Viewer)
            .expect("create initial session");
        tokens.push(session.token);
    }

    clock.store(30_100, Ordering::SeqCst);
    let keep_alive_token = tokens.last().expect("last token").to_string();
    let _ = state
        .project_selection(&keep_alive_token)
        .expect("renew one active session");

    let replacement = state
        .create_session(IdeRole::Viewer)
        .expect("create replacement session");

    let replacement_ok = state
        .project_selection(&replacement.token)
        .expect("replacement session remains valid");
    assert!(replacement_ok.active_project.is_none());

    let renewed_ok = state
        .project_selection(&keep_alive_token)
        .expect("renewed session remains valid");
    assert!(renewed_ok.active_project.is_none());

    let mut evicted_count = 0;
    for token in &tokens {
        if token == &keep_alive_token {
            continue;
        }
        if state.project_selection(token).is_err() {
            evicted_count += 1;
        }
    }
    assert_eq!(
        evicted_count, 1,
        "exactly one stale session should be evicted"
    );
}

#[test]
fn collaborative_conflict_detected_with_expected_version() {
    let project = project_dir("conflict");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let state = WebIdeState::new(Some(project.clone()));
    let s1 = state
        .create_session(IdeRole::Editor)
        .expect("create editor session 1");
    let s2 = state
        .create_session(IdeRole::Editor)
        .expect("create editor session 2");

    let doc1 = state
        .open_source(&s1.token, "main.st")
        .expect("open from s1");
    let doc2 = state
        .open_source(&s2.token, "main.st")
        .expect("open from s2");
    assert_eq!(doc1.version, doc2.version);

    let write1 = state
        .apply_source(
            &s1.token,
            "main.st",
            doc1.version,
            None,
            "PROGRAM Main\nVAR\nA : INT;\nEND_VAR\nEND_PROGRAM\n".to_string(),
            true,
        )
        .expect("apply first edit");
    assert!(write1.version > doc1.version);

    let conflict = state
        .apply_source(
            &s2.token,
            "main.st",
            doc2.version,
            None,
            "PROGRAM Main\nVAR\nB : INT;\nEND_VAR\nEND_PROGRAM\n".to_string(),
            true,
        )
        .expect_err("stale write must conflict");
    assert_eq!(conflict.kind(), IdeErrorKind::Conflict);
    assert_eq!(conflict.current_version(), Some(write1.version));

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: "content above the advertised maximum file size returns HTTP 413 or the
/// equivalent typed `too_large` error before writing". Catches an oversized apply that is accepted,
/// or refused after the file was written. The apply latency budgets are reference-environment gates
/// in `web_ide_performance_gate` (crates/trust-runtime/tests).
#[test]
fn an_oversized_source_is_refused_before_writing() {
    let project = project_dir("budget");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let snapshot = state
        .open_source(&session.token, "main.st")
        .expect("open source");

    let too_large = "X".repeat(MAX_FILE_BYTES + 1);
    let err = state
        .apply_source(
            &session.token,
            "main.st",
            snapshot.version,
            None,
            too_large,
            true,
        )
        .expect_err("oversized payload should fail");
    assert_eq!(err.kind(), IdeErrorKind::TooLarge);
    assert_eq!(
        std::fs::read_to_string(project.join("main.st")).expect("read the source"),
        "PROGRAM Main\nEND_PROGRAM\n",
        "the file is unchanged"
    );

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: "a write to a file that a read refuses changes nothing". The project's
/// file is one byte over the IDE's limit, so the IDE neither opens it nor writes over it. Catches a
/// write that reads the large file whole and then replaces it.
#[test]
fn a_write_to_a_file_over_the_limit_changes_nothing() {
    let project = project_dir("write-over-limit");
    let large = format!("(*{}*)", "x".repeat(MAX_FILE_BYTES - 3));
    assert_eq!(large.len(), MAX_FILE_BYTES + 1);
    write_source(&project, "main.st", &large);

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let opening = state
        .open_source(&session.token, "main.st")
        .expect_err("the IDE does not open the file");
    assert_eq!(opening.status_code(), 413);
    let writing = state
        .apply_source(
            &session.token,
            "main.st",
            1,
            None,
            "PROGRAM Main\nEND_PROGRAM\n".to_string(),
            true,
        )
        .expect_err("the IDE does not write over the file");
    assert_eq!(writing.status_code(), 413);
    assert_eq!(
        std::fs::read_to_string(project.join("main.st")).expect("read the source"),
        large,
        "the file is unchanged"
    );

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: a path that is not a regular file "returns `not_found` without being
/// opened, so that no request waits in the read of a pipe". Opening, writing and formatting a named
/// pipe of the project each answer at once. Catches a request that opens the pipe, which waits for
/// a writer that never comes.
#[cfg(unix)]
#[test]
fn a_named_pipe_of_the_project_is_answered_at_once() {
    type Request = fn(&WebIdeState, &str) -> Result<(), IdeError>;
    let project = project_dir("named-pipe");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let pipe = project.join("pipe.st");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo makes the pipe");

    let state = Arc::new(WebIdeState::new(Some(project.clone())));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let requests: [(&str, Request); 3] = [
        ("open", |state, token| {
            state.open_source(token, "pipe.st").map(drop)
        }),
        ("write", |state, token| {
            state
                .apply_source(token, "pipe.st", 1, None, "x".to_string(), true)
                .map(drop)
        }),
        ("format", |state, token| {
            state.format_source(token, "pipe.st", None).map(drop)
        }),
    ];
    for (name, request) in requests {
        let (answered, answer) = std::sync::mpsc::channel();
        let (state, token) = (Arc::clone(&state), session.token.clone());
        std::thread::spawn(move || {
            let _ = answered.send(request(&state, &token).map_err(|error| error.status_code()));
        });
        let Ok(result) = answer.recv_timeout(std::time::Duration::from_secs(10)) else {
            // The request waits in the pipe: a writer that comes and goes lets its thread end.
            drop(std::fs::OpenOptions::new().write(true).open(&pipe));
            panic!("the {name} request opened the pipe");
        };
        assert_eq!(result, Err(404), "{name}");
    }

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: "a file over the limit returns `too_large` without being read", and
/// analysing a file reads it in this way. The IDE lists only a project's regular files for its
/// analyses, so their reads meet a file over the limit, not a pipe. Diagnostics, from the analysis
/// that the IDE keeps for a session, and go to definition, from the analysis of the whole project,
/// each answer 413 for a file one byte over the limit that only root may open: the file was not
/// opened. Catches an analysis that reads the file whole first: it answers 404 for the file that
/// it may not open, and diagnostics run over the large file when root may read it; for root, go to
/// definition answers 413 either way.
#[cfg(unix)]
#[test]
fn analysing_a_file_over_the_limit_answers_too_large_without_opening_it() {
    use std::os::unix::fs::PermissionsExt;
    let project = project_dir("analysis-over-limit");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let large = format!("(*{}*)", "x".repeat(MAX_FILE_BYTES - 3));
    assert_eq!(large.len(), MAX_FILE_BYTES + 1);
    write_source(&project, "large.st", &large);
    std::fs::set_permissions(
        project.join("large.st"),
        std::fs::Permissions::from_mode(0o000),
    )
    .expect("make the file unreadable");

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let diagnostics = state
        .diagnostics(&session.token, "large.st", None)
        .expect_err("the analysis refuses the file");
    assert_eq!(diagnostics.status_code(), 413, "diagnostics: {diagnostics}");
    let start = Position {
        line: 0,
        character: 0,
    };
    let definition = state
        .definition(&session.token, "large.st", None, start)
        .expect_err("the analysis refuses the file");
    assert_eq!(definition.status_code(), 413, "definition: {definition}");

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.9.7: "The Web IDE's routes require the per-session token", and a request
/// whose session is unknown or expired is refused before the IDE looks at a project file. With a
/// token that no session holds, opening, writing and creating (a write with a `null` version,
/// 6.8.1e) a file that exists, a file over the limit and a file that does not exist each answer
/// `unauthorized` (401), and the file stays as it was. Catches a request that reads the file before
/// it checks the session, which answers `not_found` (404) for the missing file, `too_large` (413)
/// for the large one and, for a create, `conflict` (409) for a file that is there, and so tells a
/// client without a session which files the project holds.
#[test]
fn a_request_without_a_session_learns_nothing_of_the_project_files() {
    let project = project_dir("no-session");
    let main = "PROGRAM Main\nEND_PROGRAM\n";
    write_source(&project, "main.st", main);
    write_source(&project, "large.st", &"x".repeat(MAX_FILE_BYTES + 1));

    let state = WebIdeState::new(Some(project.clone()));
    for path in ["main.st", "large.st", "missing.st"] {
        let opening = state
            .open_source("no-such-session", path)
            .expect_err("a request without a session is refused");
        assert_eq!(opening.status_code(), 401, "open {path}");
        let writing = state
            .apply_source("no-such-session", path, 1, None, "x".to_string(), true)
            .expect_err("a request without a session is refused");
        assert_eq!(writing.status_code(), 401, "write {path}");
        let creating = state
            .create_source("no-such-session", path, None, "x".to_string(), true)
            .expect_err("a request without a session is refused");
        assert_eq!(creating.status_code(), 401, "create {path}");
    }
    assert_eq!(
        std::fs::read_to_string(project.join("main.st")).expect("read the source"),
        main,
        "the file is unchanged"
    );
    assert!(!project.join("missing.st").exists(), "no file is created");

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn diagnostics_hover_and_completion_contracts_are_exposed() {
    let project = project_dir("analysis");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");

    let diagnostics = state
            .diagnostics(
                &session.token,
                "main.st",
                Some(
                    "PROGRAM Main\nVAR\nCounter : INT;\nEND_VAR\n\nCounter := UnknownSymbol + 1;\nEND_PROGRAM\n"
                        .to_string(),
                ),
            )
            .expect("diagnostics");
    assert!(
        diagnostics
            .iter()
            .any(|item| item.message.contains("UnknownSymbol")),
        "expected unresolved symbol diagnostic"
    );

    let hover = state
            .hover(
                &session.token,
                "main.st",
                Some(
                    "PROGRAM Main\nVAR\nCounter : INT;\nEND_VAR\n\nCounter := Counter + 1;\nEND_PROGRAM\n"
                        .to_string(),
                ),
                Position {
                    line: 5,
                    character: 2,
                },
            )
            .expect("hover");
    assert!(hover.is_some(), "hover payload should be available");

    let completion = state
        .completion(
            &session.token,
            "main.st",
            Some("PRO\nPROGRAM Main\nEND_PROGRAM\n".to_string()),
            Position {
                line: 0,
                character: 3,
            },
            Some(20),
        )
        .expect("completion");
    assert!(
        completion.iter().any(|item| item.label == "PROGRAM"),
        "completion should include PROGRAM"
    );

    let in_scope_completion = state
        .completion(
            &session.token,
            "main.st",
            Some("PROGRAM Main\nVAR\nCounter : INT;\nEND_VAR\n\nCoun\nEND_PROGRAM\n".to_string()),
            Position {
                line: 5,
                character: 4,
            },
            Some(20),
        )
        .expect("in-scope completion");
    assert!(
        in_scope_completion
            .iter()
            .take(3)
            .any(|item| item.label == "Counter"),
        "expected in-scope symbol in top-3 suggestions"
    );

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn format_structured_text_document_indents_common_blocks() {
    let input = "PROGRAM Main\nVAR\nCounter:INT;\nEND_VAR\nIF Counter > 0 THEN\nCounter:=Counter+1;\nELSE\nCounter:=0;\nEND_IF\nEND_PROGRAM\n";
    let expected = "PROGRAM Main\n  VAR\n    Counter:INT;\n  END_VAR\n  IF Counter > 0 THEN\n    Counter:=Counter+1;\n  ELSE\n    Counter:=0;\n  END_IF\nEND_PROGRAM\n";
    assert_eq!(format_structured_text_document(input), expected);
}

#[test]
fn format_source_endpoint_returns_formatted_content_without_write() {
    let project = generated_test_root!(project_dir("format-source"));
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");

    let result = state
        .format_source(
            &session.token,
            "main.st",
            Some("PROGRAM Main\nVAR\nA:INT;\nEND_VAR\nEND_PROGRAM\n".to_string()),
        )
        .expect("format source");
    assert_eq!(result.path, "main.st");
    assert!(result.changed);
    assert!(result.content.contains("  VAR"));
    assert!(result.content.contains("    A:INT;"));

    let disk = std::fs::read_to_string(generated_output_path!(project.join("main.st"), &project,))
        .expect("read disk source");
    assert_eq!(disk, "PROGRAM Main\nEND_PROGRAM\n");

    let _ = std::fs::remove_dir_all(project);
}

/// A project that the web IDE creates ignores its endpoint folder, because the endpoint file can
/// hold a token (spec 11, section 6.8.0a).
#[test]
fn a_created_project_lists_the_endpoint_folder_in_its_gitignore() {
    let root = project_dir("create-project-gitignore");
    write_source(&root, "main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let state = WebIdeState::new(Some(root.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");

    state
        .create_project(
            &session.token,
            "line-a",
            root.to_string_lossy().as_ref(),
            "blank",
        )
        .expect("create project");

    assert_eq!(
        std::fs::read_to_string(root.join("line-a").join(".gitignore")).expect("read .gitignore"),
        crate::control::endpoint::ENDPOINT_DIR_GITIGNORE
    );

    let _ = std::fs::remove_dir_all(root);
}

/// The settings panel returns an optional runtime.toml setting to its default by removing the key
/// (spec 11, section 6.8.0a). The removal needs a session and writes nothing.
#[test]
fn runtime_toml_key_removal_needs_a_session_and_writes_nothing() {
    let project = project_dir("runtime-toml-key");
    let on_disk = "[runtime.control]\nendpoint = \"unix:///tmp/x.sock\"\nmode = \"production\"\n";
    write_source(&project, "runtime.toml", on_disk);
    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");

    let removed = state
        .remove_runtime_toml_key(&session.token, on_disk, "runtime.control", "endpoint")
        .expect("remove the endpoint key");

    assert_eq!(removed, "[runtime.control]\nmode = \"production\"\n");
    assert_eq!(
        std::fs::read_to_string(project.join("runtime.toml")).expect("read runtime.toml"),
        on_disk,
        "nothing is written"
    );
    assert!(state
        .remove_runtime_toml_key("not-a-session", on_disk, "runtime.control", "endpoint")
        .is_err());

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn health_snapshot_reports_active_state() {
    let project = project_dir("health");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let state = WebIdeState::new(Some(project.clone()));
    let viewer = state
        .create_session(IdeRole::Viewer)
        .expect("create viewer session");
    let editor = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let _ = state
        .open_source(&editor.token, "main.st")
        .expect("open source");

    let health = state.health(&viewer.token).expect("health");
    assert_eq!(health.active_sessions, 2);
    assert_eq!(health.editor_sessions, 1);
    assert_eq!(health.tracked_documents, 1);
    assert_eq!(health.open_document_handles, 1);
    assert_eq!(health.frontend_telemetry.bootstrap_failures, 0);
    assert_eq!(health.frontend_telemetry.analysis_timeouts, 0);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn frontend_telemetry_is_aggregated_in_health_snapshot() {
    let project = project_dir("frontend-telemetry");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let state = WebIdeState::new(Some(project.clone()));
    let s1 = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let s2 = state
        .create_session(IdeRole::Viewer)
        .expect("create viewer session");

    state
        .record_frontend_telemetry(
            &s1.token,
            WebIdeFrontendTelemetry {
                bootstrap_failures: 1,
                analysis_timeouts: 2,
                worker_restarts: 0,
                autosave_failures: 3,
            },
        )
        .expect("record telemetry session 1");
    state
        .record_frontend_telemetry(
            &s2.token,
            WebIdeFrontendTelemetry {
                bootstrap_failures: 4,
                analysis_timeouts: 1,
                worker_restarts: 2,
                autosave_failures: 0,
            },
        )
        .expect("record telemetry session 2");

    let health = state.health(&s1.token).expect("health");
    assert_eq!(health.frontend_telemetry.bootstrap_failures, 5);
    assert_eq!(health.frontend_telemetry.analysis_timeouts, 3);
    assert_eq!(health.frontend_telemetry.worker_restarts, 2);
    assert_eq!(health.frontend_telemetry.autosave_failures, 3);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn workspace_search_respects_include_and_exclude_globs() {
    let project = project_dir("workspace-search-globs");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");
    write_source(
        &project,
        "types.st",
        "TYPE\nMyType : STRUCT\nvalue : INT;\nEND_STRUCT;\nEND_TYPE\n",
    );

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");

    let scoped = state
        .workspace_search(&session.token, "MyType", Some("types.st"), None, 50)
        .expect("search with include glob");
    assert!(!scoped.is_empty());
    assert!(scoped.iter().all(|hit| hit.path == "types.st"));

    let excluded = state
        .workspace_search(&session.token, "MyType", None, Some("types.st"), 50)
        .expect("search with exclude glob");
    assert!(excluded.iter().all(|hit| hit.path != "types.st"));

    let invalid = state
        .workspace_search(&session.token, "Main", Some("["), None, 10)
        .expect_err("invalid include glob should fail");
    assert_eq!(invalid.kind(), IdeErrorKind::InvalidInput);

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: "Workspace search passes over the files that a read refuses", and a
/// read admits a file whose length is the limit. Two data files hold the searched word: one of
/// exactly the limit, and one a byte over it. Catches a search that reads every file of the project
/// whole, here a hit in the file that the IDE does not open, and a limit taken one byte short.
#[test]
fn workspace_search_passes_over_a_file_over_the_limit() {
    let project = project_dir("search-over-limit");
    write_source(
        &project,
        "main.st",
        "PROGRAM Main\n  needle := 1;\nEND_PROGRAM\n",
    );
    write_source(
        &project,
        "data/exact.txt",
        &format!("needle{}", "x".repeat(MAX_FILE_BYTES - 6)),
    );
    write_source(
        &project,
        "data/over.txt",
        &format!("needle{}", "x".repeat(MAX_FILE_BYTES - 5)),
    );

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");
    let hits = state
        .workspace_search(&session.token, "needle", None, None, 50)
        .expect("search the project");
    let paths: Vec<&str> = hits.iter().map(|hit| hit.path.as_str()).collect();
    assert_eq!(paths, ["data/exact.txt", "main.st"]);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn project_selection_and_switch_flow_updates_active_root() {
    let project_a = project_dir_in_current_dir("project-switch-a");
    let project_b = project_dir_in_current_dir("project-switch-b");
    write_source(&project_a, "main.st", "PROGRAM Main\nEND_PROGRAM\n");
    write_source(&project_b, "alt.st", "PROGRAM Alt\nEND_PROGRAM\n");

    let state = WebIdeState::new(None);
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");

    let initial = state
        .project_selection(&session.token)
        .expect("project selection");
    assert!(initial.active_project.is_none());

    let switched = state
        .set_active_project(&session.token, project_b.to_string_lossy().as_ref())
        .expect("set active project");
    assert!(switched
        .active_project
        .as_ref()
        .is_some_and(|path| path.contains("project-switch-b")));

    let files = state
        .list_sources(&session.token)
        .expect("list switched project files");
    assert_eq!(files, vec!["alt.st".to_string()]);

    let _ = std::fs::remove_dir_all(project_a);
    let _ = std::fs::remove_dir_all(project_b);
}

#[test]
fn fs_audit_log_tracks_mutating_operations() {
    let project = project_dir("fs-audit");
    write_source(&project, "main.st", "PROGRAM Main\nEND_PROGRAM\n");

    let state = WebIdeState::new(Some(project.clone()));
    let session = state
        .create_session(IdeRole::Editor)
        .expect("create editor session");

    let _ = state
        .create_entry(&session.token, "folder_a", true, None, true)
        .expect("create directory");
    let _ = state
        .create_entry(
            &session.token,
            "folder_a/extra.st",
            false,
            Some("PROGRAM Extra\nEND_PROGRAM\n".to_string()),
            true,
        )
        .expect("create file");
    let _ = state
        .rename_entry(
            &session.token,
            "folder_a/extra.st",
            "folder_a/renamed_extra.st",
            true,
        )
        .expect("rename file");
    let _ = state
        .delete_entry(&session.token, "folder_a/renamed_extra.st", true)
        .expect("delete file");

    let audit = state
        .fs_audit(&session.token, 20)
        .expect("read fs audit events");
    assert!(audit.len() >= 4);
    let health = state.health(&session.token).expect("health");
    assert!(health.fs_mutation_events >= 4);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn io_text_edits_preserve_secrets_and_reject_stale_versions_and_aliases() {
    let project = project_dir("io-secret-edit");
    let original = "# comment\n[io]\ndriver = \"mqtt\"\n[io.params]\nbroker = \"localhost:1883\"\nusername = \"plant\"\npassword = \"stored-secret\"\ntopic_in = \"before\"\n";
    write_source(&project, "io.toml", original);
    let state = WebIdeState::new(Some(project.clone()));
    let session = state.create_session(IdeRole::Editor).unwrap();
    let snapshot = state.open_source(&session.token, "io.toml").unwrap();
    assert!(!snapshot.content.contains("stored-secret"));
    assert!(snapshot.content.contains("<redacted>"));
    let rejected = state
        .apply_source(
            &session.token,
            "io.toml",
            snapshot.version,
            None,
            snapshot.content.replace("localhost:1883", "localhost:1884"),
            true,
        )
        .unwrap_err();
    assert_eq!(rejected.kind(), IdeErrorKind::InvalidInput);
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).unwrap(),
        original
    );
    state
        .apply_source(
            &session.token,
            "io.toml",
            snapshot.version,
            None,
            snapshot.content.replace("before", "after"),
            true,
        )
        .unwrap();
    let stored = std::fs::read_to_string(project.join("io.toml")).unwrap();
    assert!(stored.contains("stored-secret"));
    assert!(stored.contains("after"));
    assert!(stored.contains("# comment"));
    let snapshot = state.open_source(&session.token, "io.toml").unwrap();
    write_source(
        &project,
        "io.toml",
        &stored.replace("stored-secret", "rotated-secret"),
    );
    let err = state
        .apply_source(
            &session.token,
            "io.toml",
            snapshot.version,
            None,
            snapshot.content,
            true,
        )
        .unwrap_err();
    assert_eq!(err.kind(), IdeErrorKind::Conflict);
    let err = state
        .rename_entry(&session.token, "io.toml", "public.st", true)
        .unwrap_err();
    assert_eq!(err.kind(), IdeErrorKind::Forbidden);
    std::fs::remove_file(project.join("io.toml")).unwrap();
    let err = state
        .create_entry(
            &session.token,
            "io.toml",
            false,
            Some(original.replace("stored-secret", "<redacted>")),
            true,
        )
        .unwrap_err();
    assert_eq!(err.kind(), IdeErrorKind::InvalidInput);
    assert!(!project.join("io.toml").exists());
    let _ = std::fs::remove_dir_all(project);
}

#[cfg(unix)]
#[test]
fn io_credentials_cannot_be_read_or_formatted_through_a_symlink() {
    let project = project_dir("io-secret-symlink");
    write_source(
        &project,
        "io.toml",
        "[io]\ndriver = \"mqtt\"\n[io.params]\npassword = \"stored-secret\"\n",
    );
    std::os::unix::fs::symlink(project.join("io.toml"), project.join("alias.st")).unwrap();
    let state = WebIdeState::new(Some(project.clone()));
    let session = state.create_session(IdeRole::Viewer).unwrap();
    assert_eq!(
        state
            .open_source(&session.token, "alias.st")
            .unwrap_err()
            .kind(),
        IdeErrorKind::Forbidden
    );
    assert_eq!(
        state
            .format_source(&session.token, "alias.st", None)
            .unwrap_err()
            .kind(),
        IdeErrorKind::Forbidden
    );
    let _ = std::fs::remove_dir_all(project);
}
