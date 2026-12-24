//! Specification 34 TARGET-11, "Signing in": the SSH client of the computer install, run against an
//! SSH server inside the test process (`ssh_test_server.rs`). Expected values are worked out from
//! the specification and from OpenSSH's tools, not from the client's code.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;
#[cfg(unix)]
use std::{
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

use base64::engine::general_purpose::STANDARD_NO_PAD;
use base64::Engine;
use russh::keys::ssh_key::LineEnding;
use sha2::{Digest, Sha256};

use super::*;

#[path = "ssh_test_server.rs"]
mod server;

use server::{host_key_of, key_from, Settings, TestServer, HOST_SEED, OTHER_SEED, PASSWORD};

/// The base64 of the wire encoding of the public key that `key_from(HOST_SEED)` makes, and the
/// fingerprint of that key: made on 16 December 2026 from the seed with Python's `cryptography`
/// and `ssh-keygen -l -E sha256`, so that the expected values come from OpenSSH, not from this code.
const HOST_KEY_BLOB: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIOpKbGPinFIKvvVQexMuxfmVR3auvr57kkIe6mkURtIs";
const HOST_KEY_FINGERPRINT: &str = "SHA256:z/fSv0Z0RZS+Lccbc6ZoOWwt/fbj1VFJGSBKQbo4icE";

/// A folder of its own under the temporary folder, removed when dropped.
struct Folder {
    path: PathBuf,
}

impl Folder {
    fn new(name: &str) -> Self {
        let path = trust_test_support::unique_temp_path(&format!("trust-ssh-{name}"));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

#[cfg(unix)]
impl Folder {
    /// A folder under `/tmp`, for a socket: the path of a socket must fit the 100 bytes of an
    /// address, which the temporary folder of a build computer does not.
    fn short(name: &str) -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let path = PathBuf::from("/tmp").join(format!(
            "{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn connector() -> SshConnector {
    SshConnector::new().unwrap()
}

fn password(text: &str) -> Credential {
    Credential::Password(text.to_string())
}

/// A key file in the format that `ssh-keygen` writes, without a passphrase.
fn write_key_file(folder: &Folder, name: &str, seed: u8) -> PathBuf {
    let file = folder.path.join(name);
    let text = key_from(seed).to_openssh(LineEnding::LF).unwrap();
    std::fs::write(&file, text.as_bytes()).unwrap();
    file
}

/// A server, and a connection to it that signed in with the password. A command has a minute here,
/// not ten, so that a call that hangs fails its test in a minute.
fn connected() -> (TestServer, SshRemote) {
    let server = TestServer::start(Settings::default());
    let mut remote = connector()
        .sign_in(&server.target(), &server.host_key(), &[password(PASSWORD)])
        .unwrap();
    remote.within = Duration::from_secs(60);
    (server, remote)
}

/// Whether signing in with `credentials` succeeded, and the attempts that the server saw.
fn signed_in_with(credentials: &[Credential]) -> (bool, Vec<String>) {
    let server = TestServer::start(Settings::default());
    let signed_in = connector()
        .sign_in(&server.target(), &server.host_key(), credentials)
        .is_ok();
    (signed_in, server.attempts())
}

#[test]
fn host_key_reads_the_servers_key_without_signing_in() {
    // TARGET-11: the fingerprint is `SHA256:` and the unpadded base64 of the SHA-256 of the key's
    // wire bytes. Catches a key blob that is not the wire encoding (the raw 32 bytes, or the
    // text of the known-hosts line), and a connection that signs in while it only asks for the key.
    let server = TestServer::start(Settings::default());
    let key = connector().host_key(&server.target()).unwrap();

    let wire = key_from(HOST_SEED).public_key().to_bytes().unwrap();
    assert_eq!(
        key.fingerprint(),
        format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(&wire)))
    );
    assert_eq!(key.fingerprint(), HOST_KEY_FINGERPRINT);
    assert_eq!(key.algorithm, "ssh-ed25519");
    assert_eq!(STANDARD.encode(&key.blob), HOST_KEY_BLOB);
    // RFC 4253, 6.6: the string `ssh-ed25519` and the string of the 32 key bytes.
    assert_eq!(key.blob.len(), 4 + 11 + 4 + 32);
    assert_eq!(key.blob[..15], *b"\0\0\0\x0bssh-ed25519");
    assert!(server.attempts().is_empty(), "nothing is signed in");
}

#[test]
fn sign_in_refuses_a_server_with_another_host_key() {
    // TARGET-11: a key that differs from the confirmed one is refused, never accepted silently.
    // Catches a client that compares the key after it has sent a credential, or not at all: the
    // server would then have seen an attempt, or the sign-in would have succeeded.
    let server = TestServer::start(Settings::default());
    let confirmed = host_key_of(key_from(OTHER_SEED).public_key());
    let result = connector().sign_in(&server.target(), &confirmed, &[password(PASSWORD)]);
    match result {
        Err(SignInError::HostKeyChanged(presented)) => {
            // The key that the server showed, not the one that was confirmed; its fingerprint is
            // the one that `ssh-keygen -l` gives for the key of the server's seed.
            assert_eq!(presented, server.host_key());
            assert_eq!(presented.fingerprint(), HOST_KEY_FINGERPRINT);
            assert_ne!(presented, confirmed);
        }
        Err(other) => panic!("expected a changed host key, got {other:?}"),
        Ok(_) => panic!("signed in to a server with another host key"),
    }
    assert!(
        server.attempts().is_empty(),
        "no credential is sent to a computer that showed another key"
    );
}

#[test]
fn a_password_signs_in_and_a_wrong_one_is_refused() {
    // Catches a client that accepts a refused password, and one whose session is not the signed-in
    // one: the first connection must run a command, the second must be refused.
    let server = TestServer::start(Settings::default());
    let mut connector = connector();
    let mut remote = connector
        .sign_in(&server.target(), &server.host_key(), &[password("right")])
        .unwrap();
    assert_eq!(remote.run("echo-in", b"hello").unwrap().stdout, b"hello");
    // TARGET-11: a call waits at most ten minutes; a connection starts with that limit.
    assert_eq!(remote.within, Duration::from_secs(600));

    let refused = connector.sign_in(&server.target(), &server.host_key(), &[password("wrong")]);
    assert!(matches!(refused, Err(SignInError::Refused)));
    assert_eq!(server.attempts(), ["password accepted", "password refused"]);
}

#[test]
fn a_key_file_signs_in() {
    // An Ed25519 key in the format of `ssh-keygen`'s files signs in when the server accepts its
    // public key, and a key that the server does not know is refused.
    let folder = Folder::new("key-file");
    let known = write_key_file(&folder, "id_known", 3);
    let stranger = write_key_file(&folder, "id_stranger", 4);
    let server = TestServer::start(Settings {
        user_key: Some(key_from(3).public_key().clone()),
        ..Settings::default()
    });
    let mut connector = connector();

    let mut remote = connector
        .sign_in(
            &server.target(),
            &server.host_key(),
            &[Credential::KeyFile(known)],
        )
        .unwrap();
    assert_eq!(remote.run("echo-in", b"by key").unwrap().stdout, b"by key");
    let refused = connector.sign_in(
        &server.target(),
        &server.host_key(),
        &[Credential::KeyFile(stranger)],
    );
    assert!(matches!(refused, Err(SignInError::Refused)));
    assert_eq!(
        server.attempts(),
        ["publickey accepted", "publickey refused"]
    );
}

/// A real `ssh-agent` on a socket of its own, ended when dropped.
#[cfg(unix)]
struct RealAgent {
    child: Child,
    socket: PathBuf,
    _folder: Folder,
}

#[cfg(unix)]
impl RealAgent {
    /// Starts the agent, or gives none when the computer has no `ssh-agent` program.
    fn start() -> Option<Self> {
        let folder = Folder::short("trust-agent");
        let socket = folder.path.join("agent.sock");
        let child = match Command::new("ssh-agent")
            .args(["-D", "-a"])
            .arg(&socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => panic!("cannot start ssh-agent: {error}"),
        };
        let agent = Self {
            child,
            socket,
            _folder: folder,
        };
        // It listens once its socket is there.
        for _ in 0..100 {
            if agent.socket.exists() {
                return Some(agent);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("ssh-agent made no socket");
    }
}

#[cfg(unix)]
impl Drop for RealAgent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What signing in with the keys of an agent that holds `held` (key seeds) gives against a server
/// that accepts the key of `accepted`, and the attempts that the server saw. `None` when there is
/// no `ssh-agent` program to ask.
#[cfg(unix)]
fn signed_in_with_agent(
    held: &[u8],
    accepted: u8,
) -> Option<(Result<bool, SignInError>, Vec<String>)> {
    let agent = RealAgent::start()?;
    let server = TestServer::start(Settings {
        user_key: Some(key_from(accepted).public_key().clone()),
        ..Settings::default()
    });
    let connector = connector();
    let result = connector.runtime.block_on(async {
        let mut client = AgentClient::connect_uds(&agent.socket).await.unwrap();
        for seed in held {
            client.add_identity(&key_from(*seed), &[]).await.unwrap();
        }
        let judge = Judge {
            accepts: Some(server.host_key()),
            presented: Presented::default(),
        };
        let mut handle = connect(&server.target(), judge, CONNECT_WITHIN)
            .await
            .unwrap();
        with_agent_keys(&mut handle, &server.target(), client).await
    });
    Some((result, server.attempts()))
}

#[cfg(unix)]
#[test]
fn a_key_of_the_agent_signs_in() {
    // TARGET-11: a key of the user's SSH agent on Linux and macOS. The agent is a real `ssh-agent`
    // that holds two keys, the first of which the server does not know; the agent signs, and the
    // server accepts the signature of the second. Catches an agent whose keys are not all tried,
    // and a signature that the server refuses.
    let Some((result, attempts)) = signed_in_with_agent(&[5, 6], 6) else {
        eprintln!("skipped: this computer has no ssh-agent program");
        return;
    };
    assert_eq!(result, Ok(true));
    // The accepted key is the last that was tried; the refused key before it, if the agent lists it first.
    assert_eq!(
        attempts.last().map(String::as_str),
        Some("publickey accepted")
    );
    assert!(attempts.len() <= 2, "{attempts:?}");
}

#[cfg(unix)]
#[test]
fn an_agent_without_an_accepted_key_is_passed_over() {
    // Passed over, not failed: the next credential is for the caller to try. An agent that holds
    // only a key that the server refuses, and one that holds none, give no sign-in and no error.
    // Catches an agent without keys that ends the sign-in, and a refused key taken for accepted.
    let Some((result, attempts)) = signed_in_with_agent(&[5], 6) else {
        eprintln!("skipped: this computer has no ssh-agent program");
        return;
    };
    assert_eq!(result, Ok(false));
    assert_eq!(attempts, ["publickey refused"]);

    let (result, attempts) = signed_in_with_agent(&[], 6).unwrap();
    assert_eq!(result, Ok(false));
    assert!(attempts.is_empty(), "{attempts:?}");
}

#[test]
fn credentials_are_tried_in_order() {
    // The credentials are tried one after the other, and the first that the server accepts ends
    // it. A key file that is not there is passed over without an attempt.
    let folder = Folder::new("order");
    let missing = Credential::KeyFile(folder.path.join("no-such-key"));
    let not_a_key = folder.path.join("not-a-key");
    std::fs::write(&not_a_key, "this is no key\n").unwrap();

    assert_eq!(
        signed_in_with(&[missing.clone(), password("right")]),
        (true, vec![String::from("password accepted")])
    );
    // Catches a client that treats a file that holds no key as a refusal by the server, or one
    // that stops at it.
    assert_eq!(
        signed_in_with(&[Credential::KeyFile(not_a_key), password("right")]),
        (true, vec![String::from("password accepted")])
    );
    // The wrong password comes first and is refused; the right one after it signs in.
    assert_eq!(
        signed_in_with(&[password("wrong"), password("right")]),
        (
            true,
            vec![
                String::from("password refused"),
                String::from("password accepted")
            ]
        )
    );
    // Once a credential is accepted, a later one is never sent.
    assert_eq!(
        signed_in_with(&[password("right"), password("wrong")]),
        (true, vec![String::from("password accepted")])
    );
    // None accepted is a refusal after every attempt.
    assert_eq!(
        signed_in_with(&[missing, password("wrong")]),
        (false, vec![String::from("password refused")])
    );
}

#[test]
fn a_connection_that_breaks_while_signing_in_fails_without_the_password() {
    // `Failed` carries the reason in words, and no secret: the password is only passed to the
    // server. Catches a reason that names the credential, and a broken connection that is taken
    // for a refusal.
    let server = TestServer::start(Settings {
        break_auth: true,
        ..Settings::default()
    });
    let result = connector().sign_in(
        &server.target(),
        &server.host_key(),
        &[password("hunter2-the-secret")],
    );
    match result {
        Err(SignInError::Failed(reason)) => {
            assert_eq!(reason, "The connection to 127.0.0.1 was lost. Try again.");
            assert!(!reason.contains("hunter2"));
        }
        Err(other) => panic!("expected a failure, got {other:?}"),
        Ok(_) => panic!("signed in over a broken connection"),
    }
}

/// The reason of a computer that does not answer.
fn silent(port: u16) -> String {
    format!(
        "127.0.0.1 does not answer on port {port}. Is it switched on, in this network, and is SSH \
         turned on there?"
    )
}

#[test]
fn a_name_that_no_computer_has_is_said_to_be_unknown() {
    // TARGET-11, "Signing in": a mistake in the name is the first thing that goes wrong. A label of
    // 64 letters is longer than a name can be, so that no name server is asked. Catches the
    // system's own words ("failed to lookup address information: Name or service not known").
    let name = "a".repeat(64);
    let target = SshTarget {
        user: String::from("tester"),
        computer: name.clone(),
        port: 22,
    };
    assert_eq!(
        connector().host_key(&target).unwrap_err(),
        format!(
            "No computer called {name} is known in this network. Check the name, or enter its IP \
             address."
        )
    );
}

#[test]
fn a_computer_that_does_not_answer_is_named_with_its_port() {
    // TARGET-11: the reason names the computer and the port when the connection is refused, and
    // asks what the user can check. The port is one that the test holds and where nothing listens.
    // Catches the library's own words ("Connection refused (os error 111)"), which name neither.
    let closed = trust_test_support::refused_loopback_port();
    let port = closed.port();
    let target = SshTarget {
        user: String::from("tester"),
        computer: String::from("127.0.0.1"),
        port,
    };
    let expected = silent(port);
    assert_eq!(connector().host_key(&target).unwrap_err(), expected);
    let result = connector().sign_in(
        &target,
        &host_key_of(key_from(HOST_SEED).public_key()),
        &[password(PASSWORD)],
    );
    assert!(matches!(result, Err(SignInError::Failed(reason)) if reason == expected));
}

#[test]
fn a_computer_that_accepts_and_says_nothing_is_given_up_at_the_limit() {
    // A port where something listens but does not speak SSH, as a hung `sshd` or another service
    // does: the connection is made and no answer comes. After the limit, which is shortened here
    // so that the test does not wait ten seconds, the computer is reported as not answering.
    // Catches a connection without a limit, which waits for ever.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let target = SshTarget {
        user: String::from("tester"),
        computer: String::from("127.0.0.1"),
        port,
    };
    let mut connector = connector();
    connector.connect_within = Duration::from_millis(300);
    assert_eq!(connector.host_key(&target).unwrap_err(), silent(port));
    let result = connector.sign_in(
        &target,
        &host_key_of(key_from(HOST_SEED).public_key()),
        &[password(PASSWORD)],
    );
    assert_eq!(result.err(), Some(SignInError::Failed(silent(port))));
    assert_eq!(CONNECT_WITHIN, Duration::from_secs(10));
}

#[test]
fn a_computer_that_hangs_up_before_the_sign_in_is_said_in_words() {
    // An SSH server that says what it is and closes, as one does that takes no more connections.
    // Catches the network's own words (`early eof`) in the sentence for the user.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let target = SshTarget {
        user: String::from("tester"),
        computer: String::from("127.0.0.1"),
        port: listener.local_addr().unwrap().port(),
    };
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.write_all(b"SSH-2.0-OpenSSH_9.2\r\n").unwrap();
    });
    assert_eq!(
        connector().host_key(&target).unwrap_err(),
        "The connection to 127.0.0.1 was lost. Try again."
    );
    server.join().unwrap();
}

#[test]
fn a_computer_that_will_not_run_the_command_says_so() {
    // The request to run the command is refused, as a restricted account does. The call ends at
    // once with the computer and the command named, and does not wait for output that never comes.
    let (_server, mut remote) = connected();
    let error = remote.run("refuse", b"").unwrap_err();
    assert_eq!(error, "127.0.0.1 did not allow a step (refuse).");
}

/// A source whose read fails, as a package file that cannot be read.
struct Unreadable;

impl Read for Unreadable {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("disk gone"))
    }
}

