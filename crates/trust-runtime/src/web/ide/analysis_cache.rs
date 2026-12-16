use super::*;

impl WebIdeState {
    pub(super) fn ensure_analysis_cache(
        &self,
        guard: &mut IdeStateInner,
        session_token: &str,
        active_path: &str,
        content_override: Option<&str>,
    ) -> Result<(), IdeError> {
        let now = (self.now)();
        let _ = self.ensure_session(guard, session_token, now)?;
        let root = self.workspace_root()?;

        let cache_key = session_token.to_string();
        let mut cache = guard.analysis_cache.remove(&cache_key).unwrap_or_default();
        let result = (|| -> Result<(), IdeError> {
            // The project's vendor profile selects the language rules, as it does for the build
            // (specification 14: the runtime's web IDE takes the same rules); a misspelled one,
            // which the build refuses, is shown under the IEC rules.
            cache.engine.set_dialect(crate::harness::dialect_of(
                crate::native::conversion_profile(&root).unwrap_or_default(),
            ));
            let refresh_due = !cache.initialized
                || now >= cache.next_refresh_at_secs
                || !cache.docs.contains_key(active_path);
            let mut docs_changed = false;

            if refresh_due {
                let mut files = Vec::new();
                collect_source_files(&root, &PathBuf::new(), &mut files)?;
                files.sort();

                let mut seen = BTreeSet::new();
                for rel_path in files {
                    let normalized = normalize_source_path(&rel_path)?;
                    seen.insert(normalized.clone());
                    let disk_path = root.join(&normalized);
                    let fingerprint = match source_fingerprint(&disk_path) {
                        Ok(value) => value,
                        Err(error) => {
                            if normalized == active_path {
                                return Err(error);
                            }
                            if cache.docs.remove(&normalized).is_some() {
                                docs_changed = true;
                            }
                            cache.fingerprints.remove(&normalized);
                            guard.forget_document(&normalized);
                            continue;
                        }
                    };
                    let needs_reload = cache.fingerprints.get(&normalized).copied()
                        != Some(fingerprint)
                        || !cache.docs.contains_key(&normalized);

                    if needs_reload {
                        let text =
                            match read_source_with_limit(&disk_path, self.limits.max_file_bytes) {
                                Ok(value) => value,
                                Err(error) => {
                                    if normalized == active_path {
                                        return Err(error);
                                    }
                                    if cache.docs.remove(&normalized).is_some() {
                                        docs_changed = true;
                                    }
                                    cache.fingerprints.remove(&normalized);
                                    guard.forget_document(&normalized);
                                    continue;
                                }
                            };
                        if cache.docs.get(&normalized).map(String::as_str) != Some(text.as_str()) {
                            docs_changed = true;
                        }
                        cache.docs.insert(normalized.clone(), text.clone());
                        cache.fingerprints.insert(normalized.clone(), fingerprint);
                        Self::track_document(guard, session_token, &normalized, text);
                    } else if let Some(existing) = cache.docs.get(&normalized).cloned() {
                        Self::track_document(guard, session_token, &normalized, existing);
                    }
                }

                let stale_paths = cache
                    .docs
                    .keys()
                    .filter(|path| !seen.contains(*path))
                    .cloned()
                    .collect::<Vec<_>>();
                if !stale_paths.is_empty() {
                    docs_changed = true;
                }
                for stale in stale_paths {
                    cache.docs.remove(&stale);
                    cache.fingerprints.remove(&stale);
                    guard.forget_document(&stale);
                }

                cache.initialized = true;
                cache.next_refresh_at_secs =
                    now.saturating_add(ANALYSIS_CACHE_REFRESH_INTERVAL_SECS);
            }

            if let Some(override_text) = content_override
                && override_text.len() > self.limits.max_file_bytes
            {
                return Err(IdeError::new(
                    IdeErrorKind::TooLarge,
                    format!(
                        "source file exceeds limit ({} > {} bytes)",
                        override_text.len(),
                        self.limits.max_file_bytes
                    ),
                ));
            }
            let Some(saved) = cache.docs.get(active_path).cloned() else {
                return Err(IdeError::new(
                    IdeErrorKind::NotFound,
                    "analysis file not found in project context",
                ));
            };
            Self::track_document(guard, session_token, active_path, saved);

            // A request's text is the analysis's text of its own file for that request alone; the
            // other files are analysed as saved (specification 11, checklist G505).
            let engine_override =
                content_override.map(|text| (active_path.to_string(), text.to_string()));
            if docs_changed || !cache.engine_applied || cache.engine_override != engine_override {
                let documents = cache
                    .docs
                    .iter()
                    .map(|(path, text)| DocumentInput {
                        uri: format!("memory:///{path}"),
                        text: match &engine_override {
                            Some((override_path, override_text)) if override_path == path => {
                                override_text.clone()
                            }
                            _ => text.clone(),
                        },
                    })
                    .collect::<Vec<_>>();
                cache
                    .engine
                    .replace_documents(documents)
                    .map_err(map_analysis_error)?;
                cache.engine_applied = true;
                cache.engine_override = engine_override;
            }

            Ok(())
        })();
        guard.analysis_cache.insert(cache_key, cache);
        result
    }

