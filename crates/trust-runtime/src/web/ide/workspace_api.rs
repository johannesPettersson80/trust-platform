use super::*;

impl WebIdeState {
    pub fn list_sources(&self, session_token: &str) -> Result<Vec<String>, IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_session(&mut guard, session_token, now)?;
        drop(guard);

        let root = self.workspace_root()?;
        let mut list = Vec::new();
        collect_workspace_files(&root, &PathBuf::new(), &mut list)?;
        list.sort();
        Ok(list)
    }

    pub fn list_tree(&self, session_token: &str) -> Result<Vec<IdeTreeNode>, IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_session(&mut guard, session_token, now)?;
        drop(guard);

        let root = self.workspace_root()?;
        let nodes = collect_workspace_tree(&root, &PathBuf::new())?;
        Ok(nodes)
    }

    pub fn require_editor_session(&self, session_token: &str) -> Result<(), IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        let _ = self.ensure_editor_session(&mut guard, session_token, now)?;
        Ok(())
    }

    pub fn create_entry(
        &self,
        session_token: &str,
        path: &str,
        is_directory: bool,
        content: Option<String>,
        write_enabled: bool,
    ) -> Result<IdeFsResult, IdeError> {
        if !write_enabled {
            return Err(IdeError::new(
                IdeErrorKind::Forbidden,
                "web IDE authoring is disabled in current runtime mode",
            ));
        }
        // The session first, so that the answer to another caller says nothing about the
        // project's files (specification 11, 6.9.7).
        self.check_session_before_files(session_token)?;

        let normalized = if is_directory {
            normalize_workspace_path(path, false)?
        } else {
            normalize_workspace_file_path(path)?
        };
        let resolved = self.resolve_workspace_path(&normalized)?;
        if resolved.exists() {
            return Err(IdeError::new(
                IdeErrorKind::Conflict,
                "target path already exists",
            ));
        }

        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_editor_session(&mut guard, session_token, now)?;

        if is_directory {
            std::fs::create_dir_all(&resolved).map_err(|err| {
                IdeError::new(IdeErrorKind::Internal, format!("mkdir failed: {err}"))
            })?;
            guard.analysis_cache.clear();
            self.record_fs_audit_event(
                &mut guard,
                session_token,
                "create_directory",
                normalized.as_str(),
                now,
            );
            return Ok(IdeFsResult {
                path: normalized,
                kind: "directory".to_string(),
                version: None,
            });
        }

        let payload = content.unwrap_or_default();
        if payload.len() > self.limits.max_file_bytes {
            return Err(IdeError::new(
                IdeErrorKind::TooLarge,
                format!(
                    "payload exceeds limit ({} > {} bytes)",
                    payload.len(),
                    self.limits.max_file_bytes
                ),
            ));
        }

        let payload = if super::super::io_secrets::is_io_config(&resolved) {
            super::super::io_secrets::restore(&payload, "").map_err(|_| {
                IdeError::new(
                    IdeErrorKind::InvalidInput,
                    "invalid I/O configuration or missing stored secret",
                )
            })?
        } else {
            payload
        };
        if let Some(parent) = resolved.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                IdeError::new(
                    IdeErrorKind::Internal,
                    format!("create parent directory failed: {err}"),
                )
            })?;
        }
        write_new_file(&resolved, &payload)?;

        // A created file is a new file: a record that the IDE still holds for the path, of a file
        // deleted outside the IDE, takes a new version and forgets its last save (G518).
        let version = {
            let first_version = guard.first_version(&normalized);
            let entry = guard
                .documents
                .entry(normalized.clone())
                .and_modify(|entry| {
                    entry.version = entry.version.saturating_add(1);
                    entry.last_save = None;
                })
                .or_insert_with(|| IdeDocumentEntry {
                    content: payload.clone(),
                    version: first_version,
                    opened_by: BTreeSet::new(),
                    last_save: None,
                });
            entry.content = payload;
            entry.opened_by.insert(session_token.to_string());
            entry.version
        };
        self.record_fs_audit_event(
            &mut guard,
            session_token,
            "create_file",
            normalized.as_str(),
            now,
        );
        guard.analysis_cache.clear();

        Ok(IdeFsResult {
            path: normalized,
            kind: "file".to_string(),
            version: Some(version),
        })
    }

    pub fn rename_entry(
        &self,
        session_token: &str,
        path: &str,
        new_path: &str,
        write_enabled: bool,
    ) -> Result<IdeFsResult, IdeError> {
        if !write_enabled {
            return Err(IdeError::new(
                IdeErrorKind::Forbidden,
                "web IDE authoring is disabled in current runtime mode",
            ));
        }
        self.check_session_before_files(session_token)?;

        let old_norm = normalize_workspace_path(path, false)?;
        let new_norm = normalize_workspace_path(new_path, false)?;
        let old_resolved = self.resolve_workspace_path(&old_norm)?;
        let old_is_dir = old_resolved.is_dir();
        let new_resolved = self.resolve_workspace_path(&new_norm)?;
        if super::super::io_secrets::is_io_config(&old_resolved)
            && !super::super::io_secrets::is_io_config(&new_resolved)
        {
            return Err(IdeError::new(
                IdeErrorKind::Forbidden,
                "I/O configuration must retain its io.toml filename",
            ));
        }
        if !old_resolved.exists() {
            return Err(IdeError::new(
                IdeErrorKind::NotFound,
                "source path not found",
            ));
        }
        if new_resolved.exists() {
            return Err(IdeError::new(
                IdeErrorKind::Conflict,
                "target path already exists",
            ));
        }

        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_editor_session(&mut guard, session_token, now)?;

        // The destination's folders are made only for an Editor.
        if let Some(parent) = new_resolved.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                IdeError::new(
                    IdeErrorKind::Internal,
                    format!("create parent directory failed: {err}"),
                )
            })?;
        }
        std::fs::rename(&old_resolved, &new_resolved).map_err(|err| {
            IdeError::new(IdeErrorKind::Internal, format!("rename failed: {err}"))
        })?;

        if old_is_dir {
            let mut remapped_docs = Vec::new();
            for key in guard.documents.keys().cloned().collect::<Vec<_>>() {
                if key == old_norm || key.starts_with(&format!("{old_norm}/")) {
                    let suffix = key.strip_prefix(&old_norm).unwrap_or_default();
                    let mapped = format!("{new_norm}{suffix}");
                    remapped_docs.push((key, mapped));
                }
            }
            for (old_key, mapped) in remapped_docs {
                guard.move_document(&old_key, &mapped);
            }
            for session in guard.sessions.values_mut() {
                let mut remapped = BTreeSet::new();
                for path in &session.open_paths {
                    if path == &old_norm || path.starts_with(&format!("{old_norm}/")) {
                        let suffix = path.strip_prefix(&old_norm).unwrap_or_default();
                        remapped.insert(format!("{new_norm}{suffix}"));
                    } else {
                        remapped.insert(path.clone());
                    }
                }
                session.open_paths = remapped;
            }
        } else {
            guard.move_document(&old_norm, &new_norm);
            for session in guard.sessions.values_mut() {
                if session.open_paths.remove(&old_norm) {
                    session.open_paths.insert(new_norm.clone());
                }
            }
        }

        guard.analysis_cache.clear();
        self.record_fs_audit_event(
            &mut guard,
            session_token,
            "rename_path",
            format!("{old_norm} -> {new_norm}").as_str(),
            now,
        );

        Ok(IdeFsResult {
            path: new_norm,
            kind: if old_is_dir {
                "directory".to_string()
            } else {
                "file".to_string()
            },
            version: None,
        })
    }

    pub fn delete_entry(
        &self,
        session_token: &str,
        path: &str,
        write_enabled: bool,
    ) -> Result<IdeFsResult, IdeError> {
        if !write_enabled {
            return Err(IdeError::new(
                IdeErrorKind::Forbidden,
                "web IDE authoring is disabled in current runtime mode",
            ));
        }
        self.check_session_before_files(session_token)?;
        let normalized = normalize_workspace_path(path, false)?;
        let resolved = self.resolve_workspace_path(&normalized)?;
        if !resolved.exists() {
            return Err(IdeError::new(
                IdeErrorKind::NotFound,
                "source path not found",
            ));
        }
        let is_dir = resolved.is_dir();

        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_editor_session(&mut guard, session_token, now)?;

        if is_dir {
            std::fs::remove_dir_all(&resolved).map_err(|err| {
                IdeError::new(
                    IdeErrorKind::Internal,
                    format!("delete directory failed: {err}"),
                )
            })?;
        } else {
            std::fs::remove_file(&resolved).map_err(|err| {
                IdeError::new(IdeErrorKind::Internal, format!("delete file failed: {err}"))
            })?;
        }

        if is_dir {
            for key in guard.documents.keys().cloned().collect::<Vec<_>>() {
                if key == normalized || key.starts_with(&format!("{normalized}/")) {
                    guard.forget_document(&key);
                }
            }
            for session in guard.sessions.values_mut() {
                session.open_paths.retain(|open| {
                    !(open == &normalized || open.starts_with(&format!("{normalized}/")))
                });
            }
        } else {
            guard.forget_document(&normalized);
            for session in guard.sessions.values_mut() {
                session.open_paths.remove(&normalized);
            }
        }
        guard.analysis_cache.clear();
        self.record_fs_audit_event(
            &mut guard,
            session_token,
            "delete_path",
            normalized.as_str(),
            now,
        );

        Ok(IdeFsResult {
            path: normalized,
            kind: if is_dir {
                "directory".to_string()
            } else {
                "file".to_string()
            },
            version: None,
        })
    }
}