#[test]
fn a_source_that_cannot_be_read_ends_the_call_with_its_error() {
    // The command waits for input that will never come, so the call must not wait for the command:
    // it ends with the reason and closes the channel. Catches a call that reports nothing, or that
    // waits for the limit.
    let (_server, mut remote) = connected();
    let error = remote
        .stream("echo-in", &mut Unreadable, 1, &mut |_| {})
        .unwrap_err();
    assert_eq!(error, "The package could not be read: disk gone");
}

#[test]
fn run_gives_the_command_its_input_and_returns_its_output_and_status() {
    // The input reaches the command, byte for byte (a zero byte and a byte that is no UTF-8
    // included), its output comes back as it was written, and its status with it. Catches output
    // that is mixed up between standard output and standard error, and a status that is lost.
    let (_server, mut remote) = connected();

    let input = b"first line\nsecond \x00\xff line";
    let echoed = remote.run("echo-in", input).unwrap();
    assert_eq!(
        echoed,
        Output {
            status: Some(0),
            stdout: input.to_vec(),
            stderr: Vec::new(),
        }
    );

    let failed = remote.run("fail", b"unread").unwrap();
    assert_eq!(
        failed,
        Output {
            status: Some(7),
            stdout: Vec::new(),
            stderr: b"oops".to_vec(),
        }
    );
    assert!(!failed.success());
}

