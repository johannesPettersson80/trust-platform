//! `ctl` and truST's known runtimes (specification 11, 6.8.0b, "Known runtimes"), beside the
//! other tests of the `tls://` control endpoint, whose server and helpers it uses.

use std::path::{Path, PathBuf};

use super::{control_state, CONTROL_TOKEN};
use super::{fixture, serve, stderr_of, stdout_of, sum_of, trust_runtime, unique_dir};

/// The variable that names truST's data folder on this system, and the data folder that it gives
/// when it names `home` (specification 44 §4.6).
pub(super) fn data_folder_of(home: &Path) -> (&'static str, PathBuf) {
    if cfg!(windows) {
        ("LOCALAPPDATA", home.join("trust"))
    } else if cfg!(target_os = "macos") {
        ("HOME", home.join("Library/Application Support/trust"))
    } else {
        ("XDG_DATA_HOME", home.join("trust"))
    }
}

// Specification 11, 6.8.0b, "Known runtimes": `ctl --endpoint tls://<host>:<port>` without a sum
// pins the sum that `tls/known_runtimes` of truST's data folder records for that endpoint, and a
// sum that `--cert-sha256` gives comes first. Catches a client that does not read the file (the
// self-signed certificate is then refused), one that takes the line of another endpoint or a
// comment, one that trusts the certificate whatever the line says, and one that puts the file's
// sum before the flag's.
#[test]
fn ctl_pins_the_sum_that_the_known_runtimes_record_for_the_endpoint() {
    let runtime = serve(control_state(true, None));
    let endpoint = format!("tls://{}", runtime.loopback());
    let home = unique_dir("known-runtimes");
    let (variable, folder) = data_folder_of(&home);
    let file = folder.join("tls/known_runtimes");
    std::fs::create_dir_all(folder.join("tls")).expect("create the data folder's tls folder");
    let other = sum_of(&fixture("other-host-cert.pem"));
    let ctl = |known: &str, options: &[&str]| {
        std::fs::write(&file, known).expect("write the known runtimes");
        trust_runtime()
            .env(variable, &home)
            .args(["ctl", "--endpoint", &endpoint, "--token", CONTROL_TOKEN])
            .args(options)
            .arg("status")
            .output()
            .expect("run ctl")
    };

    let output = ctl(
        &format!(
            "# {endpoint} {}\ntls://127.0.0.1:1 {}\n{endpoint}\n",
            runtime.sum, runtime.sum
        ),
        &[],
    );
    assert!(
        !output.status.success(),
        "the certificate was trusted without a line of its endpoint: {}",
        stdout_of(&output)
    );

    let output = ctl(&format!("{endpoint} {}\n", runtime.sum.to_uppercase()), &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stdout_of(&output).starts_with("state="),
        "{}",
        stdout_of(&output)
    );

    let output = ctl(&format!("{endpoint} {other}\n"), &[]);
    assert!(
        !output.status.success(),
        "a certificate unlike its line was trusted"
    );
    let expected = format!(
        "the runtime's certificate is {}, not the expected {other}; check the computer before you \
         trust it",
        runtime.sum
    );
    assert!(
        stderr_of(&output).contains(&expected),
        "{}",
        stderr_of(&output)
    );

    let output = ctl(
        &format!("{endpoint} {other}\n"),
        &["--cert-sha256", &runtime.sum],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    std::fs::remove_dir_all(&home).ok();
}
