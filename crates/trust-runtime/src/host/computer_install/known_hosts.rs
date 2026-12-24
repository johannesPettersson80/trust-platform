//! truST's own known-hosts file and the host-key fingerprints it shows (specification 34
//! TARGET-11, "Signing in"): `ssh/known_hosts` in truST's data folder, in OpenSSH's format.

use std::io::Write;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;
use sha2::{Digest, Sha256};

/// A host key: its algorithm, `ssh-ed25519`, and its public key in SSH's wire encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostKey {
    /// The key's algorithm as SSH names it.
    pub algorithm: String,
    /// The public key's blob, as a known-hosts line carries it in base64.
    pub blob: Vec<u8>,
}

impl HostKey {
    /// The fingerprint as `ssh` prints it: `SHA256:` and the unpadded base64 of the SHA-256 of
    /// the key's blob.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        format!(
            "SHA256:{}",
            STANDARD_NO_PAD.encode(Sha256::digest(&self.blob))
        )
    }
}

/// What the known-hosts file says of a computer's key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trust {
    /// The file holds this key for the computer.
    Known,
    /// The file holds no key for the computer: the user confirms the fingerprint first.
    Unknown,
    /// The file holds another key for the computer: the connection is refused.
    Changed {
        /// The key that the file holds.
        known: HostKey,
    },
}

/// truST's known-hosts file in `data_folder`, truST's data folder.
#[must_use]
pub fn known_hosts_file(data_folder: &Path) -> PathBuf {
    data_folder.join("ssh").join("known_hosts")
}

/// What `text`, a known-hosts file, says of the key `presented` of `host`, a host pattern as
/// [`super::target::SshTarget::host_pattern`] writes it. Comments, hashed names and markers are
/// passed over: truST writes none.
#[must_use]
pub fn trust(text: &str, host: &str, presented: &HostKey) -> Trust {
    let known = text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let hosts = words.next()?;
        if hosts.starts_with('#') || hosts.starts_with('|') || hosts.starts_with('@') {
            return None;
        }
        if !hosts.split(',').any(|pattern| pattern == host) {
            return None;
        }
        let algorithm = words.next()?.to_string();
        let blob = STANDARD.decode(words.next()?).ok()?;
        Some(HostKey { algorithm, blob })
    });
    match known {
        None => Trust::Unknown,
        Some(known) if known == *presented => Trust::Known,
        Some(known) => Trust::Changed { known },
    }
}

/// The line that the known-hosts file keeps for `host`'s `key`.
#[must_use]
pub fn line(host: &str, key: &HostKey) -> String {
    format!("{host} {} {}", key.algorithm, STANDARD.encode(&key.blob))
}

/// The refusal of a key that differs from the known one, in TARGET-11's words.
#[must_use]
pub fn changed_message(
    computer: &str,
    presented: &HostKey,
    known: &HostKey,
    file: &Path,
) -> String {
    format!(
        "{computer} identifies itself with the key {}, and truST knows it by {}. Check that it is \
         the right computer. If it was set up anew, remove its line from {} and try again.",
        presented.fingerprint(),
        known.fingerprint(),
        file.display()
    )
}

/// Reads the known-hosts file; a file that does not exist holds no key.
///
/// # Errors
///
/// A file that exists and cannot be read.
pub fn read(file: &Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

/// Adds `host`'s confirmed `key` to the known-hosts file, making the file and its folder readable
/// by their user alone where they are new.
///
/// # Errors
///
/// The folder or the file cannot be made or written.
pub fn add(file: &Path, host: &str, key: &HostKey) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", file.display());
    if let Some(folder) = file.parent() {
        create_private_folder(folder).map_err(failed)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.open(file).map_err(failed)?;
    writeln!(out, "{}", line(host, key)).map_err(failed)
}

/// Makes `folder` and its parents; a new `folder` is readable by its user alone.
pub(super) fn create_private_folder(folder: &Path) -> std::io::Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(folder)
}

#[cfg(test)]
#[path = "known_hosts_tests.rs"]
mod tests;
