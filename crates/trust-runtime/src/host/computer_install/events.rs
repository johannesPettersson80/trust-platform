//! The JSON lines of `trust-runtime computer … --json` (specification 34 TARGET-11, "Command
//! line"): each step one line on the output, each answer of the panel one line on the input.

use std::fmt;

use serde_json::{json, Value};

/// A step of an install, an update or a removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The connection to the SSH server and its host key.
    Connect,
    /// Signing in.
    SignIn,
    /// Reading the computer and judging it.
    Check,
    /// The package: downloaded, or taken from a file, and its sum checked.
    Package,
    /// The package sent to the computer and its sum checked there.
    Send,
    /// The software, the user, the unit and the project.
    Install,
    /// The service started.
    Service,
    /// The runtime answers.
    Ready,
    /// The removal.
    Remove,
}

impl Step {
    /// The step's name in the JSON lines.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::SignIn => "sign_in",
            Self::Check => "check",
            Self::Package => "package",
            Self::Send => "send",
            Self::Install => "install",
            Self::Service => "service",
            Self::Ready => "ready",
            Self::Remove => "remove",
        }
    }
}

/// What an operation reports.
#[derive(Clone, PartialEq, Eq)]
pub enum Event {
    /// A step started.
    Started(Step),
    /// A step is done.
    Done(Step),
    /// The bytes of a download or of a sending.
    Progress {
        /// [`Step::Package`] or [`Step::Send`].
        step: Step,
        /// The bytes so far.
        bytes: u64,
        /// All the bytes, when they are known.
        total: Option<u64>,
    },
    /// The user is asked to confirm a computer's new host key.
    AskHostKey {
        /// The computer as the known-hosts file names it.
        computer: String,
        /// The key's fingerprint as `ssh` prints it.
        fingerprint: String,
    },
    /// The user is asked for the password.
    AskPassword {
        /// The user who signs in.
        user: String,
        /// The computer.
        computer: String,
    },
    /// A runtime is installed.
    Installed {
        /// The runtime's name.
        runtime: String,
        /// Its control endpoint as the tools reach it, `tls://<computer>:<port>`.
        endpoint: String,
        /// Its certificate's SHA-256, 64 lowercase hexadecimal digits.
        cert_sha256: String,
        /// Its control token.
        token: String,
        /// The truST version it runs.
        version: String,
    },
    /// truST on the computer is updated to `version`.
    Updated {
        /// The truST version the runtimes run.
        version: String,
        /// The release the computer ran before the update, or `None` when it ran `version` already
        /// and the update changed nothing.
        previous: Option<String>,
    },
    /// truST is removed from the computer.
    Removed,
    /// The operation failed at `step`.
    Failed {
        /// The step that failed.
        step: Step,
        /// Why, in words.
        error: String,
    },
}

impl fmt::Debug for Event {
    /// Prints the event without its token.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Installed {
                runtime,
                endpoint,
                cert_sha256,
                version,
                ..
            } => formatter
                .debug_struct("Installed")
                .field("runtime", runtime)
                .field("endpoint", endpoint)
                .field("cert_sha256", cert_sha256)
                .field("token", &"<redacted>")
                .field("version", version)
                .finish(),
            other => formatter.write_str(&other.json_line()),
        }
    }
}

impl Event {
    /// The event as one JSON line, without its newline.
    #[must_use]
    pub fn json_line(&self) -> String {
        self.json_line_with(None)
    }

    /// The event as one JSON line, without its newline, with `text`, the words that a person reads
    /// for it, when it has them (specification 34 TARGET-11, "Command line").
    #[must_use]
    pub fn json_line_with(&self, text: Option<&str>) -> String {
        let mut value = self.json_value();
        if let (Some(text), Value::Object(fields)) = (text, &mut value) {
            fields.insert(String::from("text"), Value::from(text));
        }
        value.to_string()
    }

    fn json_value(&self) -> Value {
        match self {
            Self::Started(step) => json!({"step": step.name(), "state": "started"}),
            Self::Done(step) => json!({"step": step.name(), "state": "done"}),
            Self::Progress { step, bytes, total } => {
                json!({"step": step.name(), "bytes": bytes, "total": total})
            }
            Self::AskHostKey {
                computer,
                fingerprint,
            } => json!({"ask": "host_key", "computer": computer, "fingerprint": fingerprint}),
            Self::AskPassword { user, computer } => {
                json!({"ask": "password", "user": user, "computer": computer})
            }
            Self::Installed {
                runtime,
                endpoint,
                cert_sha256,
                token,
                version,
            } => json!({
                "result": "installed",
                "runtime": runtime,
                "endpoint": endpoint,
                "cert_sha256": cert_sha256,
                "token": token,
                "version": version,
            }),
            Self::Updated { version, .. } => json!({"result": "updated", "version": version}),
            Self::Removed => json!({"result": "removed"}),
            Self::Failed { step, error } => {
                json!({"result": "failed", "step": step.name(), "error": error})
            }
        }
    }
}

/// An answer of the panel.
#[derive(Clone, PartialEq, Eq)]
pub enum Answer {
    /// The new host key is confirmed, or not.
    HostKey(bool),
    /// The password.
    Password(String),
}

impl fmt::Debug for Answer {
    /// Prints the answer without its password.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HostKey(confirmed) => write!(formatter, "HostKey({confirmed})"),
            Self::Password(_) => formatter.write_str("Password(<redacted>)"),
        }
    }
}

impl Answer {
    /// Reads one line of the input: `{"host_key":true}`, `{"host_key":false}` or
    /// `{"password":"<password>"}`. Anything else is no answer, which the operation takes as a
    /// refusal.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(line.trim()).ok()?;
        let object = value.as_object()?;
        if object.len() != 1 {
            return None;
        }
        if let Some(confirmed) = object.get("host_key") {
            return confirmed.as_bool().map(Self::HostKey);
        }
        object
            .get("password")
            .and_then(Value::as_str)
            .map(|password| Self::Password(password.to_string()))
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
