//! Compile the private copy of a project before launching or installing it.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use super::{describe, trust_runtime_command};

pub(super) fn build(project: &Path) {
    // A burst of compiler processes can starve the live Modbus worker
    // past its 40 ms deadline (specification 11 §6.5). Share just the
    // build slot within this test binary. PLC scans and peers stay parallel.
    static BUILD: Mutex<()> = Mutex::new(());
    let output = {
        let _slot = BUILD.lock().unwrap_or_else(PoisonError::into_inner);
        trust_runtime_command()
            .arg("build")
            .arg("--project")
            .arg(project)
            .output()
            .expect("run trust-runtime build")
    };
    assert!(
        output.status.success(),
        "trust-runtime build failed\n{}",
        describe(&output)
    );
}
