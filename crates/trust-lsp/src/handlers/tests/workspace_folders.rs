//! Workspace folders that the client adds or removes while the server runs (specification 14
//! §7.6): an added folder is indexed as a project of its own, and a removed folder is no project
//! any more and takes along the files that no other project holds, but the open ones (§7.2.1).

use super::*;
use tower_lsp::lsp_types::{
    DidChangeWorkspaceFoldersParams, NumberOrString, Url, WorkspaceFolder,
    WorkspaceFoldersChangeEvent,
};
use trust_hir::Dialect;

const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";
const PUMP: &str = "FUNCTION_BLOCK Pump\nEND_FUNCTION_BLOCK\n";

/// Specifications 14 §7.6 and 07 §2.10. Reload one folder so a stale editor
/// selection cannot hide behind an independently correct native resolver.
#[tokio::test]
async fn the_build_and_the_editor_agree_on_the_profile() {
    let folder = folder_with("ws-language-profile", &[("Main.st", MAIN)]);
    let state = indexed(&[&folder]).await;
    let root = Url::from_directory_path(&folder).expect("folder URI");
    for (name, expected) in [
        (" BeCkHoFf ", Dialect::Codesys),
        ("siemens", Dialect::Iec),
        ("TwinCAT", Dialect::Codesys),
        ("", Dialect::Iec),
        ("CODESYS", Dialect::Codesys),
        ("  ", Dialect::Iec),
        ("gxworks3", Dialect::Iec),
        ("mitsubishi", Dialect::Iec),
        ("iec", Dialect::Iec),
        ("codesys", Dialect::Codesys),
        ("codesis", Dialect::Iec),
    ] {
        let contents = format!("[project]\nvendor_profile = \"{name}\"\n");
        std::fs::write(folder.join("trust-lsp.toml"), &contents).expect("change settings");
        state.set_workspace_config(root.clone(), crate::config::ProjectConfig::load(&folder));
        assert_eq!(state.with_database(|db| db.dialect()), expected, "{name:?}");
        let native = trust_runtime::native::language_profile(&folder);
        let unknown = crate::config::configuration_issues(&contents)
            .iter()
            .any(|issue| issue.code == "C006");
        assert_eq!(unknown, name == "codesis", "{name:?}");
        if unknown {
            assert!(native.is_err(), "a typo must refuse the build");
        } else {
            assert_eq!(native.expect("valid profile"), expected, "{name:?}");
        }
    }
}

/// A new folder named after `name` holding `files`.
fn folder_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = temp_dir(name);
    for (path, text) in files {
        std::fs::write(root.join(path), text).expect("a file");
    }
    root
}

/// The workspace folder of `path`, as a client names it.
fn workspace_folder(path: &std::path::Path) -> WorkspaceFolder {
    WorkspaceFolder {
        uri: Url::from_directory_path(path).expect("a folder uri"),
        name: path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("folder")
            .to_string(),
    }
}

/// The server indexing `folders`, as it starts with them.
async fn indexed(folders: &[&std::path::Path]) -> Arc<ServerState> {
    let state = Arc::new(ServerState::new());
    state.set_workspace_folders(
        folders
            .iter()
            .map(|folder| Url::from_directory_path(folder).expect("a folder uri"))
            .collect(),
    );
    index_workspace(&test_client(), &state).await;
    state.mark_index_first_pass_done();
    state
}

/// The client's change of its workspace folders, as VS Code sends it.
async fn change_folders(
    state: &Arc<ServerState>,
    added: &[&std::path::Path],
    removed: &[&std::path::Path],
) {
    did_change_workspace_folders(
        &test_client(),
        state,
        DidChangeWorkspaceFoldersParams {
            event: WorkspaceFoldersChangeEvent {
                added: added.iter().map(|path| workspace_folder(path)).collect(),
                removed: removed.iter().map(|path| workspace_folder(path)).collect(),
            },
        },
    )
    .await;
}

/// The roots of the projects that the server holds a configuration for.
fn configured(state: &ServerState) -> Vec<Url> {
    state
        .workspace_configs()
        .into_iter()
        .map(|(root, _)| root)
        .collect()
}

/// Whether the server holds the file `path`, indexed or open.
fn holds(state: &ServerState, path: &std::path::Path) -> bool {
    let uri = Url::from_file_path(path).expect("a file uri");
    state.get_document(&uri).is_some()
}

