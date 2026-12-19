//! Publish a single offline JSON review in a trusted working directory.
//! The complete file becomes visible under its final name in one link operation.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::Review;

impl Review<'_> {
    /// Write review.json to an existing directory outside the source project.
    ///
    /// # Errors
    /// Refuses a destination in the project, an existing entry, serialization
    /// or I/O failure, and filesystems without hard links. No overwrite fallback.
    pub fn publish(&self, project: &Path, directory: &Path) -> io::Result<PathBuf> {
        let project = project.canonicalize()?;
        let directory = directory.canonicalize()?;
        if !project.is_dir() || !directory.is_dir() || directory.starts_with(&project) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "choose an existing directory outside the source project",
            ));
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        let destination = directory.join("review.json");
        stage(&directory, &destination, |file| file.write_all(&bytes))?;
        Ok(destination)
    }
}

pub(super) fn stage(
    directory: &Path,
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let staging = directory.join(format!(".trust-review-{}-{id}.tmp", std::process::id()));
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // A failed create does not give us ownership of the existing entry.
    let mut file = options.open(&staging)?;
    let result = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let published = result.and_then(|()| fs::hard_link(&staging, destination));
    let cleanup = fs::remove_file(staging);
    published.and(cleanup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interrupted_write_does_not_publish_partial_json() {
        let directory =
            std::env::temp_dir().join(format!("trust-interrupt-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let result = stage(&directory, &directory.join("review.json"), |file| {
            file.write_all(b"{")?;
            Err(io::Error::other("cancelled"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
        fs::remove_dir(directory).unwrap();
    }
}
