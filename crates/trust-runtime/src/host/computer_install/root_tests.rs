//! Specification 34 TARGET-11, "Root rights" and "Signing in": `sudo` with the same password, the
//! password on `sudo`'s input only, and the refusals in TARGET-11's words.

use super::*;

/// A computer that answers each command with the next of `answers` and records what it got.
struct Recorded {
    answers: Vec<Output>,
    got: Vec<(String, Vec<u8>)>,
}

impl Remote for Recorded {
    fn run(&mut self, command: &str, input: &[u8]) -> Result<Output, String> {
        self.got.push((command.to_string(), input.to_vec()));
        Ok(self.answers.remove(0))
    }

    fn stream(
        &mut self,
        _command: &str,
        _source: &mut dyn std::io::Read,
        _total: u64,
        _sent: &mut dyn FnMut(u64),
    ) -> Result<Output, String> {
        Err(String::from("not used"))
    }
}

fn status(status: u32) -> Output {
    Output {
        status: Some(status),
        ..Output::default()
    }
}

fn computer(answers: Vec<Output>) -> Recorded {
    Recorded {
        answers,
        got: Vec::new(),
    }
}

const REFUSED: &str =
    "debian may not install software on bbb.local. Sign in as a user who may use sudo, or as root.";

#[test]
fn root_runs_as_itself_and_sudo_without_a_password_is_used_as_it_is() {
    let mut asked = 0;
    let mut ask = || {
        asked += 1;
        None
    };
    let mut remote = computer(Vec::new());
    assert_eq!(
        find_root(&mut remote, true, None, &mut ask, "root", "bbb.local").unwrap(),
        Root::Account
    );
    assert!(remote.got.is_empty());
    let mut remote = computer(vec![status(0)]);
    assert_eq!(
        find_root(&mut remote, false, None, &mut ask, "debian", "bbb.local").unwrap(),
        Root::Sudo
    );
    assert_eq!(
        remote.got,
        [(String::from("sh -c 'sudo -n true'"), Vec::new())]
    );
    assert_eq!(asked, 0);
}

#[test]
fn sudo_takes_the_password_of_the_sign_in_on_its_input() {
    // TARGET-11: "the install uses `sudo`, with the same password where `sudo` asks for one";
    // the password is never put on a command line.
    let mut ask = || None;
    let mut remote = computer(vec![status(1), status(0)]);
    let root = find_root(
        &mut remote,
        false,
        Some("temppwd"),
        &mut ask,
        "debian",
        "bbb.local",
    )
    .unwrap();
    assert_eq!(root, Root::SudoWithPassword(String::from("temppwd")));
    assert_eq!(
        remote.got[1],
        (
            String::from("sh -c 'sudo -k -S -p '\\'''\\'' true'"),
            b"temppwd\n".to_vec()
        )
    );
    assert!(remote
        .got
        .iter()
        .all(|(command, _)| !command.contains("temppwd")));
    assert_eq!(format!("{root:?}"), "SudoWithPassword(<redacted>)");
}

#[test]
fn sudo_asks_for_the_password_after_a_sign_in_with_a_key() {
    let mut asked = 0;
    let mut ask = || {
        asked += 1;
        Some(String::from("temppwd"))
    };
    let mut remote = computer(vec![status(1), status(0)]);
    assert_eq!(
        find_root(&mut remote, false, None, &mut ask, "debian", "bbb.local").unwrap(),
        Root::SudoWithPassword(String::from("temppwd"))
    );
    assert_eq!(asked, 1);
}

#[test]
fn a_user_whom_sudo_refuses_and_a_computer_without_sudo_are_refused() {
    // TARGET-11, word for word. Without `sudo` (the shell's status 127) no password is asked
    // for, since none would help.
    let asked = std::cell::Cell::new(0);
    let mut ask = || {
        asked.set(asked.get() + 1);
        Some(String::from("wrong"))
    };
    let mut remote = computer(vec![status(1), status(1)]);
    assert_eq!(
        find_root(&mut remote, false, None, &mut ask, "debian", "bbb.local"),
        Err(String::from(REFUSED))
    );
    assert_eq!(asked.get(), 1);
    let mut remote = computer(vec![status(127)]);
    assert_eq!(
        find_root(&mut remote, false, None, &mut ask, "debian", "bbb.local"),
        Err(String::from(REFUSED))
    );
    assert_eq!(asked.get(), 1);
    let mut nobody = || None;
    let mut remote = computer(vec![status(1)]);
    assert_eq!(
        find_root(&mut remote, false, None, &mut nobody, "debian", "bbb.local"),
        Err(String::from(
            "No password was given for debian on bbb.local. Nothing was changed there."
        ))
    );
}

#[test]
fn a_script_runs_under_sh_behind_each_way_and_only_sudo_reads_the_password() {
    let script = "set -eu\necho 'it'\n";
    for (root, command, input) in [
        (
            Root::Account,
            "sh -c 'set -eu\necho '\\''it'\\''\n'",
            &b""[..],
        ),
        (
            Root::Sudo,
            "sudo -n sh -c 'set -eu\necho '\\''it'\\''\n'",
            &b""[..],
        ),
        (
            Root::SudoWithPassword(String::from("pw")),
            "sudo -k -S -p '' sh -c 'set -eu\necho '\\''it'\\''\n'",
            &b"pw\n"[..],
        ),
    ] {
        let mut remote = computer(vec![status(0)]);
        root.run(&mut remote, script).unwrap();
        assert_eq!(remote.got, [(command.to_string(), input.to_vec())]);
    }
}

#[test]
fn a_failed_command_names_itself_its_status_the_computer_and_its_error_output() {
    let output = Output {
        status: Some(2),
        stdout: Vec::new(),
        stderr: b"tar: unexpected end of file\n".to_vec(),
    };
    assert_eq!(
        succeeded(output, "install-software", "bbb.local"),
        Err(String::from(
            "A step failed on bbb.local (install-software): tar: unexpected end of file"
        ))
    );
    assert_eq!(
        succeeded(status(2), "install-software", "bbb.local"),
        Err(String::from(
            "A step failed on bbb.local (install-software): it ended with status 2"
        ))
    );
    assert!(succeeded(status(0), "install-software", "bbb.local").is_ok());
}
