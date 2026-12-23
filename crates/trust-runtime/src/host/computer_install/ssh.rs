//! The SSH client of the computer install (specification 34 TARGET-11, "Signing in"): it
//! implements the connection that the steps run against, [`Connector`] and [`Remote`], with the
//! `russh` crate, so that the install needs no `ssh` program, and it makes truST's own key.
//!
//! The steps are synchronous. The client owns a current-thread `tokio` runtime and runs every call
//! of `russh` to its end with `block_on`; a connection's session makes progress only while such a
//! call runs.
//!
//! `russh` is built without its `key-rsa` feature, whose `rsa` crate carries RUSTSEC-2023-0071, so
//! the client negotiates Ed25519 host keys and signs in with Ed25519 keys alone.

use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use russh::client::{self, AuthResult, Handle, Handler, Msg};
#[cfg(unix)]
use russh::keys::agent::client::AgentClient;
#[cfg(unix)]
use russh::keys::agent::AgentIdentity;
use russh::keys::ssh_key::private::Ed25519Keypair;
use russh::keys::ssh_key::LineEnding;
use russh::keys::{
    load_secret_key, Algorithm, PrivateKey, PrivateKeyWithHashAlg, PublicKey,
    PublicKeyOrCertificate,
};
#[cfg(unix)]
use russh::AgentAuthError;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
#[cfg(unix)]
use tokio::net::UnixStream;
use tokio::net::{lookup_host, TcpStream};
use tokio::runtime::Runtime;

use super::known_hosts::{create_private_folder, HostKey};
use super::remote::{Connector, Credential, Output, Remote, SignInError};
use super::target::SshTarget;

/// How long a computer has to answer when truST connects to it: the connection and the key
/// exchange.
const CONNECT_WITHIN: Duration = Duration::from_secs(10);

/// How long a computer has to finish one command.
const COMMAND_WITHIN: Duration = Duration::from_secs(10 * 60);

/// The size of the pieces in which a file is sent.
const CHUNK: usize = 64 * 1024;

/// The host key that a computer presented, as the judge saw it.
#[derive(Clone, Default)]
struct Presented(Arc<Mutex<Option<HostKey>>>);

impl Presented {
    fn record(&self, key: HostKey) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(key);
    }

    fn take(&self) -> Option<HostKey> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Decides whether a connection goes on once the computer has shown its host key: it records the
/// key and accepts it only when it is `accepts`. Without a key to accept it refuses every key, so
/// that the connection ends before anything is signed in.
struct Judge {
    accepts: Option<HostKey>,
    presented: Presented,
}

impl Handler for Judge {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let key = key.public_key();
        let presented = HostKey {
            algorithm: key.algorithm().as_str().to_string(),
            blob: key.to_bytes()?,
        };
        let accepted = self.accepts.as_ref() == Some(&presented);
        self.presented.record(presented);
        Ok(accepted)
    }
}

/// Connects to computers over SSH and signs in to them. Its calls wait on a runtime of their own,
/// so they are made from a thread that no `tokio` runtime runs: inside one, `block_on` panics.
pub struct SshConnector {
    runtime: Arc<Runtime>,
    /// How long a computer has to answer: `CONNECT_WITHIN`.
    connect_within: Duration,
}

impl SshConnector {
    /// A connector, with the runtime that its connections run on.
    ///
    /// # Errors
    ///
    /// The runtime cannot be started.
    pub fn new() -> Result<Self, String> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| Self {
                runtime: Arc::new(runtime),
                connect_within: CONNECT_WITHIN,
            })
            .map_err(|error| format!("truST's SSH client did not start: {error}"))
    }
}

impl Connector for SshConnector {
    type Remote = SshRemote;

    fn host_key(&mut self, target: &SshTarget) -> Result<HostKey, String> {
        let presented = Presented::default();
        let judge = Judge {
            accepts: None,
            presented: presented.clone(),
        };
        let connected = self
            .runtime
            .block_on(connect(target, judge, self.connect_within));
        // The judge refuses every key, so the connection ends once the key is shown: what is left
        // of it is the key. Without one, the connection failed before.
        match presented.take() {
            Some(key) => Ok(key),
            None => Err(connected
                .err()
                .unwrap_or_else(|| nameless(&target.computer))),
        }
    }

