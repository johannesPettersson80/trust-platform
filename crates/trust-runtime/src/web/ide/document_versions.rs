//! A file's version never repeats while the runtime runs (specification 11, 6.8.1e). When the IDE
//! forgets a path's record, because the file was deleted, renamed or moved away, vanished from the
//! disk or became unreadable, or another project was opened, the record's version stays as the
//! path's floor, and the path's next record starts above it. A tab that still holds a version of
//! the forgotten file is so refused as a conflict, never taken for a save of the file that is
//! there now (checklist G518).

use super::*;

impl IdeStateInner {
    /// The version that a new record of `path` starts at: 1, or one above every version that the
    /// path had before the IDE forgot it.
    pub(super) fn first_version(&self, path: &str) -> u64 {
        self.version_floors
            .get(path)
            .map_or(1, |floor| floor.saturating_add(1))
    }

    /// Forgets the record of `path`, keeping its version as the path's floor; the record, if the
    /// IDE held one.
    pub(super) fn forget_document(&mut self, path: &str) -> Option<IdeDocumentEntry> {
        let entry = self.documents.remove(path)?;
        let floor = self.version_floors.entry(path.to_string()).or_insert(0);
        *floor = (*floor).max(entry.version);
        Some(entry)
    }

    /// Forgets every record, as opening another project does.
    pub(super) fn forget_all_documents(&mut self) {
        let paths: Vec<String> = self.documents.keys().cloned().collect();
        for path in paths {
            self.forget_document(&path);
        }
    }

    /// Moves the record of `from` to `to`, as a rename does: `from` keeps its version as its
    /// floor, and the record takes a version above its own and above every version that `to` had.
    pub(super) fn move_document(&mut self, from: &str, to: &str) {
        let moved = self.forget_document(from);
        self.forget_document(to);
        if let Some(mut entry) = moved {
            entry.version = entry.version.saturating_add(1).max(self.first_version(to));
            self.documents.insert(to.to_string(), entry);
        }
    }
}
