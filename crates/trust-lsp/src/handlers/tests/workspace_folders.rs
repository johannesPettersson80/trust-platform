//! Workspace folders that the client adds or removes while the server runs (specification 14
//! §7.6): an added folder is indexed as a project of its own, and a removed folder takes its files
//! along but the open ones (§7.2.1).

use super::*;
use tower_lsp::lsp_types::{
    DidChangeWorkspaceFoldersParams, NumberOrString, Url, WorkspaceFolder,
    WorkspaceFoldersChangeEvent,
};

const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";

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