    fn sign_in(
        &mut self,
        target: &SshTarget,
        expected: &HostKey,
        credentials: &[Credential],
    ) -> Result<SshRemote, SignInError> {
        let presented = Presented::default();
        let judge = Judge {
            accepts: Some(expected.clone()),
            presented: presented.clone(),
        };
        let within = self.connect_within;
        let handle = self.runtime.block_on(async {
            let mut handle = match connect(target, judge, within).await {
                Ok(handle) => handle,
                Err(reason) => {
                    return Err(match presented.take() {
                        Some(key) if key != *expected => SignInError::HostKeyChanged(key),
                        _ => SignInError::Failed(reason),
                    });
                }
            };
            // The judge refuses another key than `expected`; this holds the connection to the
            // same rule, so that no credential is sent to a computer that showed another key.
            match presented.take() {
                Some(key) if key == *expected => {}
                Some(key) => return Err(SignInError::HostKeyChanged(key)),
                None => {
                    return Err(SignInError::Failed(nameless(&target.computer)));
                }
            }
            authenticate(&mut handle, target, credentials).await?;
            Ok::<_, SignInError>(handle)
        })?;
        Ok(SshRemote {
            handle,
            runtime: Arc::clone(&self.runtime),
            computer: target.computer.clone(),
            within: COMMAND_WITHIN,
        })
    }
}

/// Connects to `target` and carries the key exchange through, with `judge` deciding on the host
/// key, all within `within`.
async fn connect(
    target: &SshTarget,
    judge: Judge,
    within: Duration,
) -> Result<Handle<Judge>, String> {
    let silent = || {
        format!(
            "{} does not answer on port {}. Is it switched on, in this network, and is SSH turned \
             on there?",
            target.computer, target.port
        )
    };
    let attempt = async {
        let addresses: Vec<_> = lookup_host((target.computer.as_str(), target.port))
            .await
            .map_err(|_| unknown(&target.computer))?
            .collect();
        let stream = TcpStream::connect(addresses.as_slice())
            .await
            .map_err(|error| match error.kind() {
                ErrorKind::ConnectionRefused
                | ErrorKind::TimedOut
                | ErrorKind::HostUnreachable
                | ErrorKind::NetworkUnreachable => silent(),
                _ => failed(&target.computer, &error),
            })?;
        // The messages of a command and its answer are small: they are not held back to fill a
        // packet.
        let _ = stream.set_nodelay(true);
        client::connect_stream(Arc::new(client::Config::default()), stream, judge)
            .await
            .map_err(|error| describe(&target.computer, &error))
    };
    tokio::time::timeout(within, attempt)
        .await
        .unwrap_or_else(|_| Err(silent()))
}

/// Signs in as `target`'s user with the first of `credentials` that the computer accepts.
async fn authenticate(
    handle: &mut Handle<Judge>,
    target: &SshTarget,
    credentials: &[Credential],
) -> Result<(), SignInError> {
    for credential in credentials {
        let accepted = match credential {
            Credential::KeyFile(file) => with_key_file(handle, target, file).await?,
            Credential::Agent => with_agent(handle, target).await?,
            Credential::Password(password) => {
                let result = handle
                    .authenticate_password(target.user.as_str(), password.as_str())
                    .await;
                verdict(handle, &target.computer, result)?
            }
        };
        if accepted {
            return Ok(());
        }
    }
    Err(SignInError::Refused)
}

/// Whether the computer accepted an attempt to sign in. A connection that is gone is a failure,
/// not a refusal.
fn verdict<E>(
    handle: &Handle<Judge>,
    computer: &str,
    result: Result<AuthResult, E>,
) -> Result<bool, SignInError> {
    match result {
        Ok(AuthResult::Success) => Ok(true),
        Ok(AuthResult::Failure { .. }) if !handle.is_closed() => Ok(false),
        _ => Err(SignInError::Failed(lost(computer))),
    }
}

/// Signs in with the key in `file`. A file that cannot be read, that is encrypted (truST asks for
/// no passphrase) or that holds a key of another kind than Ed25519 is passed over.
async fn with_key_file(
    handle: &mut Handle<Judge>,
    target: &SshTarget,
    file: &Path,
) -> Result<bool, SignInError> {
    let key = match load_secret_key(file, None) {
        Ok(key) if key.algorithm() == Algorithm::Ed25519 => key,
        _ => return Ok(false),
    };
    let result = handle
        .authenticate_publickey(
            target.user.as_str(),
            PrivateKeyWithHashAlg::new(Arc::new(key), None),
        )
        .await;
    verdict(handle, &target.computer, result)
}

/// Signs in with the Ed25519 keys of the user's SSH agent, the one that `SSH_AUTH_SOCK` names.
/// Without an agent it is passed over.
#[cfg(unix)]
async fn with_agent(handle: &mut Handle<Judge>, target: &SshTarget) -> Result<bool, SignInError> {
    match AgentClient::connect_env().await {
        Ok(agent) => with_agent_keys(handle, target, agent).await,
        Err(_) => Ok(false),
    }
}

