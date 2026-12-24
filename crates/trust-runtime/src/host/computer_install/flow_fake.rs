//! A computer, a connector, the tools' side and a person of the tests' own. The computer answers
//! the commands of the steps as a Debian computer does, keeps the files they write, and records
//! what ran and how.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::computer_install::events::Event;
use crate::computer_install::facts::{Platform, FACTS_COMMAND};
use crate::computer_install::flow::Tools;
use crate::computer_install::interaction::Interaction;
use crate::computer_install::known_hosts::HostKey;
use crate::computer_install::package::Package;
use crate::computer_install::plan::{posix, INVENTORY_COMMAND};
use crate::computer_install::remote::{Connector, Credential, Output, Remote, SignInError};
use crate::computer_install::root::{SUDO_PASSWORD_PROBE, SUDO_PROBE};
use crate::computer_install::target::SshTarget;

/// The test package's bytes and their SHA-256, worked out with `sha256sum`.
pub const PACKAGE_BYTES: &[u8] = b"truST package for the tests";
pub const PACKAGE_SHA256: &str = "50773f0fb5e4c5f11f194f14aad2dacac2c577343adc094e3f7d1939332c4a96";

/// The SHA-256 that `tls generate` prints in the tests.
pub const CERT_SHA256: &str = "5d41402abc4b2a76b9719d911017c5925d41402abc4b2a76b9719d911017c592";

/// What the test computer is, holds and did.
pub struct Computer {
    /// The answer to the facts command.
    pub facts: String,
    /// The answer to the inventory command.
    pub inventory: String,
    /// Whether `sudo` runs a command without a password.
    pub sudo_without_password: bool,
    /// The password that `sudo` accepts.
    pub sudo_password: Option<String>,
    /// Whether a file arrives changed.
    pub corrupts: bool,
    /// Whether it runs Windows, whose shell knows no `sh`.
    pub windows: bool,
    /// The answers of root scripts that hold a word: the first answer of the queue, the last one
    /// again when it is the only one left.
    pub answers: Vec<(&'static str, VecDeque<Output>)>,
    /// The files written, by path.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Each command as it arrived.
    pub commands: Vec<String>,
    /// Each root script that ran, with the way: `root`, `sudo` or `sudo -S`.
    pub root_scripts: Vec<(String, String)>,
    /// The input of each command that had one.
    pub inputs: Vec<(String, Vec<u8>)>,
}

impl Computer {
    /// A BeagleBone Black with Debian 12 that holds no truST, whose user `debian` uses `sudo`
    /// with the password `temppwd`.
    pub fn beaglebone() -> Self {
        Self {
            facts: facts(
                "armv7l",
                "Features\t: half thumb fastmult vfp edsp thumbee neon vfpv3 tls vfpd32",
            ),
            inventory: String::from("@releases\n@link\n@runtimes\n@active\n@end\n"),
            sudo_without_password: false,
            sudo_password: Some(String::from("temppwd")),
            corrupts: false,
            windows: false,
            answers: vec![
                (
                    "tls generate",
                    VecDeque::from([ok(&format!("{CERT_SHA256}\n"))]),
                ),
                (
                    "journalctl",
                    VecDeque::from([ok("first line\nlast line\n")]),
                ),
            ],
            files: BTreeMap::new(),
            commands: Vec::new(),
            root_scripts: Vec::new(),
            inputs: Vec::new(),
        }
    }