/// Waits, while the background index pass runs, until `condition` holds.
async fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !condition() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// The error codes of the file `path`.
fn error_codes(state: &ServerState, path: &std::path::Path) -> Vec<String> {
    let uri = Url::from_file_path(path).expect("a file uri");
    let doc = state.get_document(&uri).expect("the document");
    super::diagnostics::collect_diagnostics_with_ticket(
        state,
        &doc.uri,
        &doc.content,
        doc.file_id,
        None,
    )
    .into_iter()
    .filter_map(|diagnostic| match diagnostic.code {
        Some(NumberOrString::String(code)) if code.starts_with('E') => Some(code),
        _ => None,
    })
    .collect()
}

/// Specification 14 §7.6: the root of each workspace folder is a project, also of a folder the
/// client adds while the server runs. The added folder's `Main.st` is indexed, and it is judged in
/// its own project: its `PROGRAM Main` and the first folder's do not collide. Catches a server that
/// reads the workspace folders only at its start (G379: the added folder's files stayed out until a
/// restart), and one that puts the added folder's files into the first folder's project (E104).
#[tokio::test]
async fn a_workspace_folder_added_while_the_server_runs_is_indexed_as_a_project_of_its_own() {
    let first = folder_with("ws-folders-added-first", &[("Main.st", MAIN)]);
    let added = folder_with("ws-folders-added-second", &[("Main.st", MAIN)]);
    let state = indexed(&[&first]).await;
    assert!(
        !holds(&state, &added.join("Main.st")),
        "not indexed before it is added"
    );

    change_folders(&state, &[&added], &[]).await;
    wait_for("the added folder's file to be indexed", || {
        holds(&state, &added.join("Main.st"))
    })
    .await;
    for folder in [&first, &added] {
        let codes = error_codes(&state, &folder.join("Main.st"));
        assert!(
            !codes.iter().any(|code| code == "E104"),
            "{} is judged in its own project: {codes:?}",
            folder.display()
        );
    }
}

/// Specification 14 §7.6 and §7.2.1: a workspace folder that the client removes takes its files
/// along, but a file of it that is open stays while it is open, as a file opened from another folder
/// does. Catches a server that keeps a removed folder's files until a restart, and one that drops a
/// file the user still has open.
#[tokio::test]
async fn a_removed_workspace_folder_takes_its_closed_files_along_and_keeps_an_open_one() {
    let first = folder_with("ws-folders-removed-first", &[("Main.st", MAIN)]);
    let removed = folder_with(
        "ws-folders-removed-second",
        &[
            ("Pump.st", "FUNCTION_BLOCK Pump\nEND_FUNCTION_BLOCK\n"),
            ("Open.st", "FUNCTION_BLOCK Valve\nEND_FUNCTION_BLOCK\n"),
        ],
    );
    let state = indexed(&[&first, &removed]).await;
    assert!(
        holds(&state, &removed.join("Pump.st")),
        "indexed while in the workspace"
    );
    let open = Url::from_file_path(removed.join("Open.st")).expect("a file uri");
    state.open_document(
        open.clone(),
        1,
        "FUNCTION_BLOCK Valve\nEND_FUNCTION_BLOCK\n".to_string(),
    );

    change_folders(&state, &[], &[&removed]).await;
    wait_for("the removed folder's closed file to leave", || {
        !holds(&state, &removed.join("Pump.st"))
    })
    .await;
    assert!(state.get_document(&open).is_some(), "the open file stays");
    assert!(
        holds(&state, &first.join("Main.st")),
        "the other folder stays"
    );
}

/// Specification 14 §7.6: the root of each workspace folder is a project, also of a folder that the
/// client adds inside another workspace folder. Before it is added, the enclosing folder's project
/// judges its file, so the two `PROGRAM Main` collide (E104); once it is added, each `Main` is
/// judged in its own project. Catches an added folder still judged in the enclosing folder's
/// project, as it was before the server followed the client's folders (G379).
#[tokio::test]
async fn a_workspace_folder_added_inside_another_is_a_project_of_its_own() {
    let outer = folder_with("ws-folders-inside-outer", &[("Main.st", MAIN)]);
    let inner = outer.join("inner");
    std::fs::create_dir_all(&inner).expect("the inner folder");
    std::fs::write(inner.join("Main.st"), MAIN).expect("its Main.st");
    let state = indexed(&[&outer]).await;
    let codes = error_codes(&state, &inner.join("Main.st"));
    assert!(
        codes.iter().any(|code| code == "E104"),
        "in the enclosing folder's project the two Main collide: {codes:?}"
    );

    change_folders(&state, &[&inner], &[]).await;
    wait_for("each Main to be judged in its own project", || {
        [&outer, &inner].iter().all(|folder| {
            !error_codes(&state, &folder.join("Main.st"))
                .iter()
                .any(|code| code == "E104")
        })
    })
    .await;
}