/// Signs in with the Ed25519 keys that `agent` lists, one after the other. An agent that cannot be
/// asked for its keys, or that lists no such key, is passed over.
#[cfg(unix)]
async fn with_agent_keys(
    handle: &mut Handle<Judge>,
    target: &SshTarget,
    mut agent: AgentClient<UnixStream>,
) -> Result<bool, SignInError> {
    let Ok(identities) = agent.request_identities().await else {
        return Ok(false);
    };
    for identity in identities {
        let AgentIdentity::PublicKey { key, .. } = identity else {
            continue;
        };
        if key.algorithm() != Algorithm::Ed25519 {
            continue;
        }
        let result = handle
            .authenticate_publickey_with(target.user.as_str(), key, None, &mut agent)
            .await;
        match result {
            // The agent would not sign with this key: the next one may be allowed.
            Err(AgentAuthError::Key(_)) => {}
            result => {
                if verdict(handle, &target.computer, result)? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// There is no agent to ask on this system.
#[cfg(not(unix))]
async fn with_agent(_: &mut Handle<Judge>, _: &SshTarget) -> Result<bool, SignInError> {
    Ok(false)
}

/// The message for an error of the SSH library: the connection that is gone in words, any other
/// error as the library words it.
fn describe(computer: &str, error: &russh::Error) -> String {
    match error {
        russh::Error::SendError | russh::Error::HUP | russh::Error::Disconnect => lost(computer),
        russh::Error::IO(error) if hung_up(error.kind()) => lost(computer),
        other => failed(computer, other),
    }
}

/// Whether an error of this kind means that the other side is gone.
fn hung_up(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::UnexpectedEof
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
    )
}

fn failed(computer: &str, error: &dyn std::fmt::Display) -> String {
    format!("The connection to {computer} failed: {error}")
}

fn lost(computer: &str) -> String {
    format!("The connection to {computer} was lost. Try again.")
}

/// What a computer is told in that sends no key to know it by.
fn nameless(computer: &str) -> String {
    format!("{computer} did not identify itself, so truST did not sign in.")
}

/// What a name is told in that this computer cannot turn into an address.
fn unknown(computer: &str) -> String {
    format!(
        "No computer called {computer} is known in this network. Check the name, or enter its IP \
         address."
    )
}

/// A connection to a computer, signed in.
pub struct SshRemote {
    handle: Handle<Judge>,
    runtime: Arc<Runtime>,
    computer: String,
    within: Duration,
}

impl Remote for SshRemote {
    fn run(&mut self, command: &str, input: &[u8]) -> Result<Output, String> {
        let mut input = input;
        self.exchange(command, &mut input, &mut |_: u64| {})
    }

    /// `total` is not used: `source` is sent to its end, and the sum that the steps check on the
    /// computer finds a file that is shorter or longer than it should be.
    fn stream(
        &mut self,
        command: &str,
        source: &mut dyn Read,
        _total: u64,
        sent: &mut dyn FnMut(u64),
    ) -> Result<Output, String> {
        self.exchange(command, source, sent)
    }
}

impl SshRemote {
    /// Runs `command` with the data of `source` as its input, to its end or to the time it has.
    fn exchange(
        &self,
        command: &str,
        source: &mut dyn Read,
        sent: &mut dyn FnMut(u64),
    ) -> Result<Output, String> {
        self.runtime.block_on(async {
            match tokio::time::timeout(self.within, self.converse(command, source, sent)).await {
                Ok(result) => result,
                Err(_) => Err(not_finished(&self.computer, command, self.within)),
            }
        })
    }

    /// Opens a channel, starts `command` on it, and gives it the data of `source` while it
    /// collects the command's output.
    async fn converse(
        &self,
        command: &str,
        source: &mut dyn Read,
        sent: &mut dyn FnMut(u64),
    ) -> Result<Output, String> {
        let computer = self.computer.as_str();
        let channel = self
            .handle
            .channel_open_session()
            .await
            .map_err(|error| describe(computer, &error))?;
        let (mut reader, writer) = channel.split();
        writer
            .exec(true, command.to_owned())
            .await
            .map_err(|error| describe(computer, &error))?;
        let result = {
            let mut feeding = std::pin::pin!(feed(&writer, computer, source, sent));
            let mut collecting = std::pin::pin!(collect(&mut reader, computer, command));
            let mut fed = false;
            loop {
                tokio::select! {
                    result = &mut feeding, if !fed => {
                        fed = true;
                        if let Err(reason) = result {
                            break Err(reason);
                        }
                    }
                    result = &mut collecting => break result,
                }
            }
        };
        if result.is_err() {
            // The command may still run: ask the computer to end it.
            let _ = writer.close().await;
        }
        result
    }
}

/// Sends the data of `source` to the command, `CHUNK` bytes at a time, reporting the bytes sent
/// so far after each piece, and then the end of its input. A session that is gone ends the sending
/// without an error of its own: the reader reports what became of the command, which may have
/// ended, and given its output, before.
async fn feed(
    writer: &ChannelWriteHalf<Msg>,
    computer: &str,
    source: &mut dyn Read,
    sent: &mut dyn FnMut(u64),
) -> Result<(), String> {
    let mut piece = vec![0_u8; CHUNK];
    let mut total = 0_u64;
    loop {
        let read = match source.read(&mut piece) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("The package could not be read: {error}")),
        };
        match writer.data_bytes(piece[..read].to_vec()).await {
            Ok(()) => {}
            Err(russh::Error::SendError) => return Ok(()),
            Err(error) => return Err(describe(computer, &error)),
        }
        total += read as u64;
        sent(total);
    }
    match writer.eof().await {
        Ok(()) | Err(russh::Error::SendError) => Ok(()),
        Err(error) => Err(describe(computer, &error)),
    }
}

/// Collects the output and the exit status of the command until its channel ends: standard output
/// from the data, standard error from the extended data of kind 1.
async fn collect(
    reader: &mut ChannelReadHalf,
    computer: &str,
    command: &str,
) -> Result<Output, String> {
    let mut output = Output::default();
    loop {
        match reader.wait().await {
            Some(ChannelMsg::Data { data }) => output.stdout.extend_from_slice(&data),
            Some(ChannelMsg::ExtendedData { data, ext: 1 }) => {
                output.stderr.extend_from_slice(&data);
            }
            Some(ChannelMsg::ExitStatus { exit_status }) => output.status = Some(exit_status),
            Some(ChannelMsg::Failure) => {
                return Err(format!(
                    "{computer} did not allow a step ({}).",
                    first_word(command)
                ));
            }
            Some(ChannelMsg::Close) => return Ok(output),
            Some(_) => {}
            None => return Err(lost(computer)),
        }
    }
}

/// What a command that did not finish in `within` on `computer` is told in.
fn not_finished(computer: &str, command: &str, within: Duration) -> String {
    format!(
        "A step on {computer} did not finish within {} minutes ({}). Try again.",
        within.as_secs() / 60,
        first_word(command)
    )
}

fn first_word(command: &str) -> &str {
    command.split_whitespace().next().unwrap_or("its command")
}

/// truST's own key: its private key file, and its public key for a computer's `authorized_keys`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnKey {
    /// The private key file, `ssh/id_ed25519` in truST's data folder.
    pub file: PathBuf,
    /// The public key as OpenSSH writes it, without a comment: `ssh-ed25519 <base64>`.
    pub public: String,
}

