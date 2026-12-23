//! Uploading a program container to a stopped runtime and installing it, or a program image to a
//! running one and changing its program to it, over any control endpoint (specification 11, 6.8.1;
//! specification 34, sections 11.2, 11.3 and PORT-05).
//!
//! Before the upload, what the program needs is checked against what the runtime implements, so that
//! a program which the runtime would refuse for it is not sent (`needs`). The upload is
//! `transfer.begin` and one `transfer.part` for each part of the program; then
//! `program.install` installs a container, or `bytecode.reload` changes the running program to an
//! image. Every request goes through the shared control client, so the same code installs through
//! a chip's serial port, a Unix socket and loopback TCP, for `trust-runtime ctl install` and for
//! every other tool that installs a program. Starting the installed program is the caller's.

use std::time::Duration;

use anyhow::{anyhow, bail, ensure};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use trust_runtime_client::{ControlClient, ControlError};

use super::clients::ProjectClients;

#[path = "needs.rs"]
mod needs;
#[cfg(test)]
pub(crate) use needs::tests::small_image;
pub use needs::EarlierRelease;

/// The longest part of an upload (specification 34, PORT-05): every part but the last has the
/// size that `transfer.begin` names, and a full part's base64 fits a chip's frame.
const PART_BYTES_MAX: usize = 4_096;

/// How often a part is sent: once, and again after each wait that runs out, twice at most. The
/// runtime acknowledges the repeat of a part it has received (specification 34, PORT-05).
const PART_ATTEMPTS: u32 = 3;

/// The wait for the reply to `program.install` on every endpoint: the runtime writes the program
/// before it replies, a chip one erase unit per loop pass (specification 11, 6.8.1).
pub const INSTALL_REPLY_TIMEOUT: Duration = Duration::from_mins(2);

/// The identity that the reply to `program.install` gives the installed program, and the HMI
/// bindings that the install accepted as broken, each as `<file>:<line>: <message>`.
#[derive(Debug, PartialEq, Eq)]
pub struct Installed {
    /// The install sequence that the runtime gave the program.
    pub sequence: u64,
    /// The SHA-256 of the installed program, as 64 lowercase hexadecimal digits.
    pub program_sha256: String,
    /// The length of the installed program.
    pub bytes: u64,
    /// The HMI bindings that the install accepted as broken.
    pub broken: Vec<String>,
    /// The clients of the project that the runtime took, by their names. `None` where the reply does
    /// not say it: a runtime that does not know them, or a request that brought none.
    pub clients: Option<Vec<String>>,
}

/// What became of the program of an Online Change, as the reply to `bytecode.reload` says
/// (specification 34 §11.3).
#[derive(Debug, PartialEq, Eq)]
pub enum ChangeKept {
    /// The runtime installed it: it is the installed program, which a start after a stop runs.
    Installed {
        /// The install sequence that the runtime gave the program.
        sequence: u64,
        /// The SHA-256 of the installed program, as 64 lowercase hexadecimal digits.
        program_sha256: String,
    },
    /// The runtime's program store refused it, for this reason: the change runs, and a start
    /// after a stop runs the program installed before it.
    NotInstalled(String),
    /// The runtime holds it in memory only: a start after a stop runs the installed program.
    InMemory,
}

/// An upload that the runtime has opened.
pub struct Upload {
    /// The id of the upload: 16 hexadecimal digits.
    pub transfer: String,
    /// The size of every part but the last.
    part_bytes: usize,
}

/// Uploads the program container `container` and installs it (`program.install`) with `project`, the
/// clients and the allowed addresses of its project, waiting `install_wait` for the install's reply
/// and `reply_wait` for every other reply. With `accept_broken_bindings` it installs a program that
/// breaks bindings of the runtime's HMI. A program that needs what the runtime does not implement is
/// refused before the upload (specification 34 §5.1.1). When a step after `transfer.begin` fails, the
/// upload is freed on the runtime and the first failure is the result.
///
/// # Errors
///
/// The program needs what the runtime lacks, the link fails, the runtime refuses a step, or a reply
/// does not say what the step needs.
pub fn program(
    client: &mut ControlClient,
    container: &[u8],
    project: &ProjectClients,
    accept_broken_bindings: bool,
    reply_wait: Duration,
    install_wait: Duration,
) -> anyhow::Result<Installed> {
    needs::check_container(client, container)?;
    uploaded(client, container, reply_wait, |client, transfer| {
        commit(
            client,
            transfer,
            project,
            accept_broken_bindings,
            reply_wait,
            install_wait,
        )
    })
}

