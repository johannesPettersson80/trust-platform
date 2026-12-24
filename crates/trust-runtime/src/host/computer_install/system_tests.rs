use std::path::PathBuf;

use super::{sign_in_keys, SystemTools};
use crate::computer_install::facts::Platform;
use crate::computer_install::flow::Tools;
use crate::computer_install::remote::Credential;

const SUM: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

/// A data folder of its own, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = trust_test_support::unique_temp_path(name);
        std::fs::create_dir_all(&folder).expect("a test folder");
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_keys_are_the_key_file_then_trusts_own_key_where_it_exists_then_the_agent() {
    // TARGET-11, "Signing in": catches truST's own key offered before it was made (the sign-in
    // would fail on a missing file instead of asking for the password), the agent tried before
    // the key files, and a `--key` that is left out.
    let folder = Folder::new("trust-computer-install-keys");
    let own = folder.0.join("ssh/id_ed25519");
    let given = PathBuf::from("/home/user/.ssh/plc_ed25519");
    assert_eq!(sign_in_keys(None, &own), [Credential::Agent]);
    assert_eq!(
        sign_in_keys(Some(&given), &own),
        [Credential::KeyFile(given.clone()), Credential::Agent]
    );
    std::fs::create_dir_all(folder.0.join("ssh")).expect("the ssh folder");
    std::fs::write(&own, "a key").expect("the own key");
    assert_eq!(
        sign_in_keys(Some(&given), &own),
        [
            Credential::KeyFile(given),
            Credential::KeyFile(own.clone()),
            Credential::Agent
        ]
    );
    assert_eq!(
        sign_in_keys(None, &own),
        [Credential::KeyFile(own), Credential::Agent]
    );
}

#[test]
fn an_installed_runtime_is_recorded_in_the_known_runtimes_and_its_computer_forgotten() {
    // Specification 11 §6.8.0b, "Known runtimes": catches a record written somewhere other than
    // `tls/known_runtimes` of truST's data folder (ctl would never find it), and a removal that
    // leaves the computer's lines.
    let folder = Folder::new("trust-computer-install-known-runtimes");
    let mut tools = SystemTools::in_folder(folder.0.clone(), None, None);
    tools.trust_runtime("tls://192.168.7.2:9901", SUM);
    let file = folder.0.join("tls/known_runtimes");
    assert_eq!(
        std::fs::read_to_string(&file).expect("the known runtimes"),
        format!("tls://192.168.7.2:9901 {SUM}\n")
    );
    tools.forget_computer("192.168.7.2");
    assert_eq!(
        std::fs::read_to_string(&file).expect("the known runtimes"),
        ""
    );
    assert!(tools.take_warnings().is_empty());
}

#[test]
fn a_known_runtimes_file_that_cannot_be_written_is_a_warning_with_the_sum_to_compare() {
    // Catches an install that fails, or that says nothing, when the record cannot be written: the
    // runtime runs, and the first connection asks about its certificate, which the user has to
    // compare with something.
    let folder = Folder::new("trust-computer-install-unwritable");
    std::fs::write(folder.0.join("tls"), "a file where the folder belongs").expect("a file");
    let mut tools = SystemTools::in_folder(folder.0.clone(), None, None);
    tools.trust_runtime("tls://192.168.7.2:9901", SUM);
    let warnings = tools.take_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].ends_with(&format!(
            "The first connection to tls://192.168.7.2:9901 asks whether you trust its certificate; \
             its SHA-256 is {SUM}."
        )),
        "{}",
        warnings[0]
    );
    assert!(tools.take_warnings().is_empty(), "a warning is taken once");
}

#[test]
fn a_package_given_with_from_is_taken_from_that_file_and_never_downloaded() {
    // TARGET-11, "What is installed": catches `--from` passed over for a download, which a
    // computer without the internet cannot make. The file is another platform's package, so the
    // install stops with TARGET-11's words before anything is read or fetched.
    let folder = Folder::new("trust-computer-install-from");
    let file = folder.0.join("trust-runtime-linux-x64.tar.gz");
    let mut tools = SystemTools::in_folder(folder.0.clone(), None, Some(file));
    let mut progress = |_: u64, _: Option<u64>| {};
    assert_eq!(
        tools.package(Platform::LinuxArmhf, "192.168.7.2", &mut progress),
        Err(String::from(
            "192.168.7.2 needs the package trust-runtime-linux-armhf.tar.gz, not \
             trust-runtime-linux-x64.tar.gz."
        ))
    );
    assert!(
        !folder.0.join("packages").exists(),
        "nothing was downloaded"
    );
}

#[test]
fn the_tools_install_their_own_release_and_their_files_lie_in_the_data_folder() {
    // TARGET-11: catches another version installed than the tools' own (the computer's
    // `trust-runtime --version` check would refuse it), and a known-hosts file outside truST's
    // data folder (specification 44 §4.6).
    let folder = Folder::new("trust-computer-install-files");
    let tools = SystemTools::in_folder(folder.0.clone(), None, None);
    assert_eq!(tools.version(), env!("CARGO_PKG_VERSION"));
    assert_eq!(tools.known_hosts(), folder.0.join("ssh/known_hosts"));
}

#[test]
fn a_runtime_that_does_not_listen_does_not_answer() {
    // Catches `answers` taken as true when no connection was made: the install would report a
    // runtime as ready that never started. Port 9 (discard) on this computer has no runtime.
    let folder = Folder::new("trust-computer-install-answers");
    let mut tools = SystemTools::in_folder(folder.0.clone(), None, None);
    assert!(!tools.answers("tls://127.0.0.1:9", SUM, "token"));
    assert!(!tools.answers("not an endpoint", SUM, "token"));
}
