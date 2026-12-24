//! `trust-runtime ctl install`: uploads a program container to a stopped runtime and installs it,
//! over any control endpoint (specification 11, 6.8.1; specification 34, section 11.2 and PORT-05).
//!
//! The upload and the install are the library's (`trust_runtime::deployment::install`), which
//! every tool that installs a program shares; this command connects, prints the identity of the
//! installed program and, with `--restart`, starts it and waits until it runs.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail};
use serde_json::{json, Value};
use trust_runtime::deployment::clients::ProjectClients;
pub(super) use trust_runtime::deployment::install::{begin, free_upload, send_parts, step_failed};
use trust_runtime::deployment::install::{program, Installed, INSTALL_REPLY_TIMEOUT};
use trust_runtime_client::ControlClient;

use super::ClientTarget;

/// How long `--restart` waits for the program to run (specification 11, 6.8.1).
const RUNNING_WAIT: Duration = Duration::from_secs(10);

/// How often `--restart` asks for the state while it waits.
const STATUS_POLL: Duration = Duration::from_millis(100);

/// The waits of one install.
struct Waits {
    /// The wait for the reply to every request but `program.install`.
    reply: Duration,
    /// The wait for the reply to `program.install`.
    install: Duration,
    /// How long `--restart` waits for the state `running`.
    running: Duration,
    /// How often `--restart` asks for the state.
    poll: Duration,
}

/// The program that `--restart` started.
#[derive(Debug, PartialEq, Eq)]
struct Restarted {
    mode: String,
    state: String,
}

/// What a finished install tells the user.
#[derive(Debug, PartialEq, Eq)]
struct InstallReport {
    installed: Installed,
    restarted: Option<Restarted>,
}

impl InstallReport {
    /// The lines the command prints: the identity of the installed program, a line for each HMI
    /// binding that the install accepted as broken, and with `--restart` the mode and the state of
    /// the program that was started.
    fn render(&self) -> String {
        let installed = &self.installed;
        let mut lines = vec![format!(
            "installed sequence={} program_sha256={} bytes={}",
            installed.sequence, installed.program_sha256, installed.bytes
        )];
        lines.extend(
            installed
                .broken
                .iter()
                .map(|binding| format!("broken {binding}")),
        );
        if let Some(restarted) = &self.restarted {
            lines.push(format!(
                "restarted mode={} state={}",
                restarted.mode, restarted.state
            ));
        }
        lines.join("\n")
    }
}

/// Installs the program container in the file `container` into the runtime at `target`, and
/// prints the identity that the runtime gives the program. With `accept_broken_bindings` it
/// installs a program that breaks bindings of the runtime's HMI, and prints them. With `restart`,
/// `cold` or `warm`, it then starts the program and waits until it runs.
pub(super) fn run(
    target: &ClientTarget,
    container: &Path,
    restart: Option<&str>,
    accept_broken_bindings: bool,
) -> anyhow::Result<()> {
    let bytes = std::fs::read(container)
        .map_err(|error| anyhow!("cannot read the container {}: {error}", container.display()))?;
    let (mut client, reply_wait) = connect(target)?;
    let waits = Waits {
        reply: reply_wait,
        install: INSTALL_REPLY_TIMEOUT,
        running: RUNNING_WAIT,
        poll: STATUS_POLL,
    };
    let report = install(&mut client, &bytes, restart, accept_broken_bindings, &waits)?;
    outln!("{}", report.render());
    Ok(())
}

/// Opens the one control client's connection to `target`, with the waits of its endpoint: on a
/// runtime's socket on this computer a connection of 500 milliseconds and a reply of 750, and on a
/// chip's serial port, a computer elsewhere or a `tls://` endpoint 5 seconds each (specification
/// 11, 6.8.1); gives the connection and its wait for a reply.
pub(super) fn connect(target: &ClientTarget) -> anyhow::Result<(ControlClient, Duration)> {
    let client = target.open()?;
    Ok((client, target.endpoint.waits().1))
}

/// The steps of the install. When a step after `transfer.begin` fails, the upload is freed on the
/// runtime and the first failure is the result.
fn install(
    client: &mut ControlClient,
    container: &[u8],
    restart: Option<&str>,
    accept_broken_bindings: bool,
    waits: &Waits,
) -> anyhow::Result<InstallReport> {
    // A container holds a program and its record, and no project beside them.
    let installed = program(
        client,
        container,
        &ProjectClients::default(),
        accept_broken_bindings,
        waits.reply,
        waits.install,
    )?;
    let restarted = restart
        .map(|mode| restart_and_wait(client, mode, waits))
        .transpose()?;
    Ok(InstallReport {
        installed,
        restarted,
    })
}

/// Starts the installed program (`restart`) and asks `status` until the program runs.
fn restart_and_wait(
    client: &mut ControlClient,
    mode: &str,
    waits: &Waits,
) -> anyhow::Result<Restarted> {
    client
        .request("restart", Some(json!({ "mode": mode })))
        .map_err(|error| step_failed("restart", &error))?;
    let started = Instant::now();
    loop {
        let status = client
            .request("status", None)
            .map_err(|error| step_failed("status", &error))?;
        let state = status
            .get("state")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("status: the reply has no state"))?;
        match state {
            "running" => {
                return Ok(Restarted {
                    mode: mode.to_string(),
                    state: state.to_string(),
                });
            }
            "faulted" => {
                let fault = status
                    .get("fault")
                    .and_then(Value::as_str)
                    .unwrap_or("no reason is given");
                bail!("the installed program faulted when it started: {fault}");
            }
            _ => {}
        }
        if started.elapsed() >= waits.running {
            bail!(
                "the program is not running {} seconds after the restart: its state is {state}",
                waits.running.as_secs()
            );
        }
        std::thread::sleep(waits.poll);
    }
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
