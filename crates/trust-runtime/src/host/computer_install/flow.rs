//! The steps of an install, an update and a removal (specification 34 TARGET-11), in their
//! order, against the connection's traits and the tools' own side ([`Tools`]), so that a test
//! runs them against a computer of its own. Each step is reported when it starts and when it is
//! done; the first that fails ends the operation with its reason.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

use super::events::{Event, Step};
use super::facts::{other_system, Facts, Platform, FACTS_COMMAND};
use super::files::{authorized_keys_line, every_address, io_toml, runtime_toml, UNIT};
use super::interaction::Interaction;
use super::known_hosts::{self, HostKey, Trust};
use super::package::{mismatch_message, Package};
use super::plan::{
    authorize_key_command, certificate_command, clear_stage_command, create_project_script,
    install_software_script, journal_command, local_status_command, posix, prepare_stage_command,
    prune_script, put_command, remove_script, sha256_command, stage_folder, start_command,
    switch_script, Inventory, EXISTS_STATUS, INVENTORY_COMMAND, LINK, STAGED_IO_TOML,
    STAGED_RUNTIME_TOML, STAGED_UNIT, VERSION_STATUS,
};
use super::remote::{Connector, Credential, Remote, SignInError};
use super::root::{find_root, succeeded, Root};
use super::target::{check_runtime_name, SshTarget};

/// How long the runtimes have to answer once their services started.
pub const READY_WITHIN: Duration = Duration::from_secs(30);

/// What an operation needs of the tools' own computer.
pub trait Tools {
    /// The tools' release, which an install and an update install.
    fn version(&self) -> String;

    /// truST's known-hosts file.
    fn known_hosts(&self) -> std::path::PathBuf;

    /// The keys that sign in before a password is asked for: the file of `--key`, truST's own key
    /// when it exists, and the keys of the user's SSH agent.
    fn keys(&mut self) -> Vec<Credential>;

    /// truST's public key, `ssh-ed25519 <base64>`, made at its first use.
    ///
    /// # Errors
    ///
    /// The key cannot be made or read.
    fn own_public_key(&mut self) -> Result<String, String>;

    /// This computer's name, for the comment of truST's key.
    fn this_computer(&self) -> String;

    /// The package for `platform`, the platform of `computer`, checked against its release's
    /// sums, with its progress in bytes of a total.
    ///
    /// # Errors
    ///
    /// [`super::package`]'s reasons.
    fn package(
        &mut self,
        platform: Platform,
        computer: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Package, String>;

    /// A new control token.
    ///
    /// # Errors
    ///
    /// The secure random source failed.
    fn token(&mut self) -> Result<String, String>;

    /// Whether the runtime at `endpoint`, whose certificate has the SHA-256 `cert_sha256`,
    /// answers `status` with `token`.
    fn answers(&mut self, endpoint: &str, cert_sha256: &str, token: &str) -> bool;

    /// Records that the runtime at `endpoint` has the certificate whose SHA-256 is `cert_sha256`, in
    /// truST's known runtimes (specification 11 §6.8.0b), so that the tools trust that certificate
    /// for that endpoint. A record that fails is the tools' to report; the install stands.
    fn trust_runtime(&mut self, endpoint: &str, cert_sha256: &str);

    /// Deletes the runtimes of `computer` from truST's known runtimes, as [`Self::trust_runtime`]
    /// reports a failure.
    fn forget_computer(&mut self, computer: &str);

    /// The time since an instant of the tools' choice.
    fn now(&mut self) -> Duration;

    /// Waits for `duration`.
    fn sleep(&mut self, duration: Duration);
}

/// Why an operation failed: the step and the reason in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The step that failed.
    pub step: Step,
    /// Why, in words.
    pub error: String,
}

