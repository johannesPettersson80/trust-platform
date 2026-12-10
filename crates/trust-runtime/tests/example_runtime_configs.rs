use std::path::{Path, PathBuf};

use trust_runtime::config::{IoConfig, RuntimeConfig};
use trust_runtime::io::IoDriverRegistry;

fn collect_runtime_configs(directory: &Path, configs: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()));
    for entry in entries {
        let entry = entry.expect("read example directory entry");
        let path = entry.path();
        if path.is_dir() {
            collect_runtime_configs(&path, configs);
        } else if path.file_name().is_some_and(|name| name == "runtime.toml") {
            configs.push(path);
        }
    }
}

#[test]
fn shipped_example_runtime_configs_are_loadable() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut configs = Vec::new();
    collect_runtime_configs(&examples, &mut configs);
    configs.sort();
    assert!(
        !configs.is_empty(),
        "no shipped runtime.toml examples found"
    );

    let failures = configs
        .iter()
        .filter_map(|path| {
            RuntimeConfig::load(path)
                .err()
                .map(|error| format!("{}: {error}", path.display()))
        })
        .collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "invalid shipped runtime.toml examples:\n{}",
        failures.join("\n")
    );
}

#[test]
fn reliability_test_project_configs_are_loadable() {
    // The nightly load and soak tests (scripts/runtime_load_test.sh, scripts/runtime_soak_test.sh)
    // run this project. Its runtime.toml kept an empty `runtime.mesh.auth_token`, which the runtime
    // refuses (specification 11, 6.8.0a), so from 25 August 2026 every nightly run ended before its
    // first sample. Here every pull request refuses such a project.
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/runtime_reliability_bundle");
    RuntimeConfig::load(project.join("runtime.toml"))
        .unwrap_or_else(|error| panic!("the reliability test project's runtime.toml: {error}"));
    IoConfig::load(project.join("io.toml"))
        .unwrap_or_else(|error| panic!("the reliability test project's io.toml: {error}"));
}

/// The example's I/O files under `directory`: each `io.toml`, and each variant of it, such as
/// `io.hardware.toml` or a topology's `io-a.toml`.
fn collect_io_configs(directory: &Path, files: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()));
    for entry in entries {
        let path = entry.expect("read example directory entry").path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if path.is_dir() {
            if !matches!(name, "node_modules" | "target") {
                collect_io_configs(&path, files);
            }
        } else if name == "io.toml"
            || ((name.starts_with("io.") || name.starts_with("io-")) && name.ends_with(".toml"))
        {
            files.push(path);
        }
    }
}

/// Every shipped example's I/O file, the OSCAT examples' included, is taken by the drivers that it
/// names: each enabled driver's settings pass that driver's own check (specification 11 §6.5),
/// which opens no device. Catches an example that gives a driver a setting that it does not take,
/// as two OSCAT examples gave their EtherCAT driver a `master` and a `cycle_us` that it never read
/// (checklist G596). No build checks the OSCAT examples' I/O files.
///
/// A `modbus-rtu` driver is left out: the host runtime has no such driver yet, so it refuses the
/// OSCAT examples that declare one (checklist G361, the portability plan's S9, whose fix gives
/// them the keys of specification 11 and checks them here).
#[test]
fn shipped_example_io_configs_are_taken_by_their_drivers() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files = Vec::new();
    collect_io_configs(&examples, &mut files);
    files.sort();
    assert!(
        files
            .iter()
            .any(|path| path.components().any(|part| part.as_os_str() == "OSCAT")),
        "the OSCAT examples' I/O files are checked"
    );
    let registry = IoDriverRegistry::default_registry();
    let failures = files
        .iter()
        .flat_map(|path| match IoConfig::load(path) {
            Err(error) => vec![format!("{}: {error}", path.display())],
            Ok(config) => config
                .drivers
                .iter()
                .filter(|driver| driver.enabled && !is_modbus_rtu(&driver.name))
                .filter_map(|driver| {
                    registry
                        .validate(&driver.name, &driver.params)
                        .err()
                        .map(|error| format!("{}: {}: {error}", path.display(), driver.name))
                })
                .collect(),
        })
        .collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "shipped example I/O files that their drivers refuse:\n{}",
        failures.join("\n")
    );
}

/// Whether `name` names the `modbus-rtu` driver, as the registry reads a name: without surrounding
/// spaces, in any case, and by its other name `modbus_rtu`.
fn is_modbus_rtu(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "modbus-rtu" | "modbus_rtu"
    )
}
