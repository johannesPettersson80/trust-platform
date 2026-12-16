//! The diagnosis of a socket block's link (specification 49 §8 item 4): its steps, each with its
//! result, whether it is what a working link gives and how long it took, and one sentence that
//! names the cause. The runtime gives what its scans last showed of the block and a [`Probe`] that
//! asks the network; the steps and their words are here, so that every runtime says the same.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};

use super::cause::{peer, port_named, Cause, Failure};
use super::client::{BlockKind, LinkState};
use super::history::{bytes, Counts};
use super::{AddressCheck, ConnectEntry, NameCheck, SocketAllowList};
use crate::datetime::civil_from_days;

/// What the scans last showed of a block, which its diagnosis tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Which block it is (§2).
    pub kind: BlockKind,
    /// A client's `Host` and `Port`, or a server's or a UDP socket's `LocalHost`, empty for every
    /// interface, and port; none while it is switched off.
    pub target: Option<(String, u16)>,
    /// A UDP socket's `RemoteHost` and `RemotePort`, where its sends go, while it is enabled; none
    /// for a TCP block, and for a UDP socket without a `RemoteHost` (§6).
    pub remote: Option<(String, u16)>,
    /// Whether that `RemoteHost` and `RemotePort` are the address and port of a sender that the
    /// socket took a datagram from and keeps, which a send answers without an entry of `connect`
    /// (§6 item 3); false for a TCP block.
    pub answers: bool,
    /// Its link's state; none once the program stopped.
    pub state: Option<LinkState>,
    /// Its link's `Detail` (§9).
    pub detail: String,
    /// Its latest error; empty without one.
    pub last_error: String,
    /// Its `Timeout` as an attempt counts it, in milliseconds; for a UDP socket the 5 s its sends
    /// resolve a name within (§6 item 3).
    pub timeout_ms: u64,
    /// Its `Timeout` as the program gave it, for example `T#3s`; for a UDP socket `T#5s`.
    pub timeout: String,
    /// Its `KeepAlive` as the program gave it; none when it sends no probes (§8 item 6).
    pub keep_alive: Option<String>,
    /// Its open connection: the address and port it reached, a server's client, or where a UDP
    /// socket receives, and since when, in microseconds since 1970 (UTC).
    pub open: Option<(SocketAddrV4, u64)>,
    /// Its link's counters (§8 item 7).
    pub counts: Counts,
}

/// A step of a diagnosis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    /// Step 1: the addresses a host name resolves to.
    Name,
    /// Step 2: the entry of `[runtime.sockets]` that allows the address.
    List,
    /// Step 3: the local address that reaches the host.
    Route,
    /// Step 4: a test connection to the port, or a server's port.
    Port,
    /// Step 5: the block's own connection.
    Connection,
}

impl StepKind {
    /// Its name in `comm.diagnose`'s answer.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::List => "list",
            Self::Route => "route",
            Self::Port => "port",
            Self::Connection => "connection",
        }
    }
}

/// A step's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Which step.
    pub kind: StepKind,
    /// What it found.
    pub result: String,
    /// Whether that is what a working link gives.
    pub ok: bool,
    /// How long it took, in whole milliseconds.
    pub ms: u64,
}

/// A diagnosis: the steps that apply, in order, and the cause, which the first failed step gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The steps.
    pub steps: Vec<Step>,
    /// The cause, in one sentence.
    pub cause: String,
}

impl Report {
    /// Whether no step failed.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.steps.iter().all(|step| step.ok)
    }
}

/// What a host name resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// Its IPv4 addresses, in the order the name servers gave them; none for a name that has IPv6
    /// addresses only.
    Found(Vec<Ipv4Addr>),
    /// The name servers' reason why it does not resolve.
    Failed(String),
    /// No answer came within the time given.
    NoAnswer,
}

/// What a diagnosis asks the network, as a block's attempt asks it (§4 item 1).
pub trait Probe {
    /// Milliseconds on a clock that only goes forward.
    fn now_ms(&mut self) -> u64;

    /// The IPv4 addresses `name` resolves to at `port`, as an attempt resolves it, unless
    /// `within_ms` passes first.
    fn resolve(&mut self, name: &str, port: u16, within_ms: u64) -> Resolution;

    /// The address of this computer that it would send from to reach `to`, found without sending
    /// anything on the network.
    ///
    /// # Errors
    ///
    /// The operating system's code for why none of its networks reaches `to`, when it gives one.
    fn route(&mut self, to: Ipv4Addr) -> Result<Ipv4Addr, Option<i32>>;