/// Installs truST's runtime `runtime` on `target`'s computer, and reports each step to `io`.
///
/// # Errors
///
/// The step that failed, with its reason; the reason is reported too.
pub fn install<C: Connector>(
    connector: &mut C,
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    target: &SshTarget,
    runtime: &str,
) -> Result<Event, Failure> {
    let outcome = check_runtime_name(runtime)
        .map_err(|error| Failure {
            step: Step::Check,
            error,
        })
        .and_then(|()| {
            let (mut remote, password) = open(connector, tools, io, target)?;
            let mut staged = None;
            let outcome = install_on(
                &mut remote,
                tools,
                io,
                target,
                runtime,
                password,
                &mut staged,
            );
            clear(&mut remote, staged);
            outcome
        });
    finish(io, outcome)
}

/// Updates truST on `target`'s computer to the tools' release, and reports each step to `io`.
///
/// # Errors
///
/// The step that failed, with its reason; the reason is reported too.
pub fn update<C: Connector>(
    connector: &mut C,
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    target: &SshTarget,
) -> Result<Event, Failure> {
    let outcome = open(connector, tools, io, target).and_then(|(mut remote, password)| {
        let mut staged = None;
        let outcome = update_on(&mut remote, tools, io, target, password, &mut staged);
        clear(&mut remote, staged);
        outcome
    });
    finish(io, outcome)
}

/// Removes truST from `target`'s computer, with `delete_projects` its projects, their retained
/// values and the user `trust` too, and reports each step to `io`.
///
/// # Errors
///
/// The step that failed, with its reason; the reason is reported too.
pub fn remove<C: Connector>(
    connector: &mut C,
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    target: &SshTarget,
    delete_projects: bool,
) -> Result<Event, Failure> {
    let outcome = open(connector, tools, io, target).and_then(|(mut remote, password)| {
        let computer = target.computer.as_str();
        step(io, Step::Remove, |io| {
            let facts = read_facts(&mut remote, computer)?;
            let root = find_root(
                &mut remote,
                facts.root,
                password.as_deref(),
                &mut || io.password(&target.user, computer),
                &target.user,
                computer,
            )?;
            let inventory = read_inventory(&mut remote, &root, computer)?;
            let script = remove_script(&inventory, delete_projects);
            succeeded(root.run(&mut remote, &script)?, "remove", computer)?;
            tools.forget_computer(computer);
            Ok(Event::Removed)
        })
    });
    finish(io, outcome)
}

/// Connects, checks the host key and signs in: the steps `connect` and `sign_in`. Gives the
/// connection and the password when the sign-in used one.
fn open<C: Connector>(
    connector: &mut C,
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    target: &SshTarget,
) -> Result<(C::Remote, Option<String>), Failure> {
    let known_hosts = tools.known_hosts();
    let host_key = step(io, Step::Connect, |io| {
        connect(connector, io, &known_hosts, target)
    })?;
    step(io, Step::SignIn, |io| {
        sign_in(connector, tools, io, target, &host_key, &known_hosts)
    })
}

