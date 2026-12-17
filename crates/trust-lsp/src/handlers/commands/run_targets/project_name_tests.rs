use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{configured_name, project_name};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A project folder named `name` in a scratch folder of its own, removed when dropped.
struct Project {
    root: PathBuf,
    folder: PathBuf,
}

impl Project {
    fn new(name: &str) -> Self {
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-lsp-project-name-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).expect("project folder");
        Self { root, folder }
    }

    /// Writes `runtime.toml` with `text` into the folder, or into its `bundle` folder.
    fn runtime_toml(&self, bundle: bool, text: &str) -> &Path {
        let at = if bundle {
            self.folder.join("bundle")
        } else {
            self.folder.clone()
        };
        std::fs::create_dir_all(&at).expect("runtime project");
        std::fs::write(at.join("runtime.toml"), text).expect("runtime.toml");
        &self.folder
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Catches the project's runtime listed as "This project's runtime" (owner, 14 December 2026: a
/// project can have ten runtimes): it has the resource name its runtime.toml gives it.
#[test]
fn the_runtime_has_the_resource_name_of_its_project() {
    let project = Project::new("line3");
    let folder = project.runtime_toml(false, "[resource]\nname = \"Packaging PLC\"\n");
    assert_eq!(configured_name(folder).as_deref(), Some("Packaging PLC"));
}

/// Catches a second "Simulator" in the Target list beside the built-in one: a project's runtime
/// whose resource is called Simulator, here in a bundle folder, has its folder's name.
#[test]
fn a_resource_called_simulator_is_named_by_its_folder() {
    let project = Project::new("Sorting Conveyor");
    let folder = project.runtime_toml(true, "[resource]\nname = 'Simulator'\n");
    assert_eq!(configured_name(folder).as_deref(), Some("Sorting Conveyor"));
}

/// Catches an empty entry in the Target list: a blank resource name, and a runtime.toml without
/// one, leave the folder's name.
#[test]
fn a_blank_or_missing_resource_name_leaves_the_folder_name() {
    let blank = Project::new("Mixer");
    let folder = blank.runtime_toml(false, "[resource]\nname = \"  \"\n");
    assert_eq!(configured_name(folder).as_deref(), Some("Mixer"));
    let missing = Project::new("Filler");
    let folder = missing.runtime_toml(false, "[runtime]\n");
    assert_eq!(configured_name(folder).as_deref(), Some("Filler"));
}

/// Catches the resource name hiding the name the user gave the runtime in Devices &
/// Connections, and that name following a different endpoint.
#[test]
fn the_devices_and_connections_name_of_its_endpoint_comes_first() {
    let project = Project::new("line3");
    let folder = project.runtime_toml(false, "[resource]\nname = \"Cpu\"\n");
    let shown = vec![("tcp://127.0.0.1:18080".to_owned(), "Feeder PLC".to_owned())];
    assert_eq!(
        project_name(&shown, " tcp://127.0.0.1:18080 ", Some(folder)).as_deref(),
        Some("Feeder PLC")
    );
    assert_eq!(
        project_name(&shown, "tcp://127.0.0.1:18081", Some(folder)).as_deref(),
        Some("Cpu")
    );
    assert_eq!(
        project_name(&shown, "", Some(folder)).as_deref(),
        Some("Cpu")
    );
    assert_eq!(project_name(&shown, "tcp://127.0.0.1:18081", None), None);
}
