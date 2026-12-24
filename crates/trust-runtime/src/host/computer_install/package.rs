//! The runtime package that an install sends (specification 34 TARGET-11, "What is installed"):
//! the release's `trust-runtime-<platform>.tar.gz`, downloaded into `packages/v<version>/` of
//! truST's data folder, or taken from a file that `--from` names with the release's
//! `SHA256SUMS` beside it, and checked against the SHA-256 sum that `SHA256SUMS` lists.

use std::path::{Path, PathBuf};

use super::facts::Platform;
use crate::native::bundle::{fetch_file, fetch_text, file_sha256, listed_sha256, Progress};
use crate::native::NativeError;

/// The release's list of SHA-256 sums.
pub const SUMS: &str = "SHA256SUMS";

/// A package on this computer, checked against its release's sums.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The file.
    pub file: PathBuf,
    /// Its name, `trust-runtime-<platform>.tar.gz`.
    pub name: String,
    /// Its SHA-256, 64 lowercase hexadecimal digits, the one the release lists.
    pub sha256: String,
    /// Its length in bytes.
    pub size: u64,
}

/// The folder of a release's packages, `packages/v<version>/` of truST's data folder.
#[must_use]
pub fn packages_folder(data_folder: &Path, version: &str) -> PathBuf {
    data_folder.join("packages").join(format!("v{version}"))
}

/// A package whose sum differs from the release's, in TARGET-11's words.
#[must_use]
pub fn mismatch_message(package: &str, sum: &str, listed: &str) -> String {
    format!(
        "The package {package} is not the one of the release: its SHA-256 is {sum}, and the \
         release lists {listed}. Try again."
    )
}

/// A release whose sums list no package for the platform, in TARGET-11's words.
#[must_use]
pub fn not_listed_message(version: &str, package: &str) -> String {
    format!("The release of truST {version} has no package {package} for this computer.")
}

/// The package that `--from` names: the one of `platform`, the platform of `computer`, which
/// the `SHA256SUMS` beside it lists with its sum.
///
/// # Errors
///
/// A file of another platform, sums that list no such package or another sum, or a file that
/// cannot be read, each in TARGET-11's words.
pub fn from_file(
    file: &Path,
    platform: Platform,
    computer: &str,
    version: &str,
) -> Result<Package, String> {
    let name = platform.package_name();
    let file_name = file
        .file_name()
        .map(|file_name| file_name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if file_name != name {
        return Err(format!(
            "{computer} needs the package {name}, not {file_name}."
        ));
    }
    let sums_file = file.with_file_name(SUMS);
    let sums = std::fs::read_to_string(&sums_file)
        .map_err(|error| format!("{}: {error}", sums_file.display()))?;
    let listed = listed_sha256(&sums, &name).ok_or_else(|| not_listed_message(version, &name))?;
    let (sum, size) = file_sha256(file).map_err(message)?;
    if sum != listed {
        return Err(mismatch_message(&name, &sum, &listed));
    }
    Ok(Package {
        file: file.to_path_buf(),
        name,
        sha256: sum,
        size,
    })
}

/// The package of `platform` from the release `v<version>` at `releases`
/// (`<releases>v<version>/<asset>`), downloaded into `packages/v<version>/` of `data_folder` with
/// the release's sums beside it, and reported in `progress` as bytes of a total. A package
/// downloaded before, whose sum the sums beside it list, is used again without the network.
///
/// # Errors
///
/// A download that fails, sums that list no such package or another sum, or a folder that cannot
/// be written, each in words.
pub fn download(
    data_folder: &Path,
    releases: &str,
    version: &str,
    platform: Platform,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Package, String> {
    let folder = packages_folder(data_folder, version);
    let name = platform.package_name();
    let file = folder.join(&name);
    let sums_file = folder.join(SUMS);
    if file.is_file()
        && let Ok(sums) = std::fs::read_to_string(&sums_file)
        && let Some(listed) = listed_sha256(&sums, &name)
        && let Ok((sum, size)) = file_sha256(&file)
        && sum == listed
    {
        progress(size, Some(size));
        return Ok(Package {
            file,
            name,
            sha256: sum,
            size,
        });
    }
    let failed = |error: std::io::Error| format!("{}: {error}", folder.display());
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let release = format!("{releases}v{version}/");
    let sums = fetch_text(&format!("{release}{SUMS}")).map_err(message)?;
    let listed = listed_sha256(&sums, &name).ok_or_else(|| not_listed_message(version, &name))?;
    let partial = folder.join(format!(".{name}.{}.part", std::process::id()));
    let mut report = |event: Progress| {
        if let Progress::Download { bytes, total } = event {
            progress(bytes, total);
        }
    };
    let downloaded = fetch_file(&format!("{release}{name}"), &partial, &mut report)
        .map_err(message)
        .and_then(|sum| {
            if sum != listed {
                return Err(mismatch_message(&name, &sum, &listed));
            }
            let size = std::fs::metadata(&partial).map_err(failed)?.len();
            std::fs::rename(&partial, &file).map_err(failed)?;
            std::fs::write(&sums_file, &sums).map_err(failed)?;
            Ok(Package {
                file: file.clone(),
                name: name.clone(),
                sha256: sum,
                size,
            })
        });
    if downloaded.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    downloaded
}

/// The words of a download's error, without the toolchain's prefix that the shared helpers'
/// errors carry.
fn message(error: NativeError) -> String {
    match error {
        NativeError::Toolchain(message) => message,
        other => other.to_string(),
    }
}

#[cfg(test)]
#[path = "package_tests.rs"]
mod tests;
