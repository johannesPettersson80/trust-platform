fn collect_workspace_files(config: &ProjectConfig, out: &mut Vec<PathBuf>) {
    for root in config.indexing_roots() {
        collect_st_files(&root, out);
    }
}

fn collect_st_files(root: &Path, out: &mut Vec<PathBuf>) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                if should_skip_dir(&path) {
                    continue;
                }
                stack.push(path);
            } else if file_type.is_file() && is_st_file(&path) {
                out.push(path);
            }
        }
    }
}

/// The folders below `root`, `root` itself left out, that hold a project config (specification 14
/// §7.6), in path order; the folders the indexer skips are not searched.
fn nested_project_folders(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) || should_skip_dir(&path) {
                continue;
            }
            if CONFIG_FILES.iter().any(|name| path.join(name).is_file()) {
                found.push(path.clone());
            }
            stack.push(path);
        }
    }
    found.sort();
    found
}

fn should_skip_dir(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    matches!(name, ".git" | ".hg" | ".svn" | "node_modules" | "target")
}

/// The configuration of `dir`, a folder that holds a project config, when it is a project nested
/// below the projects whose in-tree library folders are `enclosing_libraries`: not when one of them
/// names it as its library (specification 14 §7.6). A project adds its own library folders.
fn nested_project(
    state: &ServerState,
    enclosing_libraries: &mut Vec<PathBuf>,
    dir: &Path,
) -> Option<ProjectConfig> {
    if ServerState::is_in_tree_library(enclosing_libraries, dir) {
        return None;
    }
    let config = ProjectConfig::load_with(dir, state.config_load_options());
    enclosing_libraries.extend(ServerState::in_tree_library_folders(dir, &config));
    Some(config)
}

/// Whether the document at `uri` lies in a project folder that the projects lack, or outside one
/// that they still hold (specification 14 §7.6): the deepest folder between the document and its
/// workspace folder that the workspace indexing makes a project is not the document's project. The
/// projects form when the server indexes the workspace folders, at its start and after a config
/// file's watcher event, and a file watcher can miss a config file written at once into a new
/// folder, or its removal; so the server judges the document's folders as the indexing does when
/// the document opens. Before the first index pass, which forms every project, it asks for none.
pub fn opens_an_unseen_project(state: &ServerState, uri: &Url) -> bool {
    if !state.index_first_pass_done() {
        return false;
    }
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
    let config = ProjectConfig::load_with(&root, state.config_load_options());
    let mut libraries = ServerState::in_tree_library_folders(&root, &config);
    let mut project = root.clone();
    let mut folder = root.clone();
    let mut components: Vec<_> = relative.components().collect();
    components.pop();
    for component in components {
        folder.push(component);
        if should_skip_dir(&folder) {
            return false;
        }
        if CONFIG_FILES.iter().any(|name| folder.join(name).is_file())
            && nested_project(state, &mut libraries, &folder).is_some()
        {
            project = folder.clone();
        }
    }
    !state.is_project_folder_of(uri, &project)
}

async fn start_progress(client: &Client, root_uri: &Url, total: usize) -> Option<ProgressToken> {
    let token = ProgressToken::String(format!("trustlsp-index-{}", root_uri));
    let params = WorkDoneProgressCreateParams {
        token: token.clone(),
    };
    if client
        .send_request::<WorkDoneProgressCreate>(params)
        .await
        .is_err()
    {
        return None;
    }

    let title = uri_to_path(root_uri)
        .and_then(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.to_string())
        })
        .map(|name| format!("Indexing {name}"))
        .unwrap_or_else(|| "Indexing workspace".to_string());

    let begin = WorkDoneProgressBegin {
        title,
        cancellable: Some(false),
        message: Some(format!("0/{total} files")),
        percentage: Some(0),
    };
    let _ = client
        .send_notification::<Progress>(ProgressParams {
            token: token.clone(),
            value: ProgressParamsValue::WorkDone(WorkDoneProgress::Begin(begin)),
        })
        .await;
    Some(token)
}

