//! Whether a task of the web IDE may start (specification 11, "Unified Web IDE task contract"). A
//! task runs on the saved files, so each open tab that still holds unsaved changes after the
//! browser saved it is compared with what the IDE shows of its file in the task's project. The
//! browser sends the tabs; it decides nothing itself.

use super::super::io_secrets;
use super::*;

/// The body of `POST /api/ide/build`, `/api/ide/validate` and `/api/ide/test`.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct IdeTaskRequest {
    /// The text of each open tab that still holds unsaved changes.
    #[serde(default)]
    pub(crate) unsaved: Vec<UnsavedTab>,
}

/// The unsaved text of an open tab, by the tab's path in the project, as a task's request and the
/// sync status take it.
#[derive(Debug, Deserialize)]
pub(crate) struct UnsavedTab {
    pub(super) path: String,
    pub(super) content: String,
}

impl WebIdeState {
    /// Refuses unsaved texts that no save could write.
    ///
    /// # Errors
    ///
    /// `TooLarge` for the first of `unsaved` whose text is longer than a file may be.
    pub(super) fn require_texts_within_limit(
        &self,
        unsaved: &[UnsavedTab],
    ) -> Result<(), IdeError> {
        let Some(tab) = unsaved
            .iter()
            .find(|tab| tab.content.len() > self.limits.max_file_bytes)
        else {
            return Ok(());
        };
        Err(IdeError::new(
            IdeErrorKind::TooLarge,
            format!(
                "unsaved text of {} exceeds limit ({} > {} bytes)",
                tab.path,
                tab.content.len(),
                self.limits.max_file_bytes
            ),
        ))
    }

    /// Refuses a task of the project at `root` while the text of one of the `unsaved` tabs is not
    /// what the IDE shows of its file there, or its file does not exist: the task would run on the
    /// saved files, which are older than the tab shows.
    ///
    /// # Errors
    ///
    /// As [`Self::require_saved_tabs_for`], for "the task".
    pub(crate) fn require_saved_tabs(
        &self,
        root: &Path,
        unsaved: &[UnsavedTab],
    ) -> Result<(), IdeError> {
        self.require_saved_tabs_for(root, unsaved, "the task")
    }

    /// Refuses `action`, which runs on the saved files of the project at `root` (a task, or Rename
    /// symbol), while the text of one of the `unsaved` tabs is not what the IDE shows of its file
    /// there, or its file does not exist (specification 11, "Unified Web IDE task contract" and
    /// 6.8.1e).
    ///
    /// # Errors
    ///
    /// `Conflict` naming each such file once, sorted, and `action`; `TooLarge` for a text longer
    /// than a file may be; for a path that the IDE would not open, the error that opening it gives.
    pub(crate) fn require_saved_tabs_for(
        &self,
        root: &Path,
        unsaved: &[UnsavedTab],
        action: &str,
    ) -> Result<(), IdeError> {
        self.require_texts_within_limit(unsaved)?;
        let mut differing = BTreeSet::new();
        for tab in unsaved {
            let normalized = normalize_workspace_file_path(&tab.path)?;
            let file = Self::resolve_project_path(root, &normalized)?;
            if !shows_text(&file, &tab.content, self.limits.max_file_bytes) {
                differing.insert(normalized);
            }
        }
        if differing.is_empty() {
            return Ok(());
        }
        let (tabs, hold) = if differing.len() == 1 {
            ("tab", "holds")
        } else {
            ("tabs", "hold")
        };
        Err(IdeError::new(
            IdeErrorKind::Conflict,
            format!(
                "{} open {tabs} {hold} changes that are not saved: {}; {action} runs on the saved \
                 files, so save or undo them first",
                differing.len(),
                differing.into_iter().collect::<Vec<_>>().join(", ")
            ),
        ))
    }
}

/// Whether the IDE shows `text` for `file`, a file of the project.
fn shows_text(file: &Path, text: &str, max_file_bytes: usize) -> bool {
    if io_secrets::is_io_config(file) {
        // The IDE shows `io.toml` with each stored secret replaced (specification 11 §6.9.7), so
        // its tab is compared with that text, never with the secrets: a tab that holds a guess of
        // one is refused as any other text, whether the guess is right or not.
        return read_source_with_limit(file, max_file_bytes)
            .is_ok_and(|stored| io_secrets::redact(&stored).is_ok_and(|shown| shown == text));
    }
    std::fs::metadata(file).is_ok_and(|metadata| worth_reading(&metadata, text))
        && read_source_with_limit(file, text.len()).is_ok_and(|saved| saved == text)
}

/// Whether a file with `metadata` may hold `text`, and so is read to compare them: a regular file
/// whose size is the text's length. A request reads no more of the project's files than the texts
/// that it sends, and never waits in the read of a named pipe or a device.
fn worth_reading(metadata: &std::fs::Metadata, text: &str) -> bool {
    metadata.is_file() && metadata.len() == text.len() as u64
}

#[cfg(test)]
mod tests;