fn install_on<R: Remote>(
    remote: &mut R,
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    target: &SshTarget,
    runtime: &str,
    password: Option<String>,
    staged: &mut Option<(String, String)>,
) -> Result<Event, Failure> {
    let computer = target.computer.as_str();
    let version = tools.version();
    let (facts, platform, root, inventory) = step(io, Step::Check, |io| {
        let (facts, platform, root, inventory) = check(remote, io, target, password.as_deref())?;
        if inventory.has_runtime(runtime) {
            return Err(taken(computer, runtime));
        }
        if let Some(current) = inventory
            .current
            .as_ref()
            .filter(|current| **current != version)
        {
            return Err(format!(
                "{computer} has truST {current}, and this is truST {version}. Update truST there \
                 first."
            ));
        }
        Ok((facts, platform, root, inventory))
    })?;
    let stage = stage_folder(&facts.home);
    let package = fetch_package(tools, io, platform, computer)?;
    step(io, Step::Send, |io| {
        send(remote, io, &package, &stage, computer, staged)
    })?;
    let port = inventory.next_port();
    let web_port = inventory.next_web_port();
    let (token, cert_sha256) = step(io, Step::Install, |_| {
        install_software(remote, &root, &version, &package, &stage, true, computer)?;
        if password.is_some() {
            authorize(remote, tools, computer)?;
        }
        let token = tools.token()?;
        put(
            remote,
            &stage,
            STAGED_RUNTIME_TOML,
            runtime_toml(
                runtime,
                &token,
                every_address(target.address()),
                port,
                web_port,
            )
            .as_bytes(),
            computer,
        )?;
        put(
            remote,
            &stage,
            STAGED_IO_TOML,
            io_toml().as_bytes(),
            computer,
        )?;
        let output = root.run(remote, &create_project_script(runtime, &stage))?;
        if output.status == Some(EXISTS_STATUS) {
            return Err(taken(computer, runtime));
        }
        succeeded(output, "create-project", computer)?;
        let addresses: Vec<_> = target.address().into_iter().collect();
        let output = succeeded(
            root.run(remote, &certificate_command(runtime, &addresses))?,
            "tls generate",
            computer,
        )?;
        let cert_sha256 = output
            .stdout_text()
            .lines()
            .map(str::trim)
            .rfind(|line| is_sha256(line))
            .map(str::to_string)
            .ok_or_else(|| format!("{computer} made no certificate for the runtime. Try again."))?;
        Ok((token, cert_sha256))
    })?;
    step(io, Step::Service, |_| {
        succeeded(
            root.run(remote, &start_command(runtime))?,
            "systemctl enable",
            computer,
        )
        .map(drop)
    })?;
    let endpoint = control_endpoint(target, port);
    step(io, Step::Ready, |_| {
        if wait_for(tools, |tools| {
            tools.answers(&endpoint, &cert_sha256, &token)
        }) {
            return Ok(());
        }
        if root.run(remote, &local_status_command(runtime))?.success() {
            return Err(format!(
                "truST runs on {computer}, but port {port} does not answer. A firewall there may \
                 block it: open the port, then add the runtime by its address."
            ));
        }
        Err(did_not_start(
            computer,
            runtime,
            &journal(remote, &root, runtime)?,
        ))
    })?;
    tools.trust_runtime(&endpoint, &cert_sha256);
    Ok(Event::Installed {
        runtime: runtime.to_string(),
        endpoint,
        cert_sha256,
        token,
        version,
    })
}

/// Why a runtime cannot be installed under a name that `computer` has already.
fn taken(computer: &str, runtime: &str) -> String {
    format!(
        "{computer} has a runtime called {runtime} already. Choose another name, or add that one by \
         its address."
    )
}

/// A runtime that does not run although it is installed, with the end of its log.
fn did_not_start(computer: &str, runtime: &str, journal: &str) -> String {
    format!(
        "truST is installed on {computer}, but the runtime {runtime} did not start. Its log \
         ends:\n{journal}"
    )
}