/// Specification 14 §7.6: a workspace folder that the client removes is no project any more, and
/// neither is a project nested below it. Their configurations go as the change arrives, before the
/// index pass that follows it, and that pass drops the nested project's closed file. Catches a
/// removed folder or its nested project still configured, a project that the analysis, the
/// language rules and the workspace report would go on serving.
#[tokio::test]
async fn a_removed_workspace_folder_is_forgotten_at_once_with_the_projects_nested_below_it() {
    let first = folder_with("ws-folders-nested-first", &[("Main.st", MAIN)]);
    let removed = folder_with("ws-folders-nested-removed", &[("Main.st", MAIN)]);
    let inner = removed.join("inner");
    std::fs::create_dir_all(&inner).expect("the nested project's folder");
    std::fs::write(inner.join("trust-lsp.toml"), "").expect("its config file");
    std::fs::write(inner.join("Pump.st"), PUMP).expect("its file");
    let state = indexed(&[&first, &removed]).await;
    let inner_root = Url::from_directory_path(&inner).expect("a folder uri");
    assert!(
        configured(&state).contains(&inner_root),
        "the nested project is configured: {:?}",
        configured(&state)
    );

    change_folders(&state, &[], &[&removed]).await;
    assert_eq!(
        configured(&state),
        vec![Url::from_directory_path(&first).expect("a folder uri")],
        "only the first folder stays a project, before the pass that the change asks for"
    );
    wait_for("the nested project's closed file to leave", || {
        !holds(&state, &inner.join("Pump.st"))
    })
    .await;
}

/// Specification 14 §7.6: a removed folder stays no project although an index pass that began
/// before the change, still with every folder, stores its project again when it reaches it: the
/// pass that the change asks for forgets it and drops its closed file. The test stores the removed
/// folder's configuration after the change, as that earlier pass does; on this single-threaded
/// runtime the pass that the change asks for runs only after it. Catches a pass that keeps the
/// projects of folders it does not index (G379's review: the removed folder stayed a project, with
/// its files and its language rules, until the server restarted).
#[tokio::test]
async fn a_pass_that_began_before_a_removal_cannot_keep_the_removed_folder() {
    let first = folder_with("ws-folders-race-first", &[("Main.st", MAIN)]);
    let removed = folder_with("ws-folders-race-removed", &[("Pump.st", PUMP)]);
    let state = indexed(&[&first, &removed]).await;
    let removed_root = Url::from_directory_path(&removed).expect("a folder uri");

    change_folders(&state, &[], &[&removed]).await;
    state.set_workspace_config(
        removed_root.clone(),
        crate::config::ProjectConfig::load(&removed),
    );
    wait_for("the removed folder's closed file to leave", || {
        !holds(&state, &removed.join("Pump.st"))
    })
    .await;
    assert!(
        !configured(&state).contains(&removed_root),
        "the removed folder is no project: {:?}",
        configured(&state)
    );
}

/// Specification 14 §7.6 and §7.2.1: when the client removes its last workspace folder, the
/// folder's closed files leave, an open one stays, and the language rules of its configuration go
/// with it: its `vendor_profile` chose the CODESYS rules, and without a project they are IEC
/// 61131-3's. Catches a pass that stops at an empty folder list and keeps every file, and the
/// removed folder's rules left in force.
#[tokio::test]
async fn removing_the_last_workspace_folder_drops_its_closed_files_and_its_language_rules() {
    let only = folder_with(
        "ws-folders-last",
        &[
            (
                "trust-lsp.toml",
                "[project]\nvendor_profile = \"codesys\"\n",
            ),
            ("Pump.st", PUMP),
            ("Open.st", "FUNCTION_BLOCK Valve\nEND_FUNCTION_BLOCK\n"),
        ],
    );
    let state = indexed(&[&only]).await;
    assert_eq!(
        state.with_database(|db| db.dialect()),
        Dialect::Codesys,
        "the folder's rules"
    );
    let open = Url::from_file_path(only.join("Open.st")).expect("a file uri");
    state.open_document(
        open.clone(),
        1,
        "FUNCTION_BLOCK Valve\nEND_FUNCTION_BLOCK\n".to_string(),
    );

    change_folders(&state, &[], &[&only]).await;
    wait_for("the last folder's closed file to leave", || {
        !holds(&state, &only.join("Pump.st"))
    })
    .await;
    assert!(state.get_document(&open).is_some(), "the open file stays");
    assert_eq!(
        state.with_database(|db| db.dialect()),
        Dialect::Iec,
        "no project's rules are left"
    );
}
