//! An SSH server inside the test process, the computer at the other end of the client's tests. It
//! accepts the user `tester` with the password `right` or with one public key, and answers the
//! commands `echo-in`, `fail`, `count`, `early`, `kill`, `lose` and `hang`, and refuses `refuse`. It
//! logs each attempt to sign in by its kind and result, never by its secret.

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use russh::keys::ssh_key::private::Ed25519Keypair;
use russh::keys::{PrivateKey, PublicKey};
use russh::server::{self, Auth, Msg, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, Sig};
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;

use crate::computer_install::known_hosts::HostKey;
use crate::computer_install::target::SshTarget;

/// The user whom the server lets in.
pub const USER: &str = "tester";

/// The password that the server accepts for [`USER`].
pub const PASSWORD: &str = "right";

/// The seed of the server's own host key.
pub const HOST_SEED: u8 = 7;

/// The seed of a key that is not the server's: the host key that a changed computer would show.
pub const OTHER_SEED: u8 = 9;

/// The Ed25519 key that `seed` repeated 32 times makes.
pub fn key_from(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

/// `public` as a host key, the way the tools keep one: the algorithm and the wire encoding.
pub fn host_key_of(public: &PublicKey) -> HostKey {
    HostKey {
        algorithm: public.algorithm().as_str().to_string(),
        blob: public.to_bytes().unwrap(),
    }
}

/// How a server behaves besides its commands.
#[derive(Default)]
pub struct Settings {
    /// A public key that the server accepts for [`USER`], besides the password.
    pub user_key: Option<PublicKey>,
    /// Ends the connection when a password arrives, as a computer does that fails while signing in.
    pub break_auth: bool,
}

/// A server that listens on a port of the loopback address until it is dropped.
pub struct TestServer {
    port: u16,
    attempts: Arc<Mutex<Vec<String>>>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    /// Starts a server on a free port.
    pub fn start(settings: Settings) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let attempts = Arc::new(Mutex::new(Vec::new()));
        let (stop, stopped) = oneshot::channel();
        let config = server::Config {
            keys: vec![key_from(HOST_SEED)],
            auth_rejection_time: Duration::from_millis(5),
            auth_rejection_time_initial: Some(Duration::ZERO),
            // A test that goes wrong ends instead of waiting for ever.
            inactivity_timeout: Some(Duration::from_secs(30)),
            ..server::Config::default()
        };
        let thread = std::thread::spawn({
            let attempts = Arc::clone(&attempts);
            let settings = Arc::new(settings);
            move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                // The runtime ends with this thread, and every connection with it.
                runtime.block_on(serve(
                    listener,
                    stopped,
                    Arc::new(config),
                    settings,
                    attempts,
                ));
            }
        });
        Self {
            port,
            attempts,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    /// The user and the address that a client signs in to.
    pub fn target(&self) -> SshTarget {
        SshTarget {
            user: USER.to_string(),
            computer: String::from("127.0.0.1"),
            port: self.port,
        }
    }

    /// The server's host key.
    pub fn host_key(&self) -> HostKey {
        host_key_of(key_from(HOST_SEED).public_key())
    }

    /// The attempts to sign in so far, as `<kind> <result>`: `password accepted`,
    /// `publickey refused`.
    pub fn attempts(&self) -> Vec<String> {
        self.attempts.lock().unwrap().clone()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Accepts connections until `stopped` ends.
async fn serve(
    listener: TcpListener,
    mut stopped: oneshot::Receiver<()>,
    config: Arc<server::Config>,
    settings: Arc<Settings>,
    attempts: Arc<Mutex<Vec<String>>>,
) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    loop {
        tokio::select! {
            _ = &mut stopped => return,
            accepted = listener.accept() => {
                let Ok((socket, _)) = accepted else { return };
                let handler = Connection {
                    settings: Arc::clone(&settings),
                    attempts: Arc::clone(&attempts),
                    commands: HashMap::new(),
                    inputs: HashMap::new(),
                };
                let config = Arc::clone(&config);
                tokio::spawn(async move {
                    if let Ok(session) = server::run_stream(config, socket, handler).await {
                        let _ = session.await;
                    }
                });
            }
        }
    }
}

/// One client's connection: the commands it asked for and the input it has sent.
struct Connection {
    settings: Arc<Settings>,
    attempts: Arc<Mutex<Vec<String>>>,
    commands: HashMap<ChannelId, String>,
    inputs: HashMap<ChannelId, Vec<u8>>,
}

impl Connection {
    fn log(&self, kind: &str, accepted: bool) {
        let result = if accepted { "accepted" } else { "refused" };
        self.attempts
            .lock()
            .unwrap()
            .push(format!("{kind} {result}"));
    }
}

impl server::Handler for Connection {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if self.settings.break_auth {
            return Err(russh::Error::Disconnect);
        }
        let accepted = user == USER && password == PASSWORD;
        self.log("password", accepted);
        Ok(if accepted {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        let accepted = user == USER
            && self
                .settings
                .user_key
                .as_ref()
                .is_some_and(|known| known.key_data() == key.public_key.key_data());
        self.log("publickey", accepted);
        Ok(if accepted {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        // The channel itself is let go: its messages come to the handler's methods, and an
        // unread channel would hold the whole connection back once its buffer is full.
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8_lossy(data).into_owned();
        if command == "refuse" {
            // A computer that runs no commands for its user, as a restricted account does.
            session.channel_failure(channel)?;
            return session.close(channel);
        }
        session.channel_success(channel)?;
        if command == "early" {
            // A command that fails at once, as `cat > /no/such/folder/file` does: it ends its
            // channel without having read its input, which the client is still sending.
            return answer(session, channel, b"", b"no space", Some(1));
        }
        self.commands.insert(channel, command);
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.inputs
            .entry(channel)
            .or_default()
            .extend_from_slice(data);
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let input = self.inputs.remove(&channel).unwrap_or_default();
        let command = self.commands.remove(&channel).unwrap_or_default();
        match command.as_str() {
            "echo-in" => answer(session, channel, &input, b"", Some(0)),
            "fail" => answer(session, channel, b"", b"oops", Some(7)),
            "count" => {
                let sum: String = Sha256::digest(&input)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                let line = format!("{} {sum}", input.len());
                answer(session, channel, line.as_bytes(), b"", Some(0))
            }
            "kill" => {
                session.exit_signal_request(channel, Sig::KILL, false, "", "")?;
                answer(session, channel, b"", b"", None)
            }
            // The computer's connection breaks while the command runs.
            "lose" => Err(russh::Error::Disconnect),
            // `hang`, and a command that the server does not know: no answer ever.
            _ => Ok(()),
        }
    }
}

/// The end of a command: what it wrote, its exit status where it has one, and the end of its
/// channel.
fn answer(
    session: &mut Session,
    channel: ChannelId,
    stdout: &[u8],
    stderr: &[u8],
    status: Option<u32>,
) -> Result<(), russh::Error> {
    if !stdout.is_empty() {
        session.data(channel, stdout.to_vec())?;
    }
    if !stderr.is_empty() {
        session.extended_data(channel, 1, stderr.to_vec())?;
    }
    if let Some(status) = status {
        session.exit_status_request(channel, status)?;
    }
    session.eof(channel)?;
    session.close(channel)
}