fn update_on<R: Remote>(
    remote: &mut R,
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    target: &SshTarget,
    password: Option<String>,
    staged: &mut Option<(String, String)>,
) -> Result<Event, Failure> {
    let computer = target.computer.as_str();
    let version = tools.version();
    let (facts, platform, root, inventory) = step(io, Step::Check, |io| {
        check(remote, io, target, password.as_deref())
    })?;
    if inventory.current.as_deref() == Some(version.as_str()) {
        return Ok(Event::Updated {
            version,
            previous: None,
        });
    }
    let stage = stage_folder(&facts.home);
    let package = fetch_package(tools, io, platform, computer)?;
    step(io, Step::Send, |io| {
        send(remote, io, &package, &stage, computer, staged)
    })?;
    step(io, Step::Install, |_| {
        install_software(remote, &root, &version, &package, &stage, false, computer)?;
        if password.is_some() {
            authorize(remote, tools, computer)?;
        }
        Ok(())
    })?;
    step(io, Step::Service, |_| {
        let Err(error) = succeeded(
            root.run(remote, &switch_script(&version, &inventory.active))?,
            "switch",
            computer,
        ) else {
            return Ok(());
        };
        // A switch that failed may have stopped the services and moved the link already: it goes
        // back as a runtime that does not answer does, so no runtime stays stopped on the new
        // release (TARGET-11, "Update").
        let Some(previous) = &inventory.current else {
            return Err(error);
        };
        match root
            .run(remote, &switch_script(previous, &inventory.active))
            .and_then(|output| succeeded(output, "switch", computer))
        {
            Ok(_) => Err(format!(
                "{error}\nThe update did not work, so {computer} runs truST {previous} again."
            )),
            Err(back) => Err(format!(
                "{error}\nThe update did not work, and neither did going back to truST {previous}: \
                 {back}"
            )),
        }
    })?;
    step(io, Step::Ready, |_| {
        for runtime in &inventory.active {
            let answers = wait_for(tools, |_| {
                root.run(remote, &local_status_command(runtime))
                    .is_ok_and(|output| output.success())
            });
            if answers {
                continue;
            }
            let Some(previous) = &inventory.current else {
                let journal = journal(remote, &root, runtime)?;
                return Err(did_not_start(computer, runtime, &journal));
            };
            let journal = journal(remote, &root, runtime)?;
            succeeded(
                root.run(remote, &switch_script(previous, &inventory.active))?,
                "switch",
                computer,
            )?;
            return Err(format!(
                "The runtime {runtime} did not start with truST {version}, so {computer} runs truST \
                 {previous} again. The log of {runtime} ends:\n{journal}"
            ));
        }
        let mut keep = vec![version.as_str()];
        keep.extend(inventory.current.as_deref());
        succeeded(
            root.run(remote, &prune_script(&inventory, &keep))?,
            "prune",
            computer,
        )
        .map(drop)
    })?;
    Ok(Event::Updated {
        version,
        previous: inventory.current,
    })
}

/// Runs `work` as `step`: reports its start and, when it succeeds, its end.
fn step<T>(
    io: &mut dyn Interaction,
    step: Step,
    work: impl FnOnce(&mut dyn Interaction) -> Result<T, String>,
) -> Result<T, Failure> {
    io.report(&Event::Started(step));
    let value = work(io).map_err(|error| Failure { step, error })?;
    io.report(&Event::Done(step));
    Ok(value)
}

/// Reports the operation's end: its result, or the step that failed and why.
fn finish(io: &mut dyn Interaction, outcome: Result<Event, Failure>) -> Result<Event, Failure> {
    match &outcome {
        Ok(event) => io.report(event),
        Err(failure) => io.report(&Event::Failed {
            step: failure.step,
            error: failure.error.clone(),
        }),
    }
    outcome
}

/// The step `connect`: the computer's host key, checked against truST's known-hosts file `file`.
fn connect<C: Connector>(
    connector: &mut C,
    io: &mut dyn Interaction,
    file: &Path,
    target: &SshTarget,
) -> Result<HostKey, String> {
    let presented = connector.host_key(target)?;
    let pattern = target.host_pattern();
    match known_hosts::trust(&known_hosts::read(file)?, &pattern, &presented) {
        Trust::Known => Ok(presented),
        Trust::Changed { known } => Err(known_hosts::changed_message(
            &target.computer,
            &presented,
            &known,
            file,
        )),
        Trust::Unknown => {
            if !io.confirm_host_key(&target.computer, &presented.fingerprint()) {
                return Err(format!(
                    "truST did not sign in, because the key of {} was not confirmed.",
                    target.computer
                ));
            }
            known_hosts::add(file, &pattern, &presented)?;
            Ok(presented)
        }
    }
}

