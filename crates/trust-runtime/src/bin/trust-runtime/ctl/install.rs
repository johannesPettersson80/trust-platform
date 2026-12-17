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
use trust_runtime::control::ControlEndpoint;
pub(super) use trust_runtime::deployment::install::{begin, free_upload, send_parts, step_failed};
use trust_runtime::deployment::install::{program, Installed, INSTALL_REPLY_TIMEOUT};
use trust_runtime_client::{ControlClient, ControlEndpoint as ClientEndpoint};

use super::{
    connect_shared, CtlEndpoint, ResolvedControlTarget, CONTROL_CONNECT_TIMEOUT,
    CONTROL_IO_TIMEOUT, MAX_CONTROL_RESPONSE_BYTES, NETWORK_IO_TIMEOUT, SERIAL_IO_TIMEOUT,
};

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
    target: &ResolvedControlTarget,
    container: &Path,
    restart: Option<&str>,
    accept_broken_bindings: bool,
) -> anyhow::Result<()> {
    let bytes = std::fs::read(container)
        .map_err(|error| anyhow!("cannot read the container {}: {error}", container.display()))?;
    let (mut client, reply_wait) = connect(&target.endpoint, target.auth_token.as_deref())?;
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

/// Connects the shared client to `endpoint`, with the waits that the endpoint has: on a socket of
/// this computer a connection of 500 milliseconds and a reply of 750, on a chip's serial port a
/// reply of 5 seconds, and on a chip's network a connection and a reply of 5 seconds each
/// (specification 11, 6.8.1).
pub(super) fn connect(
    endpoint: &CtlEndpoint,
    token: Option<&str>,
) -> anyhow::Result<(ControlClient, Duration)> {
    let (endpoint, connect_wait, reply_wait, cert_sha256) = match endpoint {
        CtlEndpoint::Socket(ControlEndpoint::Tcp(address)) => (
            ClientEndpoint::Tcp(address.to_string()),
            CONTROL_CONNECT_TIMEOUT,
            CONTROL_IO_TIMEOUT,
            None,
        ),
        // The resolver turns a `tls://` endpoint into `CtlEndpoint::Tls`, so a socket of this
        // computer is never one; it is reached as the client reaches any `tls://` endpoint.
        CtlEndpoint::Socket(ControlEndpoint::Tls(address)) => (
            ClientEndpoint::Tls(address.to_string()),
            NETWORK_IO_TIMEOUT,
            NETWORK_IO_TIMEOUT,
            None,
        ),
        #[cfg(unix)]
        CtlEndpoint::Socket(ControlEndpoint::Unix(path)) => (
            ClientEndpoint::Unix(path.clone()),
            CONTROL_CONNECT_TIMEOUT,
            CONTROL_IO_TIMEOUT,
            None,
        ),
        CtlEndpoint::Serial(serial) => (
            serial.clone(),
            CONTROL_CONNECT_TIMEOUT,
            SERIAL_IO_TIMEOUT,
            None,
        ),
        CtlEndpoint::Network(host) => (host.clone(), NETWORK_IO_TIMEOUT, NETWORK_IO_TIMEOUT, None),
        CtlEndpoint::Tls {
            endpoint,
            cert_sha256,
        } => (
            endpoint.clone(),
            NETWORK_IO_TIMEOUT,
            NETWORK_IO_TIMEOUT,
            cert_sha256.as_deref(),
        ),
    };
    let client = connect_shared(&endpoint, token, connect_wait, cert_sha256)?
        .with_response_limit(MAX_CONTROL_RESPONSE_BYTES);
    client.set_timeout(reply_wait)?;
    Ok((client, reply_wait))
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
    let installed = program(
        client,
        container,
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