    /// The root scripts that ran, each by its first command: its first line after the shell's
    /// settings `set -eu` and `umask 022`.
    pub fn script_heads(&self) -> Vec<String> {
        self.root_scripts
            .iter()
            .map(|(_, script)| {
                script
                    .lines()
                    .find(|line| !matches!(*line, "set -eu" | "umask 022"))
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    }

    /// Whether a command wrote to the computer: made a folder or a file, or ran a root script
    /// other than the inventory.
    pub fn wrote_anything(&self) -> bool {
        !self.files.is_empty()
            || self
                .commands
                .iter()
                .any(|command| command.contains("mkdir"))
            || self
                .root_scripts
                .iter()
                .any(|(_, script)| script != INVENTORY_COMMAND)
    }

    fn root(&mut self, way: &str, script: String) -> Result<Output, String> {
        self.root_scripts.push((way.to_string(), script.clone()));
        if script == INVENTORY_COMMAND {
            return Ok(ok(&self.inventory));
        }
        for (word, queue) in &mut self.answers {
            if script.contains(*word) {
                let answer = if queue.len() > 1 {
                    queue.pop_front()
                } else {
                    queue.front().cloned()
                };
                return Ok(answer.unwrap_or_default());
            }
        }
        Ok(ok(""))
    }
}

/// The facts command's answer of a computer with `arch` and the CPU features line `cpu`, glibc
/// 2.36, systemd, 1 GiB free in each folder and the home folder `/home/debian`.
pub fn facts(arch: &str, cpu: &str) -> String {
    format!(
        "@system\nLinux\n@arch\n{arch}\n@bits\n32\n@glibc\nglibc 2.36\n@cpu\n{cpu}\n@systemd\nyes\n@os\n\
         PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\n@uid\n1000\n@home\n/home/debian\n@free\n\
         /dev/mmcblk1p1 1000000 0 1048576 1% /\n/dev/mmcblk1p1 1000000 0 1048576 1% /\n\
         /dev/mmcblk1p1 1000000 0 1048576 1% /\n@end\n"
    )
}

/// An answer with the status 0 and `stdout`.
pub fn ok(stdout: &str) -> Output {
    Output {
        status: Some(0),
        stdout: stdout.as_bytes().to_vec(),
        stderr: Vec::new(),
    }
}

/// An answer with `status` and `stderr`.
pub fn failed(status: u32, stderr: &str) -> Output {
    Output {
        status: Some(status),
        stdout: Vec::new(),
        stderr: stderr.as_bytes().to_vec(),
    }
}

/// The text of a word that `shell_quote` wrote.
fn unquote(word: &str) -> String {
    word.strip_prefix('\'')
        .and_then(|word| word.strip_suffix('\''))
        .unwrap_or(word)
        .replace("'\\''", "'")
}

/// The test computer, signed in.
pub struct FakeRemote(pub Rc<RefCell<Computer>>);

impl Remote for FakeRemote {
    fn run(&mut self, command: &str, input: &[u8]) -> Result<Output, String> {
        let mut computer = self.0.borrow_mut();
        computer.commands.push(command.to_string());
        if !input.is_empty() {
            computer.inputs.push((command.to_string(), input.to_vec()));
        }
        if computer.windows {
            return Ok(if command == "cmd /c ver" {
                ok("\r\nMicrosoft Windows [Version 10.0.22631.4602]\r\n")
            } else {
                failed(
                    1,
                    "'sh' is not recognized as an internal or external command",
                )
            });
        }
        if command == posix(FACTS_COMMAND) {
            return Ok(ok(&computer.facts));
        }
        if command == posix(SUDO_PROBE) {
            return Ok(if computer.sudo_without_password {
                ok("")
            } else {
                failed(1, "sudo: a password is required")
            });
        }
        let password_line = computer
            .sudo_password
            .as_ref()
            .map(|password| format!("{password}\n"));
        let password_given = password_line.as_deref().map(str::as_bytes) == Some(input);
        if command == posix(SUDO_PASSWORD_PROBE) {
            return Ok(if password_given {
                ok("")
            } else {
                failed(1, "sudo: 1 incorrect password attempt")
            });
        }
        if let Some(script) = command.strip_prefix("sudo -n sh -c ") {
            if !computer.sudo_without_password {
                return Ok(failed(1, "sudo: a password is required"));
            }
            return computer.root("sudo", unquote(script));
        }
        if let Some(script) = command.strip_prefix("sudo -k -S -p '' sh -c ") {
            if !password_given {
                return Ok(failed(1, "sudo: 1 incorrect password attempt"));
            }
            return computer.root("sudo -S", unquote(script));
        }
        let Some(script) = command.strip_prefix("sh -c ").map(unquote) else {
            return Err(format!("the test computer does not know `{command}`"));
        };
        if let Some(path) = script.strip_prefix("umask 077 && cat > ") {
            computer.files.insert(unquote(path), input.to_vec());
            return Ok(ok(""));
        }
        if let Some(path) = script.strip_prefix("sha256sum ") {
            let path = unquote(path);
            let Some(bytes) = computer.files.get(&path) else {
                return Ok(failed(
                    1,
                    &format!("sha256sum: {path}: No such file or directory"),
                ));
            };
            let sum = hex::encode(Sha256::digest(bytes));
            return Ok(ok(&format!("{sum}  {path}\n")));
        }
        if script.starts_with("umask 077 && mkdir -p ") || script.starts_with("rm -f --") {
            return Ok(ok(""));
        }
        if script.contains("authorized_keys") {
            return Ok(ok(""));
        }
        computer.root("root", script)
    }

    fn stream(
        &mut self,
        command: &str,
        source: &mut dyn Read,
        total: u64,
        sent: &mut dyn FnMut(u64),
    ) -> Result<Output, String> {
        let mut bytes = Vec::new();
        let mut chunk = vec![0u8; 8];
        loop {
            let read = source.read(&mut chunk).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
            sent(bytes.len() as u64);
        }
        assert_eq!(bytes.len() as u64, total, "the total that was announced");
        let mut computer = self.0.borrow_mut();
        computer.commands.push(command.to_string());
        if computer.corrupts {
            bytes = b"a corrupted copy".to_vec();
        }
        let path = command
            .strip_prefix("sh -c ")
            .map(unquote)
            .and_then(|script| script.strip_prefix("umask 077 && cat > ").map(unquote))
            .ok_or_else(|| format!("the test computer does not stream to `{command}`"))?;
        computer.files.insert(path, bytes);
        Ok(ok(""))
    }
}

/// Connects to the test computer: it presents `key`, and accepts the credentials of `accepts`.
pub struct FakeConnector {
    pub key: HostKey,
    pub accepts: Vec<Credential>,
    pub computer: Rc<RefCell<Computer>>,
    /// The credentials of each sign-in, in order.
    pub sign_ins: Vec<Vec<Credential>>,
}

impl Connector for FakeConnector {
    type Remote = FakeRemote;

    fn host_key(&mut self, _target: &SshTarget) -> Result<HostKey, String> {
        Ok(self.key.clone())
    }

    fn sign_in(
        &mut self,
        _target: &SshTarget,
        expected: &HostKey,
        credentials: &[Credential],
    ) -> Result<FakeRemote, SignInError> {
        self.sign_ins.push(credentials.to_vec());
        if *expected != self.key {
            return Err(SignInError::HostKeyChanged(self.key.clone()));
        }
        if credentials
            .iter()
            .any(|credential| self.accepts.contains(credential))
        {
            Ok(FakeRemote(Rc::clone(&self.computer)))
        } else {
            Err(SignInError::Refused)
        }
    }
}

/// The tools' side of the tests: release 0.46.0, a package file of [`PACKAGE_BYTES`], and a
/// runtime that answers at its `answers_at`th question over the network, or never.
pub struct FakeTools {
    pub folder: PathBuf,
    pub keys: Vec<Credential>,
    pub answers_at: Option<u32>,
    pub questions: u32,
    pub clock: Duration,
    /// The runtimes recorded in truST's known runtimes, endpoint and sum, in order.
    pub trusted: Vec<(String, String)>,
    /// The computers whose runtimes were deleted from truST's known runtimes, in order.
    pub forgotten: Vec<String>,
}

/// truST's public key in the tests: the key that `ssh-keygen` made for `known_hosts_tests`.
pub const OWN_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEr+Gwqou2030t8VidC5KW6QwS/Nkf0W22cbovyVL8jH";

impl FakeTools {
    /// In a new folder of its own, which it removes when dropped.
    pub fn new() -> Self {
        let folder = trust_test_support::unique_temp_path("trust-computer-install");
        std::fs::create_dir_all(&folder).expect("a test folder");
        std::fs::write(
            folder.join("trust-runtime-linux-armhf.tar.gz"),
            PACKAGE_BYTES,
        )
        .expect("the package");
        Self {
            folder,
            keys: Vec::new(),
            answers_at: Some(1),
            questions: 0,
            clock: Duration::ZERO,
            trusted: Vec::new(),
            forgotten: Vec::new(),
        }
    }
}

impl Drop for FakeTools {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Tools for FakeTools {
    fn version(&self) -> String {
        String::from("0.46.0")
    }

    fn known_hosts(&self) -> PathBuf {
        self.folder.join("ssh").join("known_hosts")
    }

    fn keys(&mut self) -> Vec<Credential> {
        self.keys.clone()
    }

    fn own_public_key(&mut self) -> Result<String, String> {
        Ok(String::from(OWN_KEY))
    }

    fn this_computer(&self) -> String {
        String::from("workstation")
    }

    fn package(
        &mut self,
        platform: Platform,
        _computer: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Package, String> {
        let name = platform.package_name();
        progress(PACKAGE_BYTES.len() as u64, Some(PACKAGE_BYTES.len() as u64));
        Ok(Package {
            file: self.folder.join(&name),
            name,
            sha256: String::from(PACKAGE_SHA256),
            size: PACKAGE_BYTES.len() as u64,
        })
    }

    fn token(&mut self) -> Result<String, String> {
        Ok(String::from("t0ken-of-the-test"))
    }

    fn answers(&mut self, _endpoint: &str, _cert_sha256: &str, _token: &str) -> bool {
        self.questions += 1;
        self.answers_at.is_some_and(|at| self.questions >= at)
    }

    fn now(&mut self) -> Duration {
        self.clock
    }

    fn sleep(&mut self, duration: Duration) {
        self.clock += duration;
    }

    fn trust_runtime(&mut self, endpoint: &str, cert_sha256: &str) {
        self.trusted
            .push((endpoint.to_string(), cert_sha256.to_string()));
    }

    fn forget_computer(&mut self, computer: &str) {
        self.forgotten.push(computer.to_string());
    }
}

/// The person of the tests: confirms host keys when `confirms`, and gives `passwords` in turn.
#[derive(Default)]
pub struct Person {
    pub confirms: bool,
    pub passwords: VecDeque<String>,
    pub events: Vec<Event>,
    pub asked_for_passwords: u32,
}

impl Interaction for Person {
    fn report(&mut self, event: &Event) {
        self.events.push(event.clone());
    }

    fn confirm_host_key(&mut self, _computer: &str, _fingerprint: &str) -> bool {
        self.confirms
    }

    fn password(&mut self, _user: &str, _computer: &str) -> Option<String> {
        self.asked_for_passwords += 1;
        self.passwords.pop_front()
    }
}