    /// A test connection to `to`, closed at once, unless `within_ms` passes first.
    ///
    /// # Errors
    ///
    /// The failure an attempt gives for what happened, `timeout` being the block's `Timeout` as the
    /// program gave it (§7).
    fn test(&mut self, to: SocketAddrV4, within_ms: u64, timeout: &str) -> Result<(), Failure>;
}

/// The diagnosis of `block`, whose `[runtime.sockets]` lists are `allow` (§8 item 4).
#[must_use]
pub fn diagnose(block: &Block, allow: &SocketAllowList, probe: &mut impl Probe) -> Report {
    let mut diagnosis = Diagnosis {
        block,
        probe,
        steps: Vec::new(),
        cause: None,
    };
    match (&block.target, block.kind) {
        (Some((local_host, port)), BlockKind::TcpServer) => {
            diagnosis.server(local_host, *port, allow);
        }
        (Some((local_host, port)), BlockKind::UdpSocket) => {
            diagnosis.udp(local_host, *port, allow);
        }
        (Some((host, port)), BlockKind::TcpClient) => diagnosis.client(host, *port, allow),
        (None, _) => {}
    }
    diagnosis.connection();
    let cause = diagnosis.cause.unwrap_or_else(|| works(block));
    Report {
        steps: diagnosis.steps,
        cause,
    }
}

/// A diagnosis while its steps run.
struct Diagnosis<'a, P> {
    block: &'a Block,
    probe: &'a mut P,
    steps: Vec<Step>,
    /// The cause the first failed step gave.
    cause: Option<String>,
}

