//! Root rights on the computer (specification 34 TARGET-11, "Root rights"): the root account, or
//! `sudo` without a password or with the signing-in user's password. A script runs under
//! `sh -c` behind `sudo`; `sudo` reads the password from the standard input, and no script reads
//! its input, so the password never reaches a shell as a command and never stands on a command
//! line.

use std::fmt;

use super::plan::{posix, shell_quote};
use super::remote::{Output, Remote};

/// How the install acts as root.
#[derive(Clone, PartialEq, Eq)]
pub enum Root {
    /// The signing-in user is root.
    Account,
    /// `sudo` without a password.
    Sudo,
    /// `sudo` with the signing-in user's password.
    SudoWithPassword(String),
}

impl fmt::Debug for Root {
    /// Prints the way without the password.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Account => formatter.write_str("Account"),
            Self::Sudo => formatter.write_str("Sudo"),
            Self::SudoWithPassword(_) => formatter.write_str("SudoWithPassword(<redacted>)"),
        }
    }
}

/// The command that tells whether `sudo` runs a command without a password.
pub const SUDO_PROBE: &str = "sudo -n true";

/// The command that tells whether `sudo` accepts the password on its input.
pub const SUDO_PASSWORD_PROBE: &str = "sudo -k -S -p '' true";

/// The status of a command that the shell does not find.
const NOT_FOUND_STATUS: u32 = 127;

impl Root {
    /// Runs `script` as root and returns what it gave back.
    ///
    /// # Errors
    ///
    /// The connection failed.
    pub fn run(&self, remote: &mut dyn Remote, script: &str) -> Result<Output, String> {
        let script = shell_quote(script);
        match self {
            Self::Account => remote.run(&format!("sh -c {script}"), b""),
            Self::Sudo => remote.run(&format!("sudo -n sh -c {script}"), b""),
            Self::SudoWithPassword(password) => remote.run(
                &format!("sudo -k -S -p '' sh -c {script}"),
                format!("{password}\n").as_bytes(),
            ),
        }
    }
}

/// How the signing-in `user` acts as root on `computer`: as root itself when `is_root`, with
/// `sudo` without a password when it runs one, and otherwise with `sudo` and the password: the
/// one that signed in, or else the one that `ask` gives.
///
/// # Errors
///
/// `sudo` refuses the user, the computer has no `sudo`, no password is given, or the connection
/// failed, each in TARGET-11's words.
pub fn find_root(
    remote: &mut dyn Remote,
    is_root: bool,
    signed_in_with: Option<&str>,
    ask: &mut dyn FnMut() -> Option<String>,
    user: &str,
    computer: &str,
) -> Result<Root, String> {
    if is_root {
        return Ok(Root::Account);
    }
    let refused = || {
        format!("sudo on {computer} refused {user}; sign in as a user who may use sudo, or as root")
    };
    let probe = remote.run(&posix(SUDO_PROBE), b"")?;
    if probe.success() {
        return Ok(Root::Sudo);
    }
    if probe.status == Some(NOT_FOUND_STATUS) {
        return Err(refused());
    }
    let password = match signed_in_with {
        Some(password) => password.to_string(),
        None => ask().ok_or_else(|| format!("no password was given for {user} on {computer}"))?,
    };
    let probe = remote.run(
        &posix(SUDO_PASSWORD_PROBE),
        format!("{password}\n").as_bytes(),
    )?;
    if probe.success() {
        Ok(Root::SudoWithPassword(password))
    } else {
        Err(refused())
    }
}

/// `output` when its command ended with the status 0, else the failure in TARGET-11's words:
/// `<command> ended with status <status> on <computer>: <its error output>`.
///
/// # Errors
///
/// The command failed.
pub fn succeeded(output: Output, command: &str, computer: &str) -> Result<Output, String> {
    if output.success() {
        return Ok(output);
    }
    let status = output
        .status
        .map_or_else(|| String::from("none"), |status| status.to_string());
    Err(format!(
        "{command} ended with status {status} on {computer}: {}",
        output.stderr_text()
    ))
}

#[cfg(test)]
#[path = "root_tests.rs"]
mod tests;