#[test]
fn a_command_that_a_signal_ended_has_no_status() {
    // `Output::status` is none when the server reported none, as when a signal ended the command.
    // Catches a status of 0 or 255 made up for it.
    let (_server, mut remote) = connected();
    let output = remote.run("kill", b"").unwrap();
    assert_eq!(output.status, None);
    assert!(!output.success());
}

#[test]
fn a_command_that_ends_without_reading_its_input_gives_its_status() {
    // A command that fails at once, as `cat > /no/such/folder/file` does, ends its channel while its
    // input is still being sent, and takes no more of it: what comes back is its status and its
    // message, not an error about the sending, and the call does not wait for the input to be
    // taken. The input is more than the 2 MiB that the channel's window holds, so that the sending
    // is held back for good. Catches a call that sends all its input before it reads, which hangs
    // here, and one that ends with the sending's failure in place of the command's output.
    let (_server, mut remote) = connected();
    let data = vec![0_u8; 3 << 20];
    let mut last = 0;
    let output = remote
        .stream(
            "early",
            &mut Cursor::new(&data),
            data.len() as u64,
            &mut |sent| last = sent,
        )
        .unwrap();
    assert_eq!(
        output,
        Output {
            status: Some(1),
            stdout: Vec::new(),
            stderr: b"no space".to_vec(),
        }
    );
    assert!(last < data.len() as u64, "all of it was taken: {last}");
}