impl<P: Probe> Diagnosis<'_, P> {
    /// Notes a step that gives what a working link gives.
    fn passed(&mut self, kind: StepKind, result: String, ms: u64) {
        self.steps.push(Step {
            kind,
            result,
            ok: true,
            ms,
        });
    }

    /// Notes a failed step and the cause it gives, unless an earlier step failed.
    fn failed(&mut self, kind: StepKind, result: String, ms: u64, cause: String) {
        self.steps.push(Step {
            kind,
            result,
            ok: false,
            ms,
        });
        self.cause.get_or_insert(cause);
    }

    /// The milliseconds since `before`, on the probe's clock.
    fn since(&mut self, before: u64) -> u64 {
        self.probe.now_ms().saturating_sub(before)
    }

    /// A client's steps 1 to 4, which end within its `Timeout`, the four together, as its attempt
    /// does (§4 item 1).
    fn client(&mut self, host: &str, port: u16, allow: &SocketAllowList) {
        let deadline = self.probe.now_ms().saturating_add(self.block.timeout_ms);
        let Some(addresses) = self.addresses(host, port, allow, deadline) else {
            return;
        };
        if self.block.state == Some(LinkState::Connected) {
            self.beside_connection(&addresses, port);
        } else {
            self.reach(&addresses, port, deadline);
        }
    }

    /// Steps 1 and 2: the addresses the lists let the block reach for `host` at `port`, as its
    /// attempt finds them (§3 items 1 and 2); none when it can reach none.
    fn addresses(
        &mut self,
        host: &str,
        port: u16,
        allow: &SocketAllowList,
        deadline: u64,
    ) -> Option<Vec<Ipv4Addr>> {
        if let Ok(address) = host.parse::<Ipv4Addr>() {
            return match allow.address_entry(address, port) {
                Ok(entry) => {
                    self.passed(StepKind::List, format!("allowed by \"{entry}\""), 0);
                    Some(vec![address])
                }
                // A UDP socket's answer to a sender it keeps needs no entry (§6 item 3).
                Err(AddressCheck::NotListed) if self.block.answers => {
                    let text = format!("answers {address}:{port}, which sent a datagram");
                    self.passed(StepKind::List, text, 0);
                    Some(vec![address])
                }
                Err(refusal) => {
                    let (text, cause) = address_refusal(refusal, address, port);
                    self.failed(StepKind::List, text, 0, cause);
                    None
                }
            };
        }
        let check = allow.check_name(host, port);
        if check == NameCheck::Refused {
            let text = Failure::not_in_connect(host, port).text().to_string();
            self.failed(StepKind::List, text, 0, missing_entry(host, port));
            return None;
        }
        let Some(found) = self.resolve(host, port, deadline) else {
            // A name that did not resolve: only its own entry can be checked.
            if let Some(entry) = allow.name_entry(host, port) {
                self.passed(StepKind::List, format!("allowed by \"{entry}\""), 0);
            }
            return None;
        };
        let mut allowed = Vec::new();
        let mut results = Vec::new();
        for address in found {
            match allow.resolved_entry(check, host, address, port) {
                Some(entry) => {
                    results.push(format!("{address} allowed by \"{entry}\""));
                    allowed.push(address);
                }
                None => results.push(format!("{address} in no entry")),
            }
        }
        if allowed.is_empty() {
            results.push(Failure::not_in_connect(host, port).text().to_string());
            self.failed(
                StepKind::List,
                results.join("; "),
                0,
                missing_entry(host, port),
            );
            return None;
        }
        self.passed(StepKind::List, results.join("; "), 0);
        Some(allowed)
    }

    /// Step 1: the IPv4 addresses `host` resolves to before `deadline`; none when it does not
    /// resolve.
    fn resolve(&mut self, host: &str, port: u16, deadline: u64) -> Option<Vec<Ipv4Addr>> {
        let before = self.probe.now_ms();
        let resolution = self
            .probe
            .resolve(host, port, deadline.saturating_sub(before));
        let ms = self.since(before);
        let cannot = Failure::cannot_resolve(host);
        let (text, cause) = match resolution {
            Resolution::Found(found) if !found.is_empty() => {
                let list: Vec<String> = found.iter().map(ToString::to_string).collect();
                self.passed(
                    StepKind::Name,
                    format!("{host} resolves to {}", list.join(", ")),
                    ms,
                );
                return Some(found);
            }
            Resolution::Found(_) => (
                format!("{}: no IPv4 address", cannot.text()),
                format!("{host} does not resolve: no IPv4 address."),
            ),
            Resolution::Failed(reason) => (
                format!("{}: {reason}", cannot.text()),
                format!("{host} does not resolve: {reason}."),
            ),
            Resolution::NoAnswer => (
                Failure::cannot_resolve_within(host, &self.block.timeout)
                    .text()
                    .to_string(),
                format!(
                    "The name servers did not answer for {host} within {}.",
                    self.block.timeout
                ),
            ),
        };
        self.failed(StepKind::Name, text, ms, cause);
        None
    }

    /// Step 3: the route to each of `addresses`; those that have one.
    fn routes(&mut self, addresses: &[Ipv4Addr]) -> Vec<Ipv4Addr> {
        let before = self.probe.now_ms();
        let mut routed = Vec::new();
        let mut results = Vec::new();
        for &address in addresses {
            match self.probe.route(address) {
                Ok(local) => {
                    results.push(format!("{address} from {local}"));
                    routed.push(address);
                }
                Err(code) => {
                    let text = format!("no network of this computer reaches {address}");
                    results.push(match code {
                        Some(code) => format!("{text} (os error {code})"),
                        None => text,
                    });
                }
            }
        }
        let ms = self.since(before);
        match (routed.is_empty(), addresses.last()) {
            (true, Some(last)) => self.failed(
                StepKind::Route,
                results.join("; "),
                ms,
                format!(
                    "No network of this computer reaches {last}: check its cable or Wi-Fi, its \
                     address and network mask, and its gateway."
                ),
            ),
            _ => self.passed(StepKind::Route, results.join("; "), ms),
        }
        routed
    }

    /// Steps 3 and 4 while the block's own connection is open: the route to the address it
    /// reached, and no test connection, which a device that serves one connection at a time could
    /// refuse, or answer by dropping the block's.
    fn beside_connection(&mut self, addresses: &[Ipv4Addr], port: u16) {
        let reached = self.block.open.map(|(peer, _)| peer);
        let addresses = match reached {
            Some(peer) => vec![*peer.ip()],
            None => addresses.to_vec(),
        };
        if self.routes(&addresses).is_empty() {
            return;
        }
        let result = match reached {
            Some(reached) => format!(
                "not tested: the block's connection to {} is open",
                peer(&reached.ip().to_string(), port)
            ),
            None => String::from("not tested: the block's connection is open"),
        };
        self.passed(StepKind::Port, result, 0);
    }

    /// Steps 3 and 4: the route to each of `addresses`, and a test connection to each that has
    /// one, in turn, until one accepts it or `deadline` passes.
    fn reach(&mut self, addresses: &[Ipv4Addr], port: u16, deadline: u64) {
        let routed = self.routes(addresses);
        if routed.is_empty() {
            return;
        }
        let before = self.probe.now_ms();
        let mut results = Vec::new();
        let mut last_failure = None;
        for address in routed {
            let at = self.probe.now_ms();
            let to = SocketAddrV4::new(address, port);
            let tested = self
                .probe
                .test(to, deadline.saturating_sub(at), &self.block.timeout);
            let took = self.since(at);
            match tested {
                Ok(()) => {
                    results.push(format!(
                        "{} accepted the test connection",
                        peer(&address.to_string(), port)
                    ));
                    let ms = self.since(before);
                    self.passed(StepKind::Port, results.join("; "), ms);
                    return;
                }
                Err(failure) => {
                    results.push(failure.text().to_string());
                    last_failure = Some((address, failure, took));
                    // `Timeout` has passed, which ends an attempt before its next address.
                    if self.probe.now_ms() >= deadline {
                        break;
                    }
                }
            }
        }
        let ms = self.since(before);
        if let Some((address, failure, took)) = last_failure {
            let cause = port_cause(&failure, address, port, took, &self.block.timeout);
            self.failed(StepKind::Port, results.join("; "), ms, cause);
        }
    }

    /// A server's steps, which test nothing on the network: the entry of `listen` that allows its
    /// port, and whether it listens (§5 item 1).
    fn server(&mut self, local_host: &str, port: u16, allow: &SocketAllowList) {
        match listen_result(allow, local_host, port) {
            Ok(result) => self.passed(StepKind::List, result, 0),
            Err((result, cause)) => {
                self.failed(StepKind::List, result, 0, cause);
                return;
            }
        }
        let place = if local_host.is_empty() {
            "every interface"
        } else {
            local_host
        };
        match self.block.state {
            Some(LinkState::Connecting | LinkState::Connected) => self.passed(
                StepKind::Port,
                format!("listening on port {} of {place}", port_named(port)),
                0,
            ),
            Some(LinkState::Failed) => {
                let error = self.latest_error().to_string();
                let cause = format!(
                    "The block cannot listen on port {}: {error}.",
                    port_named(port)
                );
                self.failed(StepKind::Port, error, 0, cause);
            }
            // A stopped program closed the port; a switched-off block shows no address.
            Some(LinkState::Disabled) | None => {}
        }
    }

    /// Step 5: the block's own connection, which the diagnosis only reads, and the link's counters
    /// (§8 item 7).
    fn connection(&mut self) {
        let block = self.block;
        let counters = counters(&block.counts, block.kind);
        let error = (!block.last_error.is_empty()).then_some(block.last_error.as_str());
        let not_open = |what: &str| {
            let mut parts = vec![what];
            parts.extend(error);
            parts.push(&counters);
            parts.join("; ")
        };
        match block.state {
            None => {
                let result = not_open("the program stopped");
                self.failed(
                    StepKind::Connection,
                    result,
                    0,
                    "The program is stopped.".into(),
                );
            }
            Some(LinkState::Disabled) => {
                let result = not_open("Disabled");
                self.failed(
                    StepKind::Connection,
                    result,
                    0,
                    "The block is switched off.".into(),
                );
            }
            Some(LinkState::Connected) => {
                let result = match block.open {
                    Some((local, since)) if block.kind == BlockKind::UdpSocket => {
                        format!("{}; {counters}", self.socket_open(local, since))
                    }
                    Some((reached, since)) => format!("{}; {counters}", self.open(reached, since)),
                    None => format!(
                        "{}; {counters}",
                        stated(LinkState::Connected, &block.detail)
                    ),
                };
                self.passed(StepKind::Connection, result, 0);
            }
            Some(LinkState::Connecting) if block.kind == BlockKind::TcpServer => {
                self.passed(
                    StepKind::Connection,
                    format!("waiting for a client; {counters}"),
                    0,
                );
            }
            Some(state) if block.kind == BlockKind::UdpSocket => {
                let result = not_open(&stated(state, &block.detail));
                let cause = match error {
                    Some(error) => format!("The socket is not open: {error}."),
                    None => String::from("The socket is not open yet."),
                };
                self.failed(StepKind::Connection, result, 0, cause);
            }
            Some(state) => {
                let result = not_open(&stated(state, &block.detail));
                let cause = match error {
                    Some(error) => format!(
                        "The port accepts a test connection, but the block's own connection is \
                         not open: {error}."
                    ),
                    None => String::from(
                        "The port accepts a test connection, but the block's own connection is \
                         not open yet.",
                    ),
                };
                self.failed(StepKind::Connection, result, 0, cause);
            }
        }
    }

    /// The block's open connection to `reached` since `since`, with when bytes last went each way
    /// and its keep-alive.
    fn open(&self, reached: SocketAddrV4, since: u64) -> String {
        let block = self.block;
        let mut parts = vec![format!(
            "open since {} to {}",
            utc(since),
            peer(&reached.ip().to_string(), reached.port())
        )];
        parts.extend(self.last_bytes());
        parts.push(match &block.keep_alive {
            Some(keep_alive) => format!("keep-alive {keep_alive}"),
            None => String::from("no keep-alive"),
        });
        parts.join(", ")
    }

    /// When bytes last went in and out, once they went that way.
    fn last_bytes(&self) -> Vec<String> {
        let counts = &self.block.counts;
        let mut parts = Vec::new();
        if let Some(at) = counts.last_in_us {
            parts.push(format!("last in {}", utc(at)));
        }
        if let Some(at) = counts.last_out_us {
            parts.push(format!("last out {}", utc(at)));
        }
        parts
    }

    /// The block's latest error, or its `Detail` without one.
    fn latest_error(&self) -> &str {
        if self.block.last_error.is_empty() {
            &self.block.detail
        } else {
            &self.block.last_error
        }
    }
}

