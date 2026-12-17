//! `trust-runtime computer install|update|remove`: truST on a Linux computer over SSH
//! (specification 34 TARGET-11, "Command line").
//!
//! The steps are the library's (`trust_runtime::computer_install`). This module reads the command
//! line and lets the steps report to the person on the terminal, or with `--json` to the panel in
//! JSON lines. On the terminal each step is one line on the error output, the questions are asked
//! there, the password without echo, and the end is printed on the output. Both show the same
//! words ([`Words`]): the JSON lines carry them as `text`.

use std::io::{self, IsTerminal, Write};

use dialoguer::{theme::ColorfulTheme, Confirm, Password};
use trust_runtime::computer_install::events::{Event, Step};
use trust_runtime::computer_install::flow::{self, Failure};
use trust_runtime::computer_install::interaction::{Interaction, JsonLines};
use trust_runtime::computer_install::ssh::SshConnector;
use trust_runtime::computer_install::system::SystemTools;
use trust_runtime::computer_install::target::SshTarget;

use crate::cli::{ComputerAction, ComputerSshArgs};
use crate::style;

/// What the command does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Install,
    Update,
    Remove { delete_projects: bool },
}

/// Runs `trust-runtime computer`.
pub fn run_computer(action: ComputerAction) -> anyhow::Result<()> {
    let (args, operation, name, from) = match action {
        ComputerAction::Install { ssh, name, from } => (ssh, Operation::Install, name, from),
        ComputerAction::Update { ssh, from } => (ssh, Operation::Update, String::new(), from),
        ComputerAction::Remove {
            ssh,
            delete_projects,
        } => (
            ssh,
            Operation::Remove { delete_projects },
            String::new(),
            None,
        ),
    };
    let ComputerSshArgs { ssh, key, json } = args;
    let target = SshTarget::parse(&ssh).map_err(anyhow::Error::msg)?;
    let mut tools = SystemTools::new(key, from).map_err(anyhow::Error::msg)?;
    let mut connector = SshConnector::new().map_err(anyhow::Error::msg)?;
    let words = Words::new(&target, operation, flow::Tools::version(&tools));
    let outcome = if json {
        let texts = words.clone();
        let mut panel = JsonLines::new(io::stdin().lock(), io::stdout().lock())
            .with_texts(move |event| texts.text(event));
        run(
            operation,
            &mut connector,
            &mut tools,
            &mut panel,
            &target,
            &name,
        )
    } else {
        let mut person = Terminal::new(io::stderr(), words.clone());
        run(
            operation,
            &mut connector,
            &mut tools,
            &mut person,
            &target,
            &name,
        )
    };
    for warning in tools.take_warnings() {
        eprintln!("{}", style::warning(format!("Warning: {warning}")));
    }
    match outcome {
        Ok(event) => {
            if !json {
                print!("{}", end_text(&words, &event));
                io::stdout().flush()?;
            }
            Ok(())
        }
        // `--json` reported the failure in its result line; the error output says it too.
        Err(failure) => Err(anyhow::Error::msg(failure.error)),
    }
}

fn run(
    operation: Operation,
    connector: &mut SshConnector,
    tools: &mut SystemTools,
    io: &mut dyn Interaction,
    target: &SshTarget,
    name: &str,
) -> Result<Event, Failure> {
    match operation {
        Operation::Install => flow::install(connector, tools, io, target, name),
        Operation::Update => flow::update(connector, tools, io, target),
        Operation::Remove { delete_projects } => {
            flow::remove(connector, tools, io, target, delete_projects)
        }
    }
}

/// The words that a person reads for the operation's events: on the terminal, and with `--json` as
/// each line's `text` (specification 34 TARGET-11, "Command line").
#[derive(Clone, Debug)]
struct Words {
    computer: String,
    user: String,
    port: u16,
    operation: Operation,
    version: String,
}

impl Words {
    fn new(target: &SshTarget, operation: Operation, version: String) -> Self {
        Self {
            computer: target.computer.clone(),
            user: target.user.clone(),
            port: target.port,
            operation,
            version,
        }
    }

    /// The step in words, as it is shown when it starts.
    fn step(&self, step: Step) -> String {
        let Self {
            computer,
            user,
            port,
            version,
            ..
        } = self;
        let update = self.operation == Operation::Update;
        match step {
            Step::Connect => format!("Connecting to {computer} on port {port}"),
            Step::SignIn => format!("Signing in as {user}"),
            Step::Check => format!("Checking {computer}"),
            Step::Package => format!("Getting the runtime package of truST {version}"),
            Step::Send => format!("Sending the package to {computer}"),
            Step::Install => format!("Installing truST {version}"),
            Step::Service if update => format!("Switching the runtimes to truST {version}"),
            Step::Service => String::from("Starting the runtime's service"),
            Step::Ready if update => String::from("Waiting for the runtimes to answer"),
            Step::Ready => String::from("Waiting for the runtime to answer"),
            Step::Remove => format!("Removing truST from {computer}"),
        }
    }

    /// The question for `computer`'s new host key.
    fn host_key(computer: &str, fingerprint: &str) -> String {
        format!(
            "{computer} is not known to truST. Its host key's fingerprint is\n  {fingerprint}\n\
             Compare it with the computer's own (`ssh-keygen -lf \
             /etc/ssh/ssh_host_ed25519_key.pub` on it) before you trust it."
        )
    }