#[test]
fn stream_sends_every_byte_and_reports_progress() {
    // 1 MiB and 1 byte are sent in pieces of 64 KiB, and after each piece the bytes sent so far
    // are reported: 65,536 times 1 to 16, and 1,048,577 after the last byte. The server answers
    // with the number of bytes it received and their SHA-256. Catches a lost last piece, a piece
    // sent twice, bytes out of order, and progress that is missing or does not end at the total.
    let (_server, mut remote) = connected();
    let data: Vec<u8> = (0..(1_usize << 20) + 1)
        .map(|index| (index % 251) as u8)
        .collect();
    let total = data.len() as u64;
    assert_eq!(total, 1_048_577);

    let mut seen = Vec::new();
    let output = remote
        .stream("count", &mut Cursor::new(&data), total, &mut |bytes| {
            seen.push(bytes);
        })
        .unwrap();

    let sum: String = Sha256::digest(&data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(output.status, Some(0));
    assert_eq!(output.stdout_text(), format!("1048577 {sum}"));
    let expected: Vec<u64> = (1..=16)
        .map(|piece| piece * 65_536)
        .chain([1_048_577])
        .collect();
    assert_eq!(seen, expected);
}

#[test]
fn a_command_that_never_ends_is_given_up_at_its_limit() {
    // A command that never ends is given up at its limit, with the first word of the command
    // named, instead of being waited for for ever. The limit is shortened here, so that the test
    // does not wait ten minutes. Catches a call without a limit, which the minute of `connected`
    // would still end, with another message.
    let (_server, mut remote) = connected();
    remote.within = Duration::from_millis(300);
    let error = remote.run("hang for-ever", b"").unwrap_err();
    let expected = format!("A step on {} did not finish within ", remote.computer);
    assert!(error.starts_with(&expected), "{error}");
    assert!(error.contains("(hang)"), "{error}");
}

#[test]
fn the_limit_of_a_command_is_ten_minutes_in_words() {
    // TARGET-11: the reason names the computer, the first word of the command and the 10 minutes.
    assert_eq!(COMMAND_WITHIN, Duration::from_secs(600));
    assert_eq!(
        not_finished("192.168.7.2", "cat > '/tmp/stage/package'", COMMAND_WITHIN),
        "A step on 192.168.7.2 did not finish within 10 minutes (cat). Try again."
    );
}

#[test]
fn a_connection_that_breaks_during_a_command_is_an_error_not_an_output() {
    // Catches a command that is taken for finished, with no status, when its connection is gone.
    let (_server, mut remote) = connected();
    let error = remote.run("lose", b"").unwrap_err();
    assert_eq!(error, "The connection to 127.0.0.1 was lost. Try again.");
}

#[test]
fn the_own_key_is_made_once_and_readable_by_its_user_alone() {
    // TARGET-11: an Ed25519 key, `ssh/id_ed25519` in truST's data folder, made at its first use and
    // readable by its user alone. Catches a key made anew at each use (the computers would no
    // longer accept it), a file that other users may read, and a comment in the public key.
    let data = Folder::new("own-key");
    let file = own_key_file(&data.path);
    assert!(file.ends_with("ssh/id_ed25519"));
    assert!(!file.exists());

    let made = own_key(&data.path).unwrap();
    assert_eq!(made.file, file);
    // `ssh-ed25519 <base64>`, and nothing after it.
    let words: Vec<&str> = made.public.split(' ').collect();
    assert_eq!(words.len(), 2, "{}", made.public);
    assert_eq!(words[0], "ssh-ed25519");
    let wire = STANDARD.decode(words[1]).unwrap();
    assert_eq!(wire.len(), 4 + 11 + 4 + 32);
    assert_eq!(wire[..15], *b"\0\0\0\x0bssh-ed25519");
    // The file is an OpenSSH private key without a passphrase, and holds the same key.
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----\n"));
    let loaded = load_secret_key(&file, None).unwrap();
    assert_eq!(public_text(loaded.public_key()).unwrap(), made.public);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(file.parent().unwrap()), 0o700);
    }

    // The second use finds the key and returns it as it was.
    assert_eq!(own_key(&data.path).unwrap(), made);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn each_data_folder_gets_a_key_of_its_own() {
    // The key comes from the operating system's random source. Catches a fixed seed, which would
    // give every truST installation the same private key.
    let first = Folder::new("own-key-a");
    let second = Folder::new("own-key-b");
    assert_ne!(
        own_key(&first.path).unwrap().public,
        own_key(&second.path).unwrap().public
    );
}

#[test]
fn a_file_that_is_no_key_is_reported_and_never_replaced() {
    // A key file that exists is the user's: truST reads it and does not replace it. Catches a key
    // that is overwritten because the file could not be read.
    let data = Folder::new("own-key-kept");
    let file = own_key_file(&data.path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "this is no key\n").unwrap();

    let error = own_key(&data.path).unwrap_err();
    assert!(error.starts_with(&file.display().to_string()), "{error}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "this is no key\n");
}

#[test]
fn the_own_key_signs_in() {
    // truST's own key, as the install adds it to `authorized_keys`, signs in: the public key text
    // that `own_key` returns is the one that the private file holds.
    let data = Folder::new("own-key-signs-in");
    let own = own_key(&data.path).unwrap();
    let server = TestServer::start(Settings {
        user_key: Some(PublicKey::from_openssh(&own.public).unwrap()),
        ..Settings::default()
    });

    let mut remote = connector()
        .sign_in(
            &server.target(),
            &server.host_key(),
            &[Credential::KeyFile(own.file)],
        )
        .unwrap();
    assert_eq!(remote.run("echo-in", b"own").unwrap().stdout, b"own");
    assert_eq!(server.attempts(), ["publickey accepted"]);
}