/// The cause when no step failed: the link works.
fn works(block: &Block) -> String {
    if block.kind == BlockKind::UdpSocket {
        return match (&block.target, block.open) {
            (Some((local_host, _)), Some((local, _))) => {
                format!(
                    "The socket is open on {}.",
                    udp::place(local_host, local.port())
                )
            }
            _ => String::from("The socket is open."),
        };
    }
    let reached = block
        .open
        .map(|(reached, _)| peer(&reached.ip().to_string(), reached.port()));
    match (&block.target, reached) {
        (Some((_, port)), Some(client)) if block.kind == BlockKind::TcpServer => format!(
            "The server listens on port {}; it serves {client}.",
            port_named(*port)
        ),
        (Some((_, port)), None) if block.kind == BlockKind::TcpServer => format!(
            "The server listens on port {}; no client is connected.",
            port_named(*port)
        ),
        (_, Some(reached)) => format!("The link works: its connection to {reached} is open."),
        (_, None) => String::from("The link works: its connection is open."),
    }
}

/// The text and the cause of the refusal of `address`, a block's `Host`, at `port` (§7).
fn address_refusal(refusal: AddressCheck, address: Ipv4Addr, port: u16) -> (String, String) {
    let host = address.to_string();
    match refusal {
        AddressCheck::Broadcast => (
            Failure::broadcast(address).text().to_string(),
            format!("{address} is a broadcast address; name it in [runtime.sockets] connect."),
        ),
        AddressCheck::NoDestination => (
            Failure::no_destination(address).text().to_string(),
            format!("{address} is no address to reach."),
        ),
        AddressCheck::NotListed | AddressCheck::Allowed => (
            Failure::not_in_connect(&host, port).text().to_string(),
            missing_entry(&host, port),
        ),
    }
}