/// Writes `text` to the new file `path`. A file that is there, one that appeared after the create
/// looked, is refused and never written over (specification 11, 6.8.1e).
fn write_new_file(path: &Path, text: &str) -> Result<(), IdeError> {
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                IdeError::new(IdeErrorKind::Conflict, "target path already exists")
            } else {
                IdeError::new(IdeErrorKind::Internal, format!("create file failed: {err}"))
            }
        })?;
    file.write_all(text.as_bytes())
        .map_err(|err| IdeError::new(IdeErrorKind::Internal, format!("create file failed: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specification 11, 6.8.1e: "a create never writes over a file, not even one that appears
    /// while the create runs". The create's own write is refused as a conflict when a file is
    /// there by then, and the file keeps its text. Catches a write that creates or truncates, which
    /// passes every route test, because the create looked for the file just before.
    #[test]
    fn a_new_file_never_replaces_a_file_that_appeared_at_its_path() {
        let project = trust_test_support::unique_temp_path("trust-runtime-web-ide-write-new-file");
        std::fs::create_dir_all(&project).expect("make the project");
        let path = project.join("simulation.toml");
        std::fs::write(&path, "# made by another writer\n").expect("another writer");

        let refused = write_new_file(&path, "[simulation]\nseed = 7\n")
            .expect_err("a file that is there is never written over");

        assert_eq!(refused.status_code(), 409, "{refused}");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read the file"),
            "# made by another writer\n"
        );
        let _ = std::fs::remove_dir_all(project);
    }
}