/// The step `sign_in`: the keys first, then the password that `io` gives.
fn sign_in<C: Connector>(
    connector: &mut C,
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    target: &SshTarget,
    host_key: &HostKey,
    known_hosts: &Path,
) -> Result<(C::Remote, Option<String>), String> {
    let changed = |presented: HostKey| {
        known_hosts::changed_message(&target.computer, &presented, host_key, known_hosts)
    };
    let keys = tools.keys();
    if !keys.is_empty() {
        match connector.sign_in(target, host_key, &keys) {
            Ok(remote) => return Ok((remote, None)),
            Err(SignInError::Refused) => {}
            Err(SignInError::HostKeyChanged(presented)) => return Err(changed(presented)),
            Err(SignInError::Failed(reason)) => return Err(reason),
        }
    }
    let password = io.password(&target.user, &target.computer).ok_or_else(|| {
        format!(
            "No password was given for {} on {}. Nothing was changed there.",
            target.user, target.computer
        )
    })?;
    match connector.sign_in(target, host_key, &[Credential::Password(password.clone())]) {
        Ok(remote) => Ok((remote, Some(password))),
        Err(SignInError::Refused) => Err(format!(
            "{} did not take the password of {}. Check the user name and the password.",
            target.computer, target.user
        )),
        Err(SignInError::HostKeyChanged(presented)) => Err(changed(presented)),
        Err(SignInError::Failed(reason)) => Err(reason),
    }
}

/// The step `check`'s reading: the computer's facts and platform, root rights and what it holds
/// of truST, refusing a `trust-runtime` that these tools did not install (TARGET-11). Writes
/// nothing.
fn check<R: Remote>(
    remote: &mut R,
    io: &mut dyn Interaction,
    target: &SshTarget,
    password: Option<&str>,
) -> Result<(Facts, Platform, Root, Inventory), String> {
    let computer = target.computer.as_str();
    let facts = read_facts(remote, computer)?;
    let platform = facts.platform()?;
    let root = find_root(
        remote,
        facts.root,
        password,
        &mut || io.password(&target.user, computer),
        &target.user,
        computer,
    )?;
    let inventory = read_inventory(remote, &root, computer)?;
    if inventory.installed_otherwise {
        return Err(format!(
            "{computer} has a truST that was installed by hand ({LINK}). Stop its service and \
             remove it, then try again."
        ));
    }
    Ok((facts, platform, root, inventory))
}

/// The step `package`.
fn fetch_package(
    tools: &mut dyn Tools,
    io: &mut dyn Interaction,
    platform: Platform,
    computer: &str,
) -> Result<Package, Failure> {
    step(io, Step::Package, |io| {
        tools.package(platform, computer, &mut |bytes, total| {
            io.report(&Event::Progress {
                step: Step::Package,
                bytes,
                total,
            });
        })
    })
}

/// The step `send`: the package into the stage folder, reported about once a megabyte, and its
/// sum checked there.
fn send(
    remote: &mut dyn Remote,
    io: &mut dyn Interaction,
    package: &Package,
    stage: &str,
    computer: &str,
    staged: &mut Option<(String, String)>,
) -> Result<(), String> {
    succeeded(
        remote.run(&prepare_stage_command(stage), b"")?,
        "mkdir",
        computer,
    )?;
    *staged = Some((stage.to_string(), package.name.clone()));
    let path = format!("{stage}/{}", package.name);
    let mut file = File::open(&package.file)
        .map_err(|error| format!("{}: {error}", package.file.display()))?;
    let total = package.size;
    let mut reported = None;
    let output = remote.stream(&put_command(&path), &mut file, total, &mut |bytes| {
        if reported.is_none_or(|reported| bytes >= reported + (1 << 20)) || bytes == total {
            reported = Some(bytes);
            io.report(&Event::Progress {
                step: Step::Send,
                bytes,
                total: Some(total),
            });
        }
    })?;
    succeeded(output, "cat", computer)?;
    let output = succeeded(
        remote.run(&sha256_command(&path), b"")?,
        "sha256sum",
        computer,
    )?;
    let sum = output
        .stdout_text()
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if sum != package.sha256 {
        return Err(mismatch_message(&package.name, &sum, &package.sha256));
    }
    Ok(())
}