/// The cause for a `Host` and `Port` that no entry of `connect` allows: the entry to add, or, for a
/// `Host` that is no IPv4 address and no host name, whose entry `runtime.toml` would refuse, that
/// the block's `Host` is to be corrected.
fn missing_entry(host: &str, port: u16) -> String {
    if format!("{host}:{port}").parse::<ConnectEntry>().is_err() {
        return format!(
            "{host} is no IPv4 address or host name, so no entry of [runtime.sockets] connect \
             can allow it; correct the block's Host."
        );
    }
    format!(
        "[runtime.sockets] connect does not allow {}; add \"{host}:{port}\" to it.",
        peer(host, port)
    )
}

/// A server's result of the step `list` for its `LocalHost` and `Port` (§8 item 4): the entry of
/// `listen` that allows them, as `runtime.toml` writes it.
///
/// # Errors
///
/// The refusal's §7 text, and the cause it gives.
fn listen_result(
    allow: &SocketAllowList,
    local_host: &str,
    port: u16,
) -> Result<String, (String, String)> {
    match allow.check_listen(local_host, port) {
        Ok(local) => {
            let written = match allow.listen_entry(local, port) {
                Some(entry) if entry.address.is_some() => format!("\"{entry}\""),
                _ => port.to_string(),
            };
            Ok(format!("allowed by {written}"))
        }
        Err(failure) => {
            let cause = listen_cause(&failure, local_host, port);
            Err((failure.text().to_string(), cause))
        }
    }
}

