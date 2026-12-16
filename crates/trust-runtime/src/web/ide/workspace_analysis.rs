use super::*;

impl WebIdeState {
    pub fn definition(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
        position: Position,
    ) -> Result<Option<IdeLocation>, IdeError> {
        let normalized = normalize_source_path(path)?;
        let context = self.analysis_context(session_token, &normalized, content)?;
        let Some(file_id) = context.file_id_by_path.get(&normalized).copied() else {
            return Err(IdeError::new(
                IdeErrorKind::NotFound,
                "analysis file not found in project context",
            ));
        };
        let Some(source) = context.text_by_file.get(&file_id) else {
            return Err(IdeError::new(
                IdeErrorKind::Internal,
                "analysis source unavailable",
            ));
        };
        let offset = position_to_text_size(source, &position);
        let result = trust_ide::goto_definition(&context.db, file_id, offset);
        Ok(result.and_then(|def| map_definition_location(&context, def)))
    }

    pub fn references(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
        position: Position,
        include_declaration: bool,
    ) -> Result<Vec<IdeReference>, IdeError> {
        let normalized = normalize_source_path(path)?;
        let context = self.analysis_context(session_token, &normalized, content)?;
        let Some(file_id) = context.file_id_by_path.get(&normalized).copied() else {
            return Err(IdeError::new(
                IdeErrorKind::NotFound,
                "analysis file not found in project context",
            ));
        };
        let Some(source) = context.text_by_file.get(&file_id) else {
            return Err(IdeError::new(
                IdeErrorKind::Internal,
                "analysis source unavailable",
            ));
        };
        let offset = position_to_text_size(source, &position);
        let references = trust_ide::find_references(
            &context.db,
            file_id,
            offset,
            trust_ide::FindReferencesOptions {
                include_declaration,
            },
        );
        Ok(references
            .into_iter()
            .filter_map(|reference| map_reference_location(&context, reference))
            .collect())
    }

    /// Renames the symbol at `position` of `path` to `new_name` in every source file of the
    /// project, as the files are saved, and writes each file that changes with a new version. A
    /// rename that the analysis refuses writes nothing and names the reason (specification 11,
    /// 6.8.1e; specification 14, 6.4.1 "Rename Conflict Safety").
    pub fn rename_symbol(
        &self,
        session_token: &str,
        path: &str,
        position: Position,
        new_name: &str,
        write_enabled: bool,
    ) -> Result<IdeRenameResult, IdeError> {
        if !write_enabled {
            return Err(IdeError::new(
                IdeErrorKind::Forbidden,
                "web IDE authoring is disabled in current runtime mode",
            ));
        }
        let normalized = normalize_source_path(path)?;

        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_editor_session(&mut guard, session_token, now)?;

        let context = self.analysis_context_with_guard(
            &mut guard,
            session_token,
            &normalized,
            None,
            UnreadableFile::Refuse,
        )?;
        let Some(file_id) = context.file_id_by_path.get(&normalized).copied() else {
            return Err(IdeError::new(
                IdeErrorKind::NotFound,
                "analysis file not found in project context",
            ));
        };
        let Some(source) = context.text_by_file.get(&file_id) else {
            return Err(IdeError::new(
                IdeErrorKind::Internal,
                "analysis source unavailable",
            ));
        };
        let offset = position_to_text_size(source, &position);
        let rename_result =
            trust_ide::rename::rename_checked(&context.db, file_id, offset, new_name)
                .map_err(|reason| IdeError::new(IdeErrorKind::InvalidInput, reason.to_string()))?;

        // Every file's new text is checked before the first is written, so that a refused rename
        // changes no file (specification 14, 6.4.1: "Rename is atomic and fail-closed"). A file
        // whose text the rename leaves as it is, as a rename to the symbol's own name does, is not
        // written, and only the places whose text changes count.
        let mut planned = Vec::new();
        let mut edit_count = 0;
        for (file_id, edits) in &rename_result.edits {
            let Some(path) = context.path_by_file_id.get(file_id) else {
                continue;
            };
            let original = context
                .text_by_file
                .get(file_id)
                .cloned()
                .unwrap_or_default();
            let updated = apply_text_edits(&original, edits)?;
            if updated == original {
                continue;
            }
            if updated.len() > self.limits.max_file_bytes {
                return Err(IdeError::new(
                    IdeErrorKind::TooLarge,
                    format!(
                        "rename result exceeds file limit ({} > {} bytes)",
                        updated.len(),
                        self.limits.max_file_bytes
                    ),
                ));
            }
            edit_count += edits
                .iter()
                .filter(|edit| {
                    let range = usize::from(edit.range.start())..usize::from(edit.range.end());
                    original.get(range) != Some(edit.new_text.as_str())
                })
                .count();
            planned.push(RenameWrite {
                disk_path: self.resolve_source_path(path)?,
                path: path.clone(),
                original,
                updated,
            });
        }
        // The files are written, and answered, in the order of their paths. Each session's analysis
        // reads them again, also after a write that fails part of the way.
        planned.sort_by(|a, b| a.path.cmp(&b.path));
        guard.analysis_cache.clear();
        write_all_or_put_back(&planned)?;

        // Every file is written: each takes its new version.
        let mut changed = Vec::new();
        for write in planned {
            let version = {
                let first_version = guard.first_version(&write.path);
                let entry = guard
                    .documents
                    .entry(write.path.clone())
                    .or_insert_with(|| IdeDocumentEntry {
                        content: write.updated.clone(),
                        version: first_version,
                        opened_by: BTreeSet::new(),
                        last_save: None,
                    });
                entry.content = write.updated;
                entry.version = entry.version.saturating_add(1);
                entry.version
            };
            self.record_fs_audit_event(
                &mut guard,
                session_token,
                "rename_symbol_write",
                write.path.as_str(),
                now,
            );
            changed.push(IdeWriteResult {
                path: write.path,
                version,
            });
        }

        Ok(IdeRenameResult {
            edit_count,
            changed_files: changed,
        })
    }

