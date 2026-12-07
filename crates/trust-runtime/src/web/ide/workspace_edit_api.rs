use super::*;

/// The longest save id that a save may carry (specification 11, "Unified Web IDE editor save
/// contract").
const MAX_SAVE_ID_BYTES: usize = 64;

impl WebIdeState {
    /// Refuses a request whose session is unknown or expired before the request looks at a project
    /// file, so that its answer says nothing about the project's files (specification 11, 6.9.7).
    /// The request checks the session again when it takes the state's lock.
    fn check_session_before_files(&self, session_token: &str) -> Result<(), IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_session(&mut guard, session_token, now)
            .map(|_| ())
    }

    pub fn open_source(
        &self,
        session_token: &str,
        path: &str,
    ) -> Result<IdeFileSnapshot, IdeError> {
        self.check_session_before_files(session_token)?;
        let normalized = normalize_workspace_file_path(path)?;
        let source_path = self.resolve_source_path(&normalized)?;
        let disk_content = read_source_with_limit(&source_path, self.limits.max_file_bytes)?;

        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        let role = {
            let session = self.ensure_session(&mut guard, session_token, now)?;
            session.open_paths.insert(normalized.clone());
            session.role
        };

        let entry = guard
            .documents
            .entry(normalized.clone())
            .or_insert_with(|| IdeDocumentEntry {
                content: disk_content.clone(),
                version: 1,
                opened_by: BTreeSet::new(),
                last_save: None,
            });
        if entry.content != disk_content {
            entry.content = disk_content.clone();
            entry.version = entry.version.saturating_add(1);
        }
        entry.opened_by.insert(session_token.to_string());

        let content = if super::super::io_secrets::is_io_config(&source_path) {
            super::super::io_secrets::redact(&disk_content).map_err(|_| {
                IdeError::new(IdeErrorKind::InvalidInput, "invalid I/O configuration")
            })?
        } else {
            disk_content
        };
        Ok(IdeFileSnapshot {
            path: normalized,
            content,
            version: entry.version,
            read_only: !matches!(role, IdeRole::Editor),
        })
    }

    /// Writes `content` to the file `path` when the file is still at `expected_version`. A save
    /// whose version the file has passed is refused as a conflict, unless the file's last change
    /// was the write of the save `save_id` and the file still holds its text: a save whose answer
    /// was lost, sent again, is answered with the version that it wrote, and nothing is written
    /// (specification 11, "Unified Web IDE editor save contract"; RFC 9110, 13.1.1).
    pub fn apply_source(
        &self,
        session_token: &str,
        path: &str,
        expected_version: u64,
        save_id: Option<&str>,
        content: String,
        write_enabled: bool,
    ) -> Result<IdeWriteResult, IdeError> {
        if !write_enabled {
            return Err(IdeError::new(
                IdeErrorKind::Forbidden,
                "web IDE authoring is disabled in current runtime mode",
            ));
        }
        if save_id.is_some_and(|id| id.is_empty() || id.len() > MAX_SAVE_ID_BYTES) {
            return Err(IdeError::new(
                IdeErrorKind::InvalidInput,
                format!("save id must be 1 to {MAX_SAVE_ID_BYTES} bytes"),
            ));
        }
        if content.len() > self.limits.max_file_bytes {
            return Err(IdeError::new(
                IdeErrorKind::TooLarge,
                format!(
                    "payload exceeds limit ({} > {} bytes)",
                    content.len(),
                    self.limits.max_file_bytes
                ),
            ));
        }

        self.check_session_before_files(session_token)?;
        let normalized = normalize_workspace_file_path(path)?;
        let source_path = self.resolve_source_path(&normalized)?;
        // A write reads the file's current text as the IDE opens it, so it changes nothing in a
        // file that the IDE does not open (specification 11, 6.8.1e).
        let disk_content = read_source_with_limit(&source_path, self.limits.max_file_bytes)?;

        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        let role = {
            let session = self.ensure_session(&mut guard, session_token, now)?;
            session.open_paths.insert(normalized.clone());
            session.role
        };
        if !matches!(role, IdeRole::Editor) {
            return Err(IdeError::new(
                IdeErrorKind::Forbidden,
                "session role does not allow edits",
            ));
        }

        let next_version = {
            let entry = guard
                .documents
                .entry(normalized.clone())
                .or_insert_with(|| IdeDocumentEntry {
                    content: disk_content.clone(),
                    version: 1,
                    opened_by: BTreeSet::new(),
                    last_save: None,
                });
            if entry.content != disk_content {
                entry.content = disk_content;
                entry.version = entry.version.saturating_add(1);
            }
            let restored = if super::super::io_secrets::is_io_config(&source_path) {
                super::super::io_secrets::restore(&content, &entry.content).map_err(|_| {
                    IdeError::new(
                        IdeErrorKind::InvalidInput,
                        "invalid I/O configuration or missing stored secret",
                    )
                })
            } else {
                Ok(content)
            };
            if entry.version != expected_version {
                let written = save_id.is_some_and(|id| {
                    entry
                        .last_save
                        .as_ref()
                        .is_some_and(|(last, version)| last == id && *version == entry.version)
                }) && restored.as_ref().is_ok_and(|text| *text == entry.content);
                if !written {
                    return Err(IdeError::conflict(entry.version));
                }
                entry.opened_by.insert(session_token.to_string());
                return Ok(IdeWriteResult {
                    path: normalized,
                    version: entry.version,
                });
            }

            let content = restored?;
            std::fs::write(&source_path, &content).map_err(|err| {
                IdeError::new(IdeErrorKind::Internal, format!("write failed: {err}"))
            })?;

            entry.content = content;
            entry.version = entry.version.saturating_add(1);
            entry.last_save = save_id.map(|id| (id.to_string(), entry.version));
            entry.opened_by.insert(session_token.to_string());
            entry.version
        };
        self.record_fs_audit_event(
            &mut guard,
            session_token,
            "write_file",
            normalized.as_str(),
            now,
        );
        guard.analysis_cache.clear();

        Ok(IdeWriteResult {
            path: normalized,
            version: next_version,
        })
    }

    pub fn format_source(
        &self,
        session_token: &str,
        path: &str,
        content: Option<String>,
    ) -> Result<IdeFormatResult, IdeError> {
        let normalized = normalize_source_path(path)?;
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        let _ = self.ensure_session(&mut guard, session_token, now)?;
        drop(guard);

        let current = if let Some(content) = content {
            content
        } else {
            let source_path = self.resolve_source_path(&normalized)?;
            read_source_with_limit(&source_path, self.limits.max_file_bytes)?
        };
        if current.len() > self.limits.max_file_bytes {
            return Err(IdeError::new(
                IdeErrorKind::TooLarge,
                format!(
                    "source file exceeds limit ({} > {} bytes)",
                    current.len(),
                    self.limits.max_file_bytes
                ),
            ));
        }
        let formatted = format_structured_text_document(current.as_str());
        let changed = formatted != current;
        Ok(IdeFormatResult {
            path: normalized,
            content: formatted,
            changed,
        })
    }

    /// `text` without `key` in the table `section`, for a valid session. The settings panel uses it
    /// to return an optional runtime.toml setting to its default, such as an empty Control
    /// Endpoint field, which leaves the platform default (spec 11, section 6.8.0a). Nothing is
    /// written; the panel saves the text through its usual path.
    pub fn remove_runtime_toml_key(
        &self,
        session_token: &str,
        text: &str,
        section: &str,
        key: &str,
    ) -> Result<String, IdeError> {
        self.check_runtime_toml_edit(session_token, text)?;
        crate::config::remove_runtime_toml_key(text, section, key)
            .map_err(|error| IdeError::new(IdeErrorKind::InvalidInput, error.to_string()))
    }

    /// `text` with the values of `set` written at their keys and the keys of `remove` removed, for
    /// a valid session, when the result is a valid `runtime.toml`; every other line and comment is
    /// kept. The Hardware tab saves a communication link's fields this way (specification 11,
    /// "Unified Web IDE hardware and settings interaction contract"). Nothing is written; the tab
    /// saves the text through its usual path, with the revision or version that it read.
    pub fn edit_runtime_toml_keys(
        &self,
        session_token: &str,
        text: &str,
        set: &[crate::config::RuntimeTomlValue],
        remove: &[crate::config::RuntimeTomlKey],
    ) -> Result<String, IdeError> {
        self.check_runtime_toml_edit(session_token, text)?;
        let edited = crate::config::edit_runtime_toml_keys(text, set, remove)
            .map_err(|error| IdeError::new(IdeErrorKind::InvalidInput, error.to_string()))?;
        crate::config::validate_runtime_toml_text(&edited).map_err(|error| {
            IdeError::new(
                IdeErrorKind::InvalidInput,
                format!("the edited runtime.toml is not valid: {error}"),
            )
        })?;
        Ok(edited)
    }

    /// Refuses a `runtime.toml` edit without a valid session, or of a text over the file limit.
    fn check_runtime_toml_edit(&self, session_token: &str, text: &str) -> Result<(), IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        let _ = self.ensure_session(&mut guard, session_token, now)?;
        drop(guard);
        if text.len() > self.limits.max_file_bytes {
            return Err(IdeError::new(
                IdeErrorKind::TooLarge,
                format!(
                    "runtime.toml exceeds limit ({} > {} bytes)",
                    text.len(),
                    self.limits.max_file_bytes
                ),
            ));
        }
        Ok(())
    }
}
