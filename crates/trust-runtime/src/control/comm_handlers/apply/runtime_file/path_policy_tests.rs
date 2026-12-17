//! The path by which `runtime.toml` names a client sidecar (specification 11, "Communication apply
//! mutation and security"; G761).

use std::fs;
use std::path::{Path, PathBuf};

use super::{project_sidecar_path, stored_sidecar_path};

/// A project folder of its own, removed after the test.
struct Project(PathBuf);

impl Project {
    fn new(label: &str) -> Self {
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-runtime-sidecar-path-{}-{label}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the project folder");
        Self(root)
    }

    /// The path that an apply stores in `runtime.toml` for the sidecar path `typed`.
    fn stored(&self, typed: &str) -> String {
        let sidecar =
            project_sidecar_path(&self.0, typed).expect("a sidecar path below the project");
        stored_sidecar_path(&self.0, &sidecar)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn a_sidecar_below_a_folder_is_stored_with_a_slash_on_every_system() {
    // Catches the path written with the system's separator: on Windows the apply stored
    // `configs\client.toml`, which names another file on Linux and macOS, and a Save of the
    // client's form as it was shown changed `runtime.toml` (main's Windows test, 16 December).
    let project = Project::new("slash");
    assert_eq!(project.stored("configs/client.toml"), "configs/client.toml");
    assert_eq!(
        project.stored(" configs/./client.toml "),
        "configs/client.toml"
    );
    assert_eq!(
        project.stored("configs/old/../client.toml"),
        "configs/client.toml"
    );
    assert_eq!(project.stored("ads.toml"), "ads.toml");
    assert!(Path::new(&project.stored("configs/client.toml")).is_relative());
}

#[cfg(windows)]
#[test]
fn a_sidecar_typed_with_backslashes_on_windows_is_stored_with_slashes() {
    // Catches the backslash kept from what the user typed on Windows, where it separates folders.
    let project = Project::new("backslash");
    assert_eq!(
        project.stored(r"configs\client.toml"),
        "configs/client.toml"
    );
}
