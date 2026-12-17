//! The SSH connection that an install works through, as the steps see it (specification 34
//! TARGET-11, "Signing in"). The steps run against these traits, so that a test runs them against
//! a computer of its own; the SSH client implements them.

use std::fmt;
use std::io::Read;
use std::path::PathBuf;

use super::known_hosts::HostKey;
use super::target::SshTarget;

/// What a command run on the computer gave back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// Its exit status; none when the server reported none, as when a signal ended it.
    pub status: Option<u32>,
    /// Its standard output.
    pub stdout: Vec<u8>,
    /// Its standard error.
    pub stderr: Vec<u8>,
}

impl Output {
    /// Whether the command ended with the status 0.
    #[must_use]
    pub fn success(&self) -> bool {
        self.status == Some(0)
    }

    /// The standard output as text, invalid UTF-8 replaced.
    #[must_use]
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// The standard error as text, invalid UTF-8 replaced, without its last newline.
    #[must_use]
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).trim_end().to_string()
    }
}

/// A connection, signed in, to a computer.
pub trait Remote {
    /// Runs `command` with the login shell of the user who signed in, gives it `input` on its
    /// standard input followed by the input's end, and waits until it ends.
    ///
    /// # Errors
    ///
    /// The connection failed; a command that fails is an [`Output`] with its status.
    fn run(&mut self, command: &str, input: &[u8]) -> Result<Output, String>;

    /// Runs `command` and streams `source`, `total` bytes, to its standard input, reporting the
    /// bytes sent so far, as [`Self::run`] gives its input.
    ///
    /// # Errors
    ///
    /// The connection failed, or `source` could not be read.
    fn stream(
        &mut self,
        command: &str,
        source: &mut dyn Read,
        total: u64,
        sent: &mut dyn FnMut(u64),
    ) -> Result<Output, String>;
}

/// A way of signing in.
#[derive(Clone, PartialEq, Eq)]
pub enum Credential {
    /// A private key file: truST's own key or the one `--key` names.
    KeyFile(PathBuf),
    /// The keys of the user's SSH agent.
    Agent,
    /// The password.
    Password(String),
}

impl fmt::Debug for Credential {
    /// Prints the credential without its password.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyFile(path) => write!(formatter, "KeyFile({})", path.display()),
            Self::Agent => formatter.write_str("Agent"),
            Self::Password(_) => formatter.write_str("Password(<redacted>)"),
        }
    }
}

/// Why signing in failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInError {
    /// The server accepted none of the credentials.
    Refused,
    /// The server presented another host key than the one confirmed.
    HostKeyChanged(HostKey),
    /// The connection failed, with the reason in words.
    Failed(String),
}

/// What opens connections to computers.
pub trait Connector {
    /// The connection that signing in gives.
    type Remote: Remote;

    /// Connects to `target` and reads its host key, without signing in.
    ///
    /// # Errors
    ///
    /// The computer cannot be reached, or the connection failed, with the reason in words.
    fn host_key(&mut self, target: &SshTarget) -> Result<HostKey, String>;

    /// Connects to `target`, checks that it presents `expected`, and signs in as `target`'s user
    /// with the first of `credentials` that the server accepts.
    ///
    /// # Errors
    ///
    /// [`SignInError`].
    fn sign_in(
        &mut self,
        target: &SshTarget,
        expected: &HostKey,
        credentials: &[Credential],
    ) -> Result<Self::Remote, SignInError>;
}