    /// Tracks `path` for the session; a file that no session tracks yet starts at its first version
    /// (`document_versions`) with `saved`, its text as read from disk. The analysis never changes
    /// the text or the version of a tracked file: an open and a write compare it with the disk
    /// themselves, and a write moves the version (specification 11: "a successful write increments
    /// it"; checklist G505: a request's unsaved text moved it, so that the tab's next save was
    /// refused as a conflict).
    fn track_document(guard: &mut IdeStateInner, session_token: &str, path: &str, saved: String) {
        let first_version = guard.first_version(path);
        guard
            .documents
            .entry(path.to_string())
            .or_insert_with(|| IdeDocumentEntry {
                content: saved,
                version: first_version,
                opened_by: BTreeSet::new(),
                last_save: None,
            })
            .opened_by
            .insert(session_token.to_string());
    }

    pub(super) fn analysis_context(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
    ) -> Result<AnalysisContext, IdeError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.analysis_context_with_guard(
            &mut guard,
            session_token,
            path,
            content.as_deref(),
            UnreadableFile::LeaveOut,
        )
    }

    pub(super) fn analysis_context_for_all_files(
        &self,
        session_token: &str,
        content_override: Option<(&str, &str)>,
    ) -> Result<AnalysisContext, IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        let _ = self.ensure_session(&mut guard, session_token, now)?;
        let (requested, content) = content_override.unzip();
        self.build_analysis_context(
            &mut guard,
            session_token,
            requested,
            content,
            UnreadableFile::LeaveOut,
        )
    }

    /// The analysis of every source file of the project, each as saved but `requested`, which
    /// has `content` when the request carries its text. A project file that cannot be read, over
    /// the file limit or not UTF-8, is `unreadable`'s case; the requested file is always refused.
    fn build_analysis_context(
        &self,
        guard: &mut IdeStateInner,
        session_token: &str,
        requested: Option<&str>,
        content: Option<&str>,
        unreadable: UnreadableFile,
    ) -> Result<AnalysisContext, IdeError> {
        let root = self.workspace_root()?;
        let mut files = Vec::new();
        collect_source_files(&root, &PathBuf::new(), &mut files)?;
        files.sort();

        let mut db = trust_hir::Database::new();
        // The project's vendor profile selects the language rules, as it does for the build; a
        // misspelled one, which the build refuses, is shown under the IEC rules.
        db.set_dialect(crate::harness::dialect_of(
            crate::native::conversion_profile(&root).unwrap_or_default(),
        ));
        let mut file_id_by_path = BTreeMap::new();
        let mut path_by_file_id = HashMap::new();
        let mut text_by_file = HashMap::new();

        for (index, rel_path) in files.iter().enumerate() {
            let normalized = normalize_source_path(rel_path)?;
            let disk_path = self.resolve_source_path(&normalized)?;
            let is_requested = requested == Some(normalized.as_str());
            let saved = match read_source_with_limit(&disk_path, self.limits.max_file_bytes) {
                Ok(saved) => saved,
                Err(error) if is_requested => return Err(error),
                Err(_) if unreadable == UnreadableFile::LeaveOut => continue,
                Err(error) => {
                    return Err(IdeError::new(
                        error.kind(),
                        format!("{normalized} cannot be read: {error}"),
                    ));
                }
            };
            let text = match content {
                Some(content) if is_requested => content.to_string(),
                _ => saved.clone(),
            };
            if text.len() > self.limits.max_file_bytes {
                return Err(IdeError::new(
                    IdeErrorKind::TooLarge,
                    format!(
                        "source file exceeds limit ({} > {} bytes)",
                        text.len(),
                        self.limits.max_file_bytes
                    ),
                ));
            }
            let file_id = FileId(index as u32);
            db.set_source_text(file_id, text.clone());
            file_id_by_path.insert(normalized.clone(), file_id);
            path_by_file_id.insert(file_id, normalized.clone());
            text_by_file.insert(file_id, text);
            Self::track_document(guard, session_token, &normalized, saved);
        }

        Ok(AnalysisContext {
            db,
            file_id_by_path,
            path_by_file_id,
            text_by_file,
        })
    }

    pub(super) fn analysis_context_with_guard(
        &self,
        guard: &mut IdeStateInner,
        session_token: &str,
        path: &str,
        content: Option<&str>,
        unreadable: UnreadableFile,
    ) -> Result<AnalysisContext, IdeError> {
        let now = (self.now)();
        let _ = self.ensure_session(guard, session_token, now)?;
        self.build_analysis_context(guard, session_token, Some(path), content, unreadable)
    }
}

/// What the analysis of the whole project does with a project file other than the requested one
/// that it cannot read: one over the file limit or not UTF-8 (specification 11, 6.8.1e).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UnreadableFile {
    /// Go to definition, references and the symbol lists leave it out, as the session's analysis
    /// for diagnostics, hover and completion does.
    LeaveOut,
    /// Rename symbol refuses and names it: the file may name the symbol, and a rename without it
    /// would leave the old name there.
    Refuse,
}