/// truST's own key file in `data_folder`, truST's data folder (specification 34 TARGET-11,
/// "Signing in").
#[must_use]
pub fn own_key_file(data_folder: &Path) -> PathBuf {
    data_folder.join("ssh").join("id_ed25519")
}

/// truST's own key in `data_folder`: the key of its file, or, at its first use, a new Ed25519 key
/// from the operating system's random source, written without a passphrase to a file, and to a
/// folder where it is new, that only its user may read.
///
/// # Errors
///
/// The folder or the file cannot be made, or the file cannot be read as an Ed25519 key. A file
/// that exists is never replaced.
pub fn own_key(data_folder: &Path) -> Result<OwnKey, String> {
    let file = own_key_file(data_folder);
    let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", file.display());
    match create_key_file(&file) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(failed(&error)),
    }
    let key = load_secret_key(&file, None).map_err(|error| failed(&error))?;
    if key.algorithm() != Algorithm::Ed25519 {
        return Err(failed(&"it holds no Ed25519 key"));
    }
    let public = public_text(key.public_key()).map_err(|error| failed(&error))?;
    Ok(OwnKey { file, public })
}

/// Writes a new key to `file`, which must not exist yet.
fn create_key_file(file: &Path) -> std::io::Result<()> {
    let mut seed = [0_u8; 32];
    getrandom::fill(&mut seed)
        .map_err(|error| std::io::Error::other(format!("no random source: {error}")))?;
    let key = PrivateKey::from(Ed25519Keypair::from_seed(&seed));
    let text = key
        .to_openssh(LineEnding::LF)
        .map_err(std::io::Error::other)?;
    if let Some(folder) = file.parent() {
        create_private_folder(folder)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.open(file)?;
    let written = out.write_all(text.as_bytes());
    drop(out);
    if written.is_err() {
        // No half-written key stays to be read as truST's key.
        let _ = std::fs::remove_file(file);
    }
    written
}

/// `key` as OpenSSH writes a public key without a comment.
fn public_text(key: &PublicKey) -> Result<String, String> {
    let blob = key.to_bytes().map_err(|error| error.to_string())?;
    Ok(format!(
        "{} {}",
        key.algorithm().as_str(),
        STANDARD.encode(blob)
    ))
}

#[cfg(test)]
#[path = "ssh_tests.rs"]
mod tests;
