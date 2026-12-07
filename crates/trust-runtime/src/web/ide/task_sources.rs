//! Whether a task of the web IDE may start (specification 11, "Unified Web IDE task contract"). A
//! task runs on the saved files, so each open tab that still holds unsaved changes after the
//! browser saved it is compared with its file in the active project. The browser sends the tabs;
//! it decides nothing itself.

use super::*;

/// The body of `POST /api/ide/build`, `/api/ide/validate` and `/api/ide/test`.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct IdeTaskRequest {
    /// The text of each open tab that still holds unsaved changes.
    #[serde(default)]
    pub(crate) unsaved: Vec<UnsavedTab>,
}

/// The unsaved text of an open tab, by the tab's path in the project.
#[derive(Debug, Deserialize)]
pub(crate) struct UnsavedTab {
    path: String,
    content: String,
}

impl WebIdeState {
    /// Refuses a task while the text of one of the `unsaved` tabs is not its file's text in the
    /// active project, or its file does not exist: the task would run on the saved files, which are
    /// older than the tab shows.
    ///
    /// # Errors
    ///
    /// `Conflict` naming each such file, sorted; `TooLarge` for a text longer than a file may be;
    /// for a path that the IDE would not open, the error that opening it gives; `NotFound` without
    /// an active project.
    pub(crate) fn require_saved_tabs(&self, unsaved: &[UnsavedTab]) -> Result<(), IdeError> {
        if let Some(tab) = unsaved
            .iter()
            .find(|tab| tab.content.len() > self.limits.max_file_bytes)
        {
            return Err(IdeError::new(
                IdeErrorKind::TooLarge,
                format!(
                    "unsaved text of {} exceeds limit ({} > {} bytes)",
                    tab.path,
                    tab.content.len(),
                    self.limits.max_file_bytes
                ),
            ));
        }
        let mut differing = BTreeSet::new();
        for tab in unsaved {
            let normalized = normalize_workspace_file_path(&tab.path)?;
            let file = self.resolve_source_path(&normalized)?;
            if std::fs::read(&file).ok().as_deref() != Some(tab.content.as_bytes()) {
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
                "{} open {tabs} {hold} changes that are not saved: {}; the task runs on the saved \
                 files, so save or undo them first",
                differing.len(),
                differing.into_iter().collect::<Vec<_>>().join(", ")
            ),
        ))
    }
}

#[cfg(test)]
mod tests;
