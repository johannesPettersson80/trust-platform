//! Materialize the exact bytes covered by the offline review (53 §10).
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::Review;

impl Review<'_> {
    /// Write unqualified sources to a fresh directory, completing it with
    /// the review manifest. The caller checks the generated sources first.
    ///
    /// # Errors
    /// Refuses a destination inside the project, an existing entry, or
    /// failure to create any of the files. Never replaces existing data.
    pub fn export_draft(&self, project: &Path, out: &Path) -> io::Result<()> {
        let project = project.canonicalize()?;
        let name = out
            .file_name()
            .ok_or_else(|| io::Error::other("expected a new directory"))?;
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()?;
        if !project.is_dir() || parent.starts_with(&project) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "choose a new destination outside the source project",
            ));
        }
        let tags = serde_json::to_vec_pretty(&self.draft().tags)?;
        let manifest = serde_json::to_vec_pretty(self)?;
        let directory = parent.join(name);
        fs::create_dir(&directory)?;
        let mut files = Vec::new();
        let mut folders = Vec::new();
        let result = (|| {
            // Reserve the destination once. Never follow an existing child
            // directory, even if a concurrent writer creates it first.
            for folder in ["scl", "calls"] {
                let path = directory.join(folder);
                fs::create_dir(&path)?;
                folders.push(path);
            }
            let mut write = |path: PathBuf, data: &[u8]| -> io::Result<()> {
                let mut file = fs::File::create_new(&path)?;
                files.push(path);
                file.write_all(data)?;
                file.sync_all()
            };
            for document in &self.draft().documents {
                write(directory.join(&document.path), document.text.as_bytes())?;
            }
            write(directory.join("tags.json"), &tags)?;
            super::publish::stage(&directory, &directory.join("review.json"), |file| {
                file.write_all(&manifest)
            })
        })();
        if result.is_err() {
            for path in files {
                let _ = fs::remove_file(path);
            }
            for path in folders {
                let _ = fs::remove_dir(path);
            }
            let _ = fs::remove_dir(directory);
        }
        result
    }
}