async fn report_progress(
    client: &Client,
    token: &Option<ProgressToken>,
    processed: usize,
    total: usize,
    last_percent: &mut u32,
) {
    let Some(token) = token else {
        return;
    };
    if total == 0 {
        return;
    }
    let percent = ((processed * 100) / total) as u32;
    if percent <= *last_percent && processed < total {
        return;
    }
    *last_percent = percent;
    let report = WorkDoneProgressReport {
        cancellable: Some(false),
        message: Some(format!("{processed}/{total} files")),
        percentage: Some(percent),
    };
    let _ = client
        .send_notification::<Progress>(ProgressParams {
            token: token.clone(),
            value: ProgressParamsValue::WorkDone(WorkDoneProgress::Report(report)),
        })
        .await;
}

async fn end_progress(
    client: &Client,
    token: &Option<ProgressToken>,
    indexed: usize,
    truncated: bool,
) {
    let Some(token) = token else {
        return;
    };
    let message = if truncated {
        format!("Indexed {indexed} files (budget limit reached)")
    } else {
        format!("Indexed {indexed} files")
    };
    let end = WorkDoneProgressEnd {
        message: Some(message),
    };
    let _ = client
        .send_notification::<Progress>(ProgressParams {
            token: token.clone(),
            value: ProgressParamsValue::WorkDone(WorkDoneProgress::End(end)),
        })
        .await;
}

pub async fn did_rename_files(
    client: &Client,
    state: &Arc<ServerState>,
    params: RenameFilesParams,
) {
    let mut indexed = 0usize;
    let mut removed = 0usize;
    let mut config_changed = false;
    let mut cache_by_dir: HashMap<PathBuf, IndexCache> = HashMap::new();
    let mut dirty_cache_dirs: HashSet<PathBuf> = HashSet::new();

    for file in params.files {
        let old_uri = Url::parse(&file.old_uri).ok();
        let new_uri = Url::parse(&file.new_uri).ok();
        let old_path = old_uri.as_ref().and_then(uri_to_path);
        let new_path = new_uri.as_ref().and_then(uri_to_path);

        if old_path.as_ref().is_some_and(|path| is_config_file(path))
            || new_path.as_ref().is_some_and(|path| is_config_file(path))
        {
            config_changed = true;
        }

        let mut renamed_open_doc = false;
        let mut open_content: Option<String> = None;
        if let (Some(old_uri), Some(new_uri)) = (old_uri.as_ref(), new_uri.as_ref())
            && let Some(doc) = state.get_document(old_uri)
            && doc.is_open
        {
            renamed_open_doc = true;
            open_content = Some(doc.content.clone());
            let _ = state.rename_document(old_uri, new_uri);
        }

        if let (Some(old_uri), Some(path)) = (old_uri.as_ref(), old_path.as_ref())
            && is_st_file(path)
        {
            let cache_dir = state
                .workspace_config_for_uri(old_uri)
                .and_then(|config| config.index_cache_dir());
            if let Some(dir) = cache_dir.clone() {
                let cache = cache_by_dir
                    .entry(dir.clone())
                    .or_insert_with(|| IndexCache::load_or_default(&dir));
                cache.remove_path(path);
                dirty_cache_dirs.insert(dir);
            }
            if !renamed_open_doc && state.remove_document(old_uri).is_some() {
                removed += 1;
            }
        }

        if let (Some(new_uri), Some(path)) = (new_uri.as_ref(), new_path.as_ref())
            && is_st_file(path)
        {
            let cache_dir = state
                .workspace_config_for_uri(new_uri)
                .and_then(|config| config.index_cache_dir());
            let content = if let Some(content) = open_content.clone() {
                content
            } else {
                let Ok(content) = std::fs::read_to_string(path) else {
                    continue;
                };
                content
            };
            if let Some(dir) = cache_dir.clone() {
                let cache = cache_by_dir
                    .entry(dir.clone())
                    .or_insert_with(|| IndexCache::load_or_default(&dir));
                cache.update_from_content(path, content.clone());
                dirty_cache_dirs.insert(dir);
            }
            if !renamed_open_doc && state.index_document(new_uri.clone(), content).is_some() {
                indexed += 1;
            }
        }

        if renamed_open_doc {
            indexed = indexed.saturating_add(1);
        }
    }

    for dir in dirty_cache_dirs {
        if let Some(cache) = cache_by_dir.get(&dir) {
            let _ = cache.save(&dir);
        }
    }

    if indexed > 0 {
        // A created file is placed in its project (specification 14 §7.6).
        state.refresh_project_layout();
    }
    let mut diagnostics_refresh = indexed > 0 || removed > 0;
    if diagnostics_refresh {
        client
            .log_message(
                MessageType::INFO,
                format!("Workspace rename: indexed={indexed} removed={removed}"),
            )
            .await;
    }

    if config_changed {
        client
            .log_message(
                MessageType::INFO,
                "Workspace config renamed; reindexing".to_string(),
            )
            .await;
        index_workspace_background_with_refresh(client.clone(), Arc::clone(state));
        diagnostics_refresh = false;
    }

    if diagnostics_refresh {
        refresh_diagnostics(client, state).await;
    }
}