    /// The question for the password of `user` on `computer`.
    fn password(user: &str, computer: &str) -> String {
        format!("Password of {user} on {computer}")
    }

    /// What the end of an operation that succeeded says, without an install's endpoint, sum and
    /// token.
    fn end(&self, event: &Event) -> Option<String> {
        let computer = &self.computer;
        let text = match event {
            Event::Installed {
                runtime, version, ..
            } => format!("The runtime {runtime} runs truST {version} on {computer}."),
            Event::Updated {
                version,
                previous: None,
            } => format!("{computer} runs truST {version} already."),
            Event::Updated {
                version,
                previous: Some(previous),
            } => format!(
                "{computer} runs truST {version}, updated from {previous}. Build each project with \
                 truST {version} and download it again: until then its runtime waits in Stopped \
                 and keeps its retained values."
            ),
            Event::Removed => match self.operation {
                Operation::Remove {
                    delete_projects: true,
                } => format!(
                    "truST is removed from {computer}, with the projects and their retained \
                     values."
                ),
                _ => format!(
                    "truST is removed from {computer}. The projects and their retained values \
                     stay in /var/opt/trust."
                ),
            },
            _ => return None,
        };
        Some(text)
    }

    /// The words of `event` that a person reads: a step that starts, a question, and the end of an
    /// operation that succeeded. A failure's words are its error.
    fn text(&self, event: &Event) -> Option<String> {
        match event {
            Event::Started(step) => Some(self.step(*step)),
            Event::AskHostKey {
                computer,
                fingerprint,
            } => Some(Self::host_key(computer, fingerprint)),
            Event::AskPassword { user, computer } => Some(Self::password(user, computer)),
            other => self.end(other),
        }
    }
}

/// The person on the terminal: each step on `out`, the error output, and the questions asked
/// there.
struct Terminal<W> {
    out: W,
    words: Words,
    /// The bytes of the step's progress last shown.
    shown: u64,
}

impl<W: Write> Terminal<W> {
    fn new(out: W, words: Words) -> Self {
        Self {
            out,
            words,
            shown: 0,
        }
    }

    /// The progress of a download or a sending, every tenth of it, or every 5 MB when its length
    /// is unknown.
    fn progress(&mut self, bytes: u64, total: Option<u64>) {
        let step = total.map_or(5 << 20, |total| (total / 10).max(1));
        let finished = total.is_some_and(|total| bytes == total);
        if bytes < self.shown + step && !finished {
            return;
        }
        self.shown = bytes;
        let line = match total {
            Some(total) => format!("  {} of {} MB", megabytes(bytes), megabytes(total)),
            None => format!("  {} MB", megabytes(bytes)),
        };
        let _ = writeln!(self.out, "{line}");
    }
}

impl<W: Write> Interaction for Terminal<W> {
    fn report(&mut self, event: &Event) {
        match event {
            Event::Started(step) => {
                self.shown = 0;
                let words = self.words.step(*step);
                let _ = writeln!(self.out, "{words}...");
            }
            Event::Progress { bytes, total, .. } => self.progress(*bytes, *total),
            // The end is printed by the command; the questions ask for themselves.
            _ => {}
        }
    }

    fn confirm_host_key(&mut self, computer: &str, fingerprint: &str) -> bool {
        let _ = writeln!(self.out, "{}", Words::host_key(computer, fingerprint));
        if !answers_on_terminal() {
            let _ = writeln!(self.out, "{NOT_A_TERMINAL}");
            return false;
        }
        Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt("Trust this host key and sign in?")
            .default(false)
            .interact()
            .unwrap_or(false)
    }

    fn password(&mut self, user: &str, computer: &str) -> Option<String> {
        if !answers_on_terminal() {
            let _ = writeln!(self.out, "{NOT_A_TERMINAL}");
            return None;
        }
        Password::with_theme(&ColorfulTheme::default())
            .with_prompt(Words::password(user, computer))
            .interact()
            .ok()
    }
}

const NOT_A_TERMINAL: &str =
    "The input is not a terminal, so nothing can be asked: run the command on a terminal, or with \
     --json to answer in JSON lines.";

/// Whether a question can be answered: the input and the error output, where it is asked, are a
/// terminal.
fn answers_on_terminal() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

/// `bytes` in megabytes with one decimal.
fn megabytes(bytes: u64) -> String {
    let megabytes = bytes as f64 / f64::from(1 << 20);
    format!("{megabytes:.1}")
}

/// What the command prints at the end of an operation that succeeded ([`Words::end`]): for an
/// install also the runtime's endpoint, its certificate's sum and its token, which is shown only
/// this once.
fn end_text(words: &Words, event: &Event) -> String {
    let Some(end) = words.end(event) else {
        return format!("{}\n", event.json_line());
    };
    match event {
        Event::Installed {
            endpoint,
            cert_sha256,
            token,
            ..
        } => format!(
            "{end}\n  endpoint     {endpoint}\n  certificate  {cert_sha256}\n  token        \
             {token}\nThe token is shown only now: keep it where you keep passwords. Reach the \
             runtime with\n  trust-runtime ctl --endpoint {endpoint} --token <token> status\n"
        ),
        Event::Removed
            if words.operation
                == (Operation::Remove {
                    delete_projects: false,
                }) =>
        {
            format!("{end} `trust-runtime computer remove --delete-projects` deletes them too.\n")
        }
        _ => format!("{end}\n"),
    }
}

#[cfg(test)]
#[path = "computer/tests.rs"]
mod tests;