    pub fn workspace_search(
        &self,
        session_token: &str,
        query: &str,
        include_glob: Option<&str>,
        exclude_glob: Option<&str>,
        limit: usize,
    ) -> Result<Vec<IdeSearchHit>, IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_session(&mut guard, session_token, now)?;
        drop(guard);

        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let needle = trimmed.to_ascii_lowercase();
        let include = compile_glob_pattern(include_glob, "include")?;
        let exclude = compile_glob_pattern(exclude_glob, "exclude")?;
        let root = self.workspace_root()?;
        let mut paths = Vec::new();
        collect_workspace_files(&root, &PathBuf::new(), &mut paths)?;
        paths.sort();

        let mut hits = Vec::new();
        for path in paths {
            if include
                .as_ref()
                .is_some_and(|pattern| !pattern.matches(path.as_str()))
            {
                continue;
            }
            if exclude
                .as_ref()
                .is_some_and(|pattern| pattern.matches(path.as_str()))
            {
                continue;
            }
            // Search passes over a file that the IDE does not open (specification 11, 6.8.1e).
            let source = read_source_with_limit(&root.join(&path), self.limits.max_file_bytes)
                .unwrap_or_default();
            for (line_idx, line) in source.lines().enumerate() {
                if line.to_ascii_lowercase().contains(&needle) {
                    let byte_idx = line.to_ascii_lowercase().find(&needle).unwrap_or(0);
                    hits.push(IdeSearchHit {
                        path: path.clone(),
                        line: line_idx as u32,
                        character: byte_idx as u32,
                        preview: line.trim().to_string(),
                    });
                    if hits.len() >= limit {
                        return Ok(hits);
                    }
                }
            }
        }
        Ok(hits)
    }

    pub fn workspace_symbols(
        &self,
        session_token: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<IdeSymbolHit>, IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_session(&mut guard, session_token, now)?;
        drop(guard);

        let context = self.analysis_context_for_all_files(session_token, None)?;
        Ok(extract_symbol_hits(&context, None, query, limit))
    }

    pub fn file_symbols(
        &self,
        session_token: &str,
        path: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<IdeSymbolHit>, IdeError> {
        let normalized = normalize_source_path(path)?;
        let context = self.analysis_context(session_token, &normalized, None)?;
        Ok(extract_symbol_hits(
            &context,
            Some(&normalized),
            query,
            limit,
        ))
    }

    pub fn diagnostics(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
    ) -> Result<Vec<DiagnosticItem>, IdeError> {
        let normalized = normalize_source_path(path)?;
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_analysis_cache(&mut guard, session_token, &normalized, content.as_deref())?;
        let uri = format!("memory:///{normalized}");
        let entry = guard.analysis_cache.get_mut(session_token).ok_or_else(|| {
            IdeError::new(IdeErrorKind::Internal, "analysis cache missing for session")
        })?;
        entry.engine.diagnostics(&uri).map_err(map_analysis_error)
    }

    pub fn hover(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
        position: Position,
    ) -> Result<Option<HoverItem>, IdeError> {
        let normalized = normalize_source_path(path)?;
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_analysis_cache(&mut guard, session_token, &normalized, content.as_deref())?;
        let uri = format!("memory:///{normalized}");
        let entry = guard.analysis_cache.get_mut(session_token).ok_or_else(|| {
            IdeError::new(IdeErrorKind::Internal, "analysis cache missing for session")
        })?;
        entry
            .engine
            .hover(HoverRequest { uri, position })
            .map_err(map_analysis_error)
    }

    pub fn completion(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
        position: Position,
        limit: Option<u32>,
    ) -> Result<Vec<CompletionItem>, IdeError> {
        let normalized = normalize_source_path(path)?;
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_analysis_cache(&mut guard, session_token, &normalized, content.as_deref())?;
        let uri = format!("memory:///{normalized}");
        let entry = guard.analysis_cache.get_mut(session_token).ok_or_else(|| {
            IdeError::new(IdeErrorKind::Internal, "analysis cache missing for session")
        })?;
        // The relevance follows the text that the request analysed: its own, or the saved one.
        let active_text = content
            .or_else(|| entry.docs.get(&normalized).cloned())
            .unwrap_or_default();
        let mut result = entry
            .engine
            .completion(CompletionRequest {
                uri,
                position: position.clone(),
                limit,
            })
            .map_err(map_analysis_error)?;
        apply_completion_relevance_contract(&mut result, &active_text, position, limit);
        Ok(result)
    }

    /// The places of `path` that name the symbol at `position`, its declaration among them, each
    /// marked as a read or a write, in the order of the text; the session's analysis of the
    /// project, with `content` as the text of `path` when it is given (specification 11, checklist
    /// G505).
    pub fn document_highlight(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
        position: Position,
    ) -> Result<Vec<DocumentHighlightItem>, IdeError> {
        let normalized = normalize_source_path(path)?;
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_analysis_cache(&mut guard, session_token, &normalized, content.as_deref())?;
        let uri = format!("memory:///{normalized}");
        let entry = guard.analysis_cache.get_mut(session_token).ok_or_else(|| {
            IdeError::new(IdeErrorKind::Internal, "analysis cache missing for session")
        })?;
        entry
            .engine
            .document_highlight(DocumentHighlightRequest { uri, position })
            .map_err(map_analysis_error)
    }
}

