//! `trust-runtime build --target wasm` (specification 44 §4.1.1): the adapter belongs to the
//! WebAssembly target alone, and names one of its two interfaces.

use std::path::Path;
use std::process::{Command, Output};

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create fixture parent directory");
    }
    std::fs::write(path, contents).expect("write fixture file");
}

fn run_build(project: &Path, args: &[&str]) -> Output {
    Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    )
    .arg("build")
    .arg("--project")
    .arg(project)
    .args(args)
    .output()
    .expect("run trust-runtime build")
}

/// Specification 44 §4.1.1: `--adapter oip` selects the Open Industry Project interface only for
/// `--target wasm`; with no target or a native target it is refused before any build, and an
/// adapter other than `portable` or `oip` is refused too. Catches an adapter accepted for a native
/// image, where it would silently mean nothing, and an unknown adapter that falls back to
/// portable.
#[test]
fn adapter_requires_wasm() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path();
    write_file(&project.join("src/main.st"), "PROGRAM Main\nEND_PROGRAM\n");

    for args in [
        &["--adapter", "oip"][..],
        &["--target", "host", "--adapter", "oip"][..],
    ] {
        let output = run_build(project, args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("--adapter is only for --target wasm"),
            "{args:?}: {stderr}"
        );
    }

    let output = run_build(project, &["--target", "wasm", "--adapter", "unknown"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown adapter 'unknown'"), "{stderr}");
    assert!(!project.join("build/wasm").exists());
}