/// Uploads the program image `image` and changes the running program to it between two cycles
/// (`bytecode.reload`, specification 34 §11.3), waiting `change_wait` for the change's reply and
/// `reply_wait` for every other reply. A runtime with a program store installs the changed
/// program, which a start after a stop then runs; the result says what became of it. A program
/// that breaks bindings of the runtime's HMI is refused, and one that needs what the runtime does not
/// implement before the upload (specification 34 §5.1.1). When a step after `transfer.begin`
/// fails, the upload is freed on the runtime and the first failure is the result.
///
/// # Errors
///
/// The program needs what the runtime lacks, the link fails, the runtime refuses a step, or its reply
/// does not say that the program changed.
pub fn online_change(
    client: &mut ControlClient,
    image: &[u8],
    reply_wait: Duration,
    change_wait: Duration,
) -> anyhow::Result<ChangeKept> {
    needs::check_image(client, image)?;
    uploaded(client, image, reply_wait, |client, transfer| {
        client.set_timeout(change_wait)?;
        let reply = client
            .request("bytecode.reload", Some(json!({ "transfer": transfer })))
            .map_err(|error| step_failed("bytecode.reload", &error))?;
        client.set_timeout(reply_wait)?;
        ensure!(
            reply.get("status").and_then(Value::as_str) == Some("reloaded"),
            "bytecode.reload: the reply does not say that the program changed: {reply}"
        );
        change_kept(&reply)
    })
}

/// What the reply to an applied `bytecode.reload` says became of its program: `installed` with
/// its identity, `install_error` with the store's reason, or neither for a program held in memory.
fn change_kept(reply: &Value) -> anyhow::Result<ChangeKept> {
    if let Some(installed) = reply.get("installed") {
        let sequence = installed
            .get("sequence")
            .and_then(Value::as_u64)
            .ok_or_else(|| anyhow!("bytecode.reload: the installed program has no sequence"))?;
        let program_sha256 = installed
            .get("program_sha256")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                anyhow!("bytecode.reload: the installed program has no program_sha256")
            })?;
        return Ok(ChangeKept::Installed {
            sequence,
            program_sha256: program_sha256.to_owned(),
        });
    }
    Ok(match reply.get("install_error").and_then(Value::as_str) {
        Some(reason) => ChangeKept::NotInstalled(reason.to_owned()),
        None => ChangeKept::InMemory,
    })
}

/// Uploads `bytes` and gives the finished upload to `step`, the request that takes it. When a
/// step after `transfer.begin` fails, the upload is freed on the runtime, with the wait
/// `reply_wait` again, and the first failure is the result.
fn uploaded<T>(
    client: &mut ControlClient,
    bytes: &[u8],
    reply_wait: Duration,
    step: impl FnOnce(&mut ControlClient, &str) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let upload = begin(client, bytes, false)?;
    let result = send_parts(client, &upload, bytes).and_then(|()| step(client, &upload.transfer));
    if result.is_err() {
        // A client that cannot take its wait back cannot reach the runtime either.
        let _ = client.set_timeout(reply_wait);
        free_upload(client, &upload.transfer);
    }
    result
}

/// Opens the upload with the length and the SHA-256 of the container (`transfer.begin`), or of a
/// firmware image with `"for": "firmware"` (specification 34 TARGET-04).
///
/// # Errors
///
/// The link fails, the runtime refuses the upload, or its reply names no transfer or a part size
/// that is not a whole number from 1 to 4,096.
pub fn begin(
    client: &mut ControlClient,
    container: &[u8],
    firmware: bool,
) -> anyhow::Result<Upload> {
    let mut params = json!({ "bytes": container.len(), "sha256": sha256_hex(container) });
    if firmware {
        params["for"] = json!("firmware");
    }
    let reply = client
        .request("transfer.begin", Some(params))
        .map_err(|error| step_failed("transfer.begin", &error))?;
    let transfer = reply
        .get("transfer")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| anyhow!("transfer.begin: the reply names no transfer"))?;
    let Some(part_bytes) = reply
        .get("part_bytes")
        .and_then(Value::as_u64)
        .and_then(|bytes| usize::try_from(bytes).ok())
        .filter(|bytes| (1..=PART_BYTES_MAX).contains(bytes))
    else {
        // The upload is open, and no part of this size can be sent to it.
        free_upload(client, transfer);
        bail!("transfer.begin: part_bytes is not a whole number from 1 to {PART_BYTES_MAX}");
    };
    Ok(Upload {
        transfer: transfer.to_string(),
        part_bytes,
    })
}

/// Sends the container in order, one `transfer.part` for each part of the upload's size.
///
/// # Errors
///
/// The link fails, the runtime refuses a part, or its reply names another next offset.
pub fn send_parts(
    client: &mut ControlClient,
    upload: &Upload,
    container: &[u8],
) -> anyhow::Result<()> {
    for (index, part) in container.chunks(upload.part_bytes).enumerate() {
        send_part(client, &upload.transfer, index * upload.part_bytes, part)?;
    }
    Ok(())
}

/// Sends one part with its CRC-32 and checks the next offset of the reply. A part whose reply
/// does not come in time is sent again, up to `PART_ATTEMPTS` times in all: the runtime
/// acknowledges the repeat of a part it has received (specification 34, PORT-05).
fn send_part(
    client: &mut ControlClient,
    transfer: &str,
    offset: usize,
    part: &[u8],
) -> anyhow::Result<()> {
    let params = json!({
        "transfer": transfer,
        "offset": offset,
        "data": STANDARD.encode(part),
        "crc32": format!("{:08x}", crc32fast::hash(part)),
    });
    let next_offset = u64::try_from(offset + part.len()).ok();
    let mut attempts = 0;
    loop {
        attempts += 1;
        match client.request("transfer.part", Some(params.clone())) {
            Ok(reply) => {
                ensure!(
                    reply.get("next_offset").and_then(Value::as_u64) == next_offset,
                    "transfer.part at offset {offset}: the reply does not say that the next part \
                     is at {}",
                    offset + part.len()
                );
                return Ok(());
            }
            Err(ControlError::Transport { .. }) if attempts < PART_ATTEMPTS => {}
            Err(error) => {
                return Err(step_failed(
                    &format!("transfer.part at offset {offset}"),
                    &error,
                ));
            }
        }
    }
}