/// The software of `version` from the package in the stage folder, with the unit.
fn install_software(
    remote: &mut dyn Remote,
    root: &Root,
    version: &str,
    package: &Package,
    stage: &str,
    link: bool,
    computer: &str,
) -> Result<(), String> {
    put(remote, stage, STAGED_UNIT, UNIT.as_bytes(), computer)?;
    let output = root.run(
        remote,
        &install_software_script(version, &package.name, stage, link),
    )?;
    if output.status == Some(VERSION_STATUS) {
        return Err(format!(
            "The package {} holds {}, not truST {version}.",
            package.name,
            output.stderr_text()
        ));
    }
    succeeded(output, "install-software", computer).map(drop)
}

/// truST's key in the signing-in user's `~/.ssh/authorized_keys`, so that the next operation
/// needs no password.
fn authorize(remote: &mut dyn Remote, tools: &mut dyn Tools, computer: &str) -> Result<(), String> {
    let public = tools.own_public_key()?;
    let command = public
        .split_whitespace()
        .nth(1)
        .and_then(authorize_key_command)
        .ok_or_else(|| format!("truST's public key is no OpenSSH key: {public}"))?;
    let line = authorized_keys_line(&public, &tools.this_computer());
    succeeded(
        remote.run(&command, format!("{line}\n").as_bytes())?,
        "authorized_keys",
        computer,
    )
    .map(drop)
}

/// Writes `content` into the stage folder as `name`.
fn put(
    remote: &mut dyn Remote,
    stage: &str,
    name: &str,
    content: &[u8],
    computer: &str,
) -> Result<(), String> {
    succeeded(
        remote.run(&put_command(&format!("{stage}/{name}")), content)?,
        "cat",
        computer,
    )
    .map(drop)
}

fn read_facts(remote: &mut dyn Remote, computer: &str) -> Result<Facts, String> {
    let output = remote.run(&posix(FACTS_COMMAND), b"")?;
    // Windows has no `sh`; its own shell says what it is.
    if !output.success()
        && remote
            .run(WINDOWS_VERSION, b"")?
            .stdout_text()
            .contains("Windows")
    {
        return Err(other_system("Windows"));
    }
    let output = succeeded(output, "uname", computer)?;
    Facts::parse(&output.stdout_text())
}

/// The command that a Windows computer answers with its version, whatever shell its SSH server gives.
const WINDOWS_VERSION: &str = "cmd /c ver";

fn read_inventory(
    remote: &mut dyn Remote,
    root: &Root,
    computer: &str,
) -> Result<Inventory, String> {
    let output = succeeded(root.run(remote, INVENTORY_COMMAND)?, "inventory", computer)?;
    Ok(Inventory::parse(&output.stdout_text()))
}

/// The last 20 lines of `runtime`'s journal.
fn journal(remote: &mut dyn Remote, root: &Root, runtime: &str) -> Result<String, String> {
    Ok(root
        .run(remote, &journal_command(runtime))?
        .stdout_text()
        .trim_end()
        .to_string())
}

/// Removes what the operation put into the stage folder. A failure leaves the files, which
/// only their user may read; the operation's outcome stands.
fn clear(remote: &mut dyn Remote, staged: Option<(String, String)>) {
    if let Some((stage, package)) = staged {
        let _ = remote.run(&clear_stage_command(&stage, &package), b"");
    }
}

/// Whether `ready` holds within [`READY_WITHIN`], asked once a second.
fn wait_for(tools: &mut dyn Tools, mut ready: impl FnMut(&mut dyn Tools) -> bool) -> bool {
    let start = tools.now();
    loop {
        if ready(tools) {
            return true;
        }
        if tools.now().saturating_sub(start) >= READY_WITHIN {
            return false;
        }
        tools.sleep(Duration::from_secs(1));
    }
}

/// The runtime's control endpoint as the tools reach it: `tls://<computer>:<port>`, an IPv6
/// address in brackets.
#[must_use]
pub fn control_endpoint(target: &SshTarget, port: u16) -> String {
    match target.address() {
        Some(std::net::IpAddr::V6(address)) => format!("tls://[{address}]:{port}"),
        _ => format!("tls://{}:{port}", target.computer),
    }
}

/// Whether `text` is a SHA-256 sum as `tls generate` prints it: 64 lowercase hexadecimal digits.
fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
