/// Whether the document at `uri` lies in a project folder that the projects lack, or no longer in
/// the folder of the project it has (specification 14 §7.6), judged with the configurations that
/// the last index pass stored and nothing loaded from disk. Walking the folders between the document
/// and its workspace folder, parents first, as the indexing walks them, a folder that holds a
/// project config is unseen when no stored project has it and no enclosing project names it as its
/// library; else the deepest project folder found must be the document's project, which a config
/// file removed without an event breaks. The walk stops where the indexing's does: at a folder that
/// it skips and at a symbolic link, below which it forms no project.
pub fn opens_an_unseen_project(state: &ServerState, uri: &Url) -> bool {
    let Some(path) = uri_to_path(uri) else {
        return false;
    };
    let Some(root) = state
        .workspace_folders()
        .iter()
        .filter_map(uri_to_path)
        .filter(|root| path.starts_with(root))
        .max_by_key(|root| root.components().count())
    else {
        return false;
    };
    let Ok(relative) = path.strip_prefix(&root) else {
        return false;
    };
    let Some(root_config) = state.project_config_at(&root) else {
        return false;
    };
    let mut libraries = ServerState::in_tree_library_folders(&root, &root_config);
    let mut project = root.clone();
    let mut folder = root.clone();
    let mut components: Vec<_> = relative.components().collect();
    components.pop();
    for component in components {
        folder.push(component);
        let symlink = std::fs::symlink_metadata(&folder)
            .is_ok_and(|metadata| metadata.file_type().is_symlink());
        if symlink || should_skip_dir(&folder) {
            break;
        }
        if !CONFIG_FILES.iter().any(|name| folder.join(name).is_file())
            || ServerState::is_in_tree_library(&libraries, &folder)
        {
            continue;
        }
        let Some(config) = state.project_config_at(&folder) else {
            return true;
        };
        libraries.extend(ServerState::in_tree_library_folders(&folder, &config));
        project = folder.clone();
    }
    !state.is_project_folder_of(uri, &project)
}

/// Forms the project folders of the document at `uri` when [`opens_an_unseen_project`] says the
/// projects lack one, by an index pass in the background and the diagnostics' refresh
/// (specification 14 §7.6). The document is judged after the first index pass, which forms every
/// project, so a document opened during it is judged too; and judged again once this pass holds
/// the background permit, so that the opens of several documents of one new project run one pass.
pub fn form_unseen_project(client: Client, state: Arc<ServerState>, uri: Url) {
    if state.index_first_pass_done() && !opens_an_unseen_project(&state, &uri) {
        return;
    }
    tokio::spawn(async move {
        state.wait_for_index_first_pass().await;
        let indexed = state
            .run_background(async {
                if !opens_an_unseen_project(&state, &uri) {
                    return false;
                }
                index_workspace(&client, &state).await;
                true
            })
            .await;
        if indexed {
            refresh_diagnostics(&client, &state).await;
            refresh_semantic_tokens(&client, &state).await;
        }
    });
}
