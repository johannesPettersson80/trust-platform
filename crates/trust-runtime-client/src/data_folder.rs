//! truST's data folder of the user (specification 44 §4.6), where the tools keep the toolchains,
//! the runtime packages, truST's SSH key and known hosts, and the known runtimes.

use std::path::PathBuf;

/// truST's data folder of the user: `$XDG_DATA_HOME/trust`, else `~/.local/share/trust`, on Linux;
/// `~/Library/Application Support/trust` on macOS; `%LOCALAPPDATA%\trust` on Windows.
#[must_use]
pub fn data_folder() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|folder| PathBuf::from(folder).join("trust"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Library/Application Support/trust"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
            .map(|folder| folder.join("trust"))
    }
}