/// Installs the finished upload (`program.install`), waiting `install_wait` for the reply, as
/// long as the install takes, and `reply_wait` again after it, and returns the identity that the
/// reply gives the program and the HMI bindings that it accepted as broken.
/// `accept_broken_bindings` is sent only when it is set.
fn commit(
    client: &mut ControlClient,
    transfer: &str,
    project: &ProjectClients,
    accept_broken_bindings: bool,
    reply_wait: Duration,
    install_wait: Duration,
) -> anyhow::Result<Installed> {
    client.set_timeout(install_wait)?;
    let mut params = Map::from_iter([("transfer".to_owned(), json!(transfer))]);
    if accept_broken_bindings {
        params.insert("accept_broken_bindings".to_owned(), json!(true));
    }
    project.write_to(&mut params);
    let reply = client
        .request("program.install", Some(Value::Object(params)))
        .map_err(|error| step_failed("program.install", &error))?;
    client.set_timeout(reply_wait)?;
    ensure!(
        reply.get("status").and_then(Value::as_str) == Some("installed"),
        "program.install: the reply does not say that the program is installed: {reply}"
    );
    let number = |name: &str| {
        reply
            .get(name)
            .and_then(Value::as_u64)
            .ok_or_else(|| anyhow!("program.install: the reply has no {name}"))
    };
    let program_sha256 = reply
        .get("program_sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("program.install: the reply has no program_sha256"))?;
    Ok(Installed {
        sequence: number("sequence")?,
        program_sha256: program_sha256.to_string(),
        bytes: number("bytes")?,
        broken: broken_bindings(&reply)?,
        clients: taken_clients(&reply)?,
    })
}

/// The clients that the reply to `program.install` lists as taken (specification 34 §11.2).
fn taken_clients(reply: &Value) -> anyhow::Result<Option<Vec<String>>> {
    let Some(clients) = reply.get("clients") else {
        return Ok(None);
    };
    let names = clients.as_array().and_then(|clients| {
        let names = clients
            .iter()
            .map(|client| client.as_str().map(str::to_owned));
        names.collect::<Option<Vec<_>>>()
    });
    names
        .map(Some)
        .ok_or_else(|| anyhow!("program.install: the reply's clients are not names: {reply}"))
}

/// The HMI bindings that the reply to `program.install` lists as broken, each as
/// `<file>:<line>: <message>` (specification 39 §16.4 item 6); none when it lists none.
fn broken_bindings(reply: &Value) -> anyhow::Result<Vec<String>> {
    let Some(broken) = reply.get("broken") else {
        return Ok(Vec::new());
    };
    let refused = || {
        anyhow!("program.install: the reply's broken bindings are not each a file, a line and a message: {reply}")
    };
    broken
        .as_array()
        .ok_or_else(refused)?
        .iter()
        .map(|binding| {
            let file = binding.get("file").and_then(Value::as_str);
            let line = binding.get("line").and_then(Value::as_u64);
            let message = binding.get("message").and_then(Value::as_str);
            match (file, line, message) {
                (Some(file), Some(line), Some(message)) => Ok(format!("{file}:{line}: {message}")),
                _ => Err(refused()),
            }
        })
        .collect()
}

/// Frees the upload on the runtime after a failure, so that none stays open and blocks the next
/// install with `transfer busy`. The failure that is reported is the first one: an abort that
/// fails too (the upload is gone, or so is the link) changes nothing.
pub fn free_upload(client: &mut ControlClient, transfer: &str) {
    let _ = client.request("transfer.abort", Some(json!({ "transfer": transfer })));
}

/// A step of a transfer that failed: its text is the runtime's own, with the code when it gives one.
#[derive(Debug)]
pub struct StepFailed {
    step: String,
    /// What the client says of it.
    pub error: ControlError,
}

impl std::fmt::Display for StepFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} failed: {}", self.step, self.error)?;
        match &self.error {
            ControlError::Refused {
                code: Some(code), ..
            } => write!(f, " ({code})"),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for StepFailed {}

/// The failure of `step` with the runtime's own text, and its code when it gives one.
#[must_use]
pub fn step_failed(step: &str, error: &ControlError) -> anyhow::Error {
    let error = error.clone();
    let step = step.to_owned();
    StepFailed { step, error }.into()
}

/// The SHA-256 of `bytes` as 64 lowercase hexadecimal digits.
fn sha256_hex(bytes: &[u8]) -> String {
    let digest: [u8; 32] = Sha256::digest(bytes).into();
    hex::encode(digest)
}