/// One file that a rename writes: its project path and the path on disk, its text as the analysis
/// read it and its renamed text.
struct RenameWrite {
    path: String,
    disk_path: PathBuf,
    original: String,
    updated: String,
}

/// Writes each of `writes` in turn. A write that fails puts back the files written before it, and
/// the failed file if the write changed it, as they were, so that the rename changes no file
/// (specification 14, 6.4.1: "Rename is atomic and fail-closed"); the error names the failed file
/// and says whether every file was put back.
fn write_all_or_put_back(writes: &[RenameWrite]) -> Result<(), IdeError> {
    for (index, write) in writes.iter().enumerate() {
        let Err(error) = std::fs::write(&write.disk_path, &write.updated) else {
            continue;
        };
        let not_put_back: Vec<&str> = writes[..=index]
            .iter()
            .filter(|done| {
                let unchanged = std::fs::read_to_string(&done.disk_path)
                    .is_ok_and(|text| text == done.original);
                !unchanged && std::fs::write(&done.disk_path, &done.original).is_err()
            })
            .map(|done| done.path.as_str())
            .collect();
        let outcome = if not_put_back.is_empty() {
            "no file was changed".to_string()
        } else {
            format!("{} could not be put back", not_put_back.join(", "))
        };
        return Err(IdeError::new(
            IdeErrorKind::Internal,
            format!("rename write failed for {}: {error}; {outcome}", write.path),
        ));
    }
    Ok(())
}
