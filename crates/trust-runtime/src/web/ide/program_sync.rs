//! The web IDE's sync status: whether the connected runtime runs the active project's sources, and
//! which of its files differ when it does not (specification 11, "Unified Web IDE program sync
//! contract"). The browser asks the runtime `program.sources` (specification 34 §11.2) and forwards
//! the result here with the open tabs' unsaved texts; it compares nothing itself.

use sha2::{Digest, Sha256};

use super::*;
use crate::harness::SourceFile;

/// The body of `POST /api/ide/sync-status`.
#[derive(Debug, Deserialize)]
pub(crate) struct IdeSyncRequest {
    /// The runtime's `program.sources` result, `None` when the runtime did not answer the request.
    program_sources: Option<ProgramSources>,
    /// The text of each open tab with unsaved changes.
    #[serde(default)]
    unsaved: Vec<UnsavedSource>,
}

/// The result of `program.sources`: `program` is `None` while the runtime holds no program.
#[derive(Debug, Deserialize)]
struct ProgramSources {
    program: Option<ProgramFiles>,
}

/// The sources of the runtime's program, as hexadecimal digits: the hash of them all that its
/// image's header carries (specification 44 §5.2), and each file by its label with the SHA-256 of
/// the text its image holds, `None` for a file without one (§5.3).
#[derive(Debug, Deserialize)]
struct ProgramFiles {
    source_sha256: String,
    files: Vec<ProgramFile>,
}

/// One file of the runtime's program.
#[derive(Debug, Deserialize)]
struct ProgramFile {
    label: String,
    sha256: Option<String>,
}

/// The unsaved text of an open tab, by the tab's path in the project.
#[derive(Debug, Deserialize)]
struct UnsavedSource {
    path: String,
    content: String,
}

/// The answer of `POST /api/ide/sync-status`.
#[derive(Debug, Serialize)]
pub(crate) struct IdeSyncStatus {
    state: SyncState,
    /// The files that differ, sorted by path.
    changed: Vec<ChangedSource>,
    /// Whether `changed` names every file that differs: false when the program holds no text of a
    /// file that the project also has, whose difference then cannot be told.
    complete: bool,
}

/// The project's sources against the runtime's program.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum SyncState {
    /// The program was built from the project's sources.
    InSync,
    /// The program was built from other sources.
    Modified,
    /// The runtime holds no program.
    NotDeployed,
    /// The runtime did not answer `program.sources`.
    Unknown,
}

/// A file that differs between the project and the runtime's program.
#[derive(Debug, Serialize)]
struct ChangedSource {
    path: String,
    change: SourceChange,
}

/// How a file differs.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum SourceChange {
    /// A file of both whose text differs.
    Modified,
    /// A source of the project that the program lacks.
    Added,
    /// A file of the program that the project lacks.
    Removed,
}

impl IdeSyncStatus {
    /// `state` without files to name.
    fn without_files(state: SyncState) -> Self {
        Self {
            state,
            changed: Vec::new(),
            complete: true,
        }
    }
}

impl WebIdeState {
    /// The sync status of the active project with the runtime's program of `request`, for a session
    /// of either role: the project's sources as its build collects and labels them (specification
    /// 44 §5.3), each open tab's unsaved text in place of its saved file's.
    ///
    /// # Errors
    ///
    /// The session is unknown or expired, an unsaved text is longer than a file may be, or the
    /// project's sources cannot be read.
    pub(crate) fn sync_status(
        &self,
        session_token: &str,
        request: IdeSyncRequest,
    ) -> Result<IdeSyncStatus, IdeError> {
        let now = (self.now)();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| IdeError::new(IdeErrorKind::Internal, "session state lock poisoned"))?;
        self.ensure_session(&mut guard, session_token, now)?;
        drop(guard);

        if let Some(unsaved) = request
            .unsaved
            .iter()
            .find(|unsaved| unsaved.content.len() > self.limits.max_file_bytes)
        {
            return Err(IdeError::new(
                IdeErrorKind::TooLarge,
                format!(
                    "unsaved text of {} exceeds limit ({} > {} bytes)",
                    unsaved.path,
                    unsaved.content.len(),
                    self.limits.max_file_bytes
                ),
            ));
        }
        let Some(program_sources) = request.program_sources else {
            return Ok(IdeSyncStatus::without_files(SyncState::Unknown));
        };
        let Some(program) = program_sources.program else {
            return Ok(IdeSyncStatus::without_files(SyncState::NotDeployed));
        };
        let root = self.workspace_root()?;
        let mut sources = crate::bundle_builder::collect_project_sources_labelled(&root, &[])
            .map_err(|error| {
                IdeError::new(
                    IdeErrorKind::NotFound,
                    format!("project sources unavailable: {error:#}"),
                )
            })?;
        for unsaved in request.unsaved {
            if let Some(source) = sources
                .iter_mut()
                .find(|source| source.path.as_deref() == Some(unsaved.path.as_str()))
            {
                source.text = unsaved.content;
            }
        }
        Ok(compare(&sources, &program))
    }
}

/// The sync status of the labelled `sources` with `program`: in sync when the hash of the sources
/// (specification 44 §5.2) is the program's, else modified, with each file that differs.
fn compare(sources: &[SourceFile], program: &ProgramFiles) -> IdeSyncStatus {
    if hex::encode(crate::native::sources_hash(sources))
        .eq_ignore_ascii_case(&program.source_sha256)
    {
        return IdeSyncStatus::without_files(SyncState::InSync);
    }
    let deployed: BTreeMap<&str, Option<&str>> = program
        .files
        .iter()
        .map(|file| (file.label.as_str(), file.sha256.as_deref()))
        .collect();
    let mut changed = BTreeMap::new();
    let mut complete = true;
    for source in sources {
        match deployed.get(label(source)) {
            None => {
                changed.insert(label(source), SourceChange::Added);
            }
            Some(None) => complete = false,
            Some(Some(sha256)) => {
                if !hex::encode(Sha256::digest(source.text.as_bytes())).eq_ignore_ascii_case(sha256)
                {
                    changed.insert(label(source), SourceChange::Modified);
                }
            }
        }
    }
    let labels: BTreeSet<&str> = sources.iter().map(label).collect();
    for &file in deployed.keys() {
        if !labels.contains(file) {
            changed.insert(file, SourceChange::Removed);
        }
    }
    IdeSyncStatus {
        state: SyncState::Modified,
        changed: changed
            .into_iter()
            .map(|(path, change)| ChangedSource {
                path: path.to_owned(),
                change,
            })
            .collect(),
        complete,
    }
}

/// The label of `source`, which the build gives every project source (specification 44 §5.3).
fn label(source: &SourceFile) -> &str {
    source.path.as_deref().unwrap_or_default()
}

#[cfg(test)]
mod tests;