pub async fn did_change_watched_files(
    client: &Client,
    state: &Arc<ServerState>,
    params: DidChangeWatchedFilesParams,
) {
    let mut indexed = 0usize;
    let mut removed = 0usize;
    let mut config_changed = false;
    let mut cache_by_dir: HashMap<PathBuf, IndexCache> = HashMap::new();
    let mut dirty_cache_dirs: HashSet<PathBuf> = HashSet::new();
    for change in params.changes {
        let Some(path) = uri_to_path(&change.uri) else {
            continue;
        };
        if change.typ == FileChangeType::DELETED {
            removed += state.remove_document_tree(&change.uri);
        }
        if is_config_file(&path) {
            config_changed = true;
            continue;
        }
        if !is_st_file(&path) {
            continue;
        }
        let cache_dir = state
            .workspace_config_for_uri(&change.uri)
            .and_then(|config| config.index_cache_dir());

        match change.typ {
            FileChangeType::CREATED | FileChangeType::CHANGED => {
                // Only a file that a project folder holds is indexed, as the workspace indexing
                // does, so a removed library's file that changes stays out (specification 14 §7.6).
                if !state.project_folder_holds(&change.uri) {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if let Some(dir) = cache_dir.clone() {
                    let cache = cache_by_dir
                        .entry(dir.clone())
                        .or_insert_with(|| IndexCache::load_or_default(&dir));
                    cache.update_from_content(&path, content.clone());
                    dirty_cache_dirs.insert(dir);
                }
                if state.index_document(change.uri.clone(), content).is_some() {
                    indexed += 1;
                }
            }
            FileChangeType::DELETED => {
                if let Some(dir) = cache_dir.clone() {
                    let cache = cache_by_dir
                        .entry(dir.clone())
                        .or_insert_with(|| IndexCache::load_or_default(&dir));
                    cache.remove_path(&path);
                    dirty_cache_dirs.insert(dir);
                }
            }
            _ => {}
        }
    }

    for dir in dirty_cache_dirs {
        if let Some(cache) = cache_by_dir.get(&dir) {
            let _ = cache.save(&dir);
        }
    }

    if indexed > 0 {
        // A created file is placed in its project (specification 14 §7.6).
        state.refresh_project_layout();
    }
    let mut diagnostics_refresh = indexed > 0 || removed > 0;
    if diagnostics_refresh {
        client
            .log_message(
                MessageType::INFO,
                format!("Workspace update: indexed={indexed} removed={removed}"),
            )
            .await;
    }

    if config_changed {
        client
            .log_message(
                MessageType::INFO,
                "Workspace config changed; reindexing".to_string(),
            )
            .await;
        index_workspace_background_with_refresh(client.clone(), Arc::clone(state));
        diagnostics_refresh = false;
    }

    if diagnostics_refresh {
        refresh_diagnostics(client, state).await;
    }
}