/// The cause for a server's `LocalHost` and `Port` that `listen` does not allow, `failure` being
/// the refusal: the entry to add, or the refusal's text as a sentence.
fn listen_cause(failure: &Failure, local_host: &str, port: u16) -> String {
    if local_host.is_empty() {
        return format!(
            "[runtime.sockets] listen does not allow port {}; add {port} to it.",
            port_named(port)
        );
    }
    match local_host.parse::<Ipv4Addr>() {
        Ok(address) if !address.is_unspecified() => format!(
            "[runtime.sockets] listen does not allow {}; add \"{local_host}:{port}\" to it.",
            peer(local_host, port)
        ),
        _ => sentence(failure.text()),
    }
}

/// The warning that `trust-runtime build` and the language server give for a client's `Host` and
/// `Port` written as literals (specification 49 §8 item 5): the cause that the diagnosis's list
/// step gives for them, or none when the lists allow them or only resolving the name could tell,
/// as the build resolves no name. `host` is the block's `Host` without the spaces around it.
pub fn connect_warning(allow: &SocketAllowList, host: &str, port: u16) -> Option<String> {
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        return allow
            .address_entry(address, port)
            .err()
            .map(|refusal| address_refusal(refusal, address, port).1);
    }
    (allow.check_name(host, port) == NameCheck::Refused).then(|| missing_entry(host, port))
}

/// The warning for a server's `LocalHost` and `Port` written as literals (specification 49 §8 item
/// 5): the cause that the diagnosis's list step gives when `listen` does not allow them, or none.
/// `local_host` is the block's `LocalHost` without the spaces around it, empty for every interface.
pub fn listen_warning(allow: &SocketAllowList, local_host: &str, port: u16) -> Option<String> {
    allow
        .check_listen(local_host, port)
        .err()
        .map(|failure| listen_cause(&failure, local_host, port))
}

/// The cause for the test connection to `address` at `port` that failed with `failure` after
/// `took` milliseconds.
fn port_cause(failure: &Failure, address: Ipv4Addr, port: u16, took: u64, timeout: &str) -> String {
    let port = port_named(port);
    match failure.cause() {
        Cause::Refused => format!(
            "Nothing listens on port {port} of {address}: the host refused the test connection in \
             {took} ms."
        ),
        Cause::NoAnswer => format!(
            "{address} did not answer on port {port} within {timeout}: the host is off, its \
             address is wrong, or a firewall drops the connection."
        ),
        _ => format!("{address} cannot be reached: {}.", failure.text()),
    }
}

/// A link's state and its `Detail`, as Devices & Connections shows them.
fn stated(state: LinkState, detail: &str) -> String {
    if detail.is_empty() {
        state.name().to_string()
    } else {
        format!("{} · {detail}", state.name())
    }
}

/// A link's counters, as Devices & Connections words them (§8 item 7): a UDP socket's with the
/// datagrams it dropped.
fn counters(counts: &Counts, kind: BlockKind) -> String {
    let plural = |count: u64, one: &str| {
        if count == 1 {
            format!("1 {one}")
        } else {
            format!("{count} {one}s")
        }
    };
    let mut words = format!(
        "{}, {}, {} in, {} out",
        plural(counts.connections, "connection"),
        plural(counts.failures, "failure"),
        bytes(counts.bytes_in),
        bytes(counts.bytes_out)
    );
    if kind == BlockKind::UdpSocket {
        words.push_str(&format!(", {} dropped", plural(counts.dropped, "datagram")));
    }
    words
}

/// `text` as a sentence: its first letter a capital, and a full stop at its end.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

/// `us` microseconds since 1970 as a time in UTC with microseconds, for example
/// `2026-12-13T10:15:42.123456Z`, as Devices & Connections gives when bytes last went.
fn utc(us: u64) -> String {
    let seconds = us / 1_000_000;
    let days = i64::try_from(seconds / 86_400).unwrap_or(i64::MAX);
    let (year, month, day) = civil_from_days(days);
    let rest = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:06}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60,
        us % 1_000_000
    )
}

#[cfg(test)]
mod tests;
mod udp;
