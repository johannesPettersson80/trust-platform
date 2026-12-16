//! Specification 49 §8 item 4: every expected result and cause is worked out by hand from the
//! item's words, the §7 texts and the example lists of §3, on a network the test sets up. Each
//! test names the wrong behaviour it catches.

use super::*;
use crate::sockets::ListenEntry;
use alloc::string::ToString;
use alloc::vec;

/// 2026-12-13T10:15:42.123456Z: 20,800 days after 1970-01-01, then 36,942 s and 123,456 µs.
const SINCE_US: u64 = 1_797_156_942_123_456;

/// How a test connection to an address fares.
#[derive(Clone, Copy)]
enum Port {
    /// It is accepted after so many milliseconds.
    Accepts(u64),
    /// The host refuses it after so many milliseconds.
    Refuses(u64),
    /// Nothing answers, so it takes all the time it is given.
    Silent,
}

/// A network the test sets up, whose clock moves only as its answers take time, and which notes
/// every question in order. A route or a test connection that the test did not set up fails the
/// test: the diagnosis asked for something it must not.
#[derive(Default)]
struct Network {
    clock: u64,
    /// What a name resolves to, and after how many milliseconds.
    names: Vec<(&'static str, Resolution, u64)>,
    /// The local address that reaches an address, or the operating system's code for none.
    routes: Vec<(&'static str, Result<&'static str, Option<i32>>)>,
    ports: Vec<(&'static str, Port)>,
    asked: Vec<String>,
}

impl Network {
    fn resolves(mut self, name: &'static str, found: &[&str], ms: u64) -> Self {
        let found = found.iter().map(|address| ip(address)).collect();
        self.names.push((name, Resolution::Found(found), ms));
        self
    }

    fn route(mut self, to: &'static str, from: &'static str) -> Self {
        self.routes.push((to, Ok(from)));
        self
    }

    fn port(mut self, address: &'static str, port: Port) -> Self {
        self.ports.push((address, port));
        self
    }
}

impl Probe for Network {
    fn now_ms(&mut self) -> u64 {
        self.clock
    }

    fn resolve(&mut self, name: &str, port: u16, within_ms: u64) -> Resolution {
        self.asked
            .push(format!("resolve {name}:{port} within {within_ms}"));
        let (resolution, ms) = self
            .names
            .iter()
            .find(|(known, _, _)| *known == name)
            .map(|(_, resolution, ms)| (resolution.clone(), *ms))
            .expect("a name the test set up");
        if ms > within_ms {
            self.clock += within_ms;
            return Resolution::NoAnswer;
        }
        self.clock += ms;
        resolution
    }

    fn route(&mut self, to: Ipv4Addr) -> Result<Ipv4Addr, Option<i32>> {
        self.asked.push(format!("route {to}"));
        let to = to.to_string();
        self.routes
            .iter()
            .find(|(known, _)| *known == to)
            .map(|(_, route)| route.map(ip))
            .unwrap_or_else(|| panic!("a route asked for {to}, which this test does not expect"))
    }

    fn test(&mut self, to: SocketAddrV4, within_ms: u64, timeout: &str) -> Result<(), Failure> {
        self.asked.push(format!("test {to} within {within_ms}"));
        let host = to.ip().to_string();
        let port = self
            .ports
            .iter()
            .find(|(known, _)| *known == host)
            .map(|(_, port)| *port)
            .unwrap_or_else(|| {
                panic!("a test connection to {to}, which this test does not expect")
            });
        match port {
            Port::Accepts(ms) => {
                self.clock += ms;
                Ok(())
            }
            Port::Refuses(ms) => {
                self.clock += ms;
                Err(Failure::refused(&host, to.port()))
            }
            Port::Silent => {
                self.clock += within_ms;
                Err(Failure::no_answer(&host, to.port(), timeout))
            }
        }
    }
}

fn ip(text: &str) -> Ipv4Addr {
    text.parse().expect("an IPv4 address")
}

fn lists(connect: &[&str], listen: &[&str]) -> SocketAllowList {
    let connect = connect
        .iter()
        .map(|entry| entry.parse().expect("a connect entry"))
        .collect();
    let listen = listen
        .iter()
        .map(|entry| match entry.parse::<i64>() {
            Ok(port) => ListenEntry::every_interface(port).expect("a port"),
            Err(_) => entry.parse().expect("a listen entry"),
        })
        .collect();
    SocketAllowList::new(connect, listen)
}

/// A client at `host` and `port` whose attempts fail, as the block of §9's example does, with a
/// `Timeout` of 3 s and a `KeepAlive` of 30 s.
fn client(host: &str, port: u16) -> Block {
    Block {
        kind: BlockKind::TcpClient,
        target: Some((host.to_string(), port)),
        remote: None,
        answers: false,
        state: Some(LinkState::Failed),
        detail: format!("{host}:{port}, attempt 37, next in 4 s"),
        last_error: Failure::refused(host, port).text().to_string(),
        timeout_ms: 3_000,
        timeout: "T#3s".to_string(),
        keep_alive: Some("T#30s".to_string()),
        open: None,
        counts: Counts {
            failures: 37,
            ..Counts::default()
        },
    }
}

/// A server on `local_host` and `port` that waits for a client.
fn server(local_host: &str, port: u16) -> Block {
    Block {
        kind: BlockKind::TcpServer,
        state: Some(LinkState::Connecting),
        detail: String::new(),
        last_error: String::new(),
        counts: Counts::default(),
        ..client(local_host, port)
    }
}

/// The steps as `ctl diagnose` lists them: name, outcome, milliseconds and result.
fn steps(report: &Report) -> Vec<(&'static str, bool, u64, String)> {
    report
        .steps
        .iter()
        .map(|step| (step.kind.name(), step.ok, step.ms, step.result.clone()))
        .collect()
}

fn step(name: &'static str, ok: bool, ms: u64, result: &str) -> (&'static str, bool, u64, String) {
    (name, ok, ms, result.to_string())
}

const FAILING: &str = "Failed · 10.0.1.7:102, attempt 37, next in 4 s; connection refused by \
                       10.0.1.7:102 (S7 communication); 0 connections, 37 failures, 0 B in, 0 B out";

/// §8 item 4's own example: nothing listens on the port. Catches the refusal blamed on another
/// step, and a cause other than the item's sentence.
#[test]
fn a_refusal_is_named_at_the_port_step() {
    let mut network = Network::default()
        .route("10.0.1.7", "10.0.1.2")
        .port("10.0.1.7", Port::Refuses(1));
    let report = diagnose(
        &client("10.0.1.7", 102),
        &lists(&["10.0.1.0/24:102"], &[]),
        &mut network,
    );
    assert_eq!(
        steps(&report),
        vec![
            step("list", true, 0, "allowed by \"10.0.1.0/24:102\""),
            step("route", true, 0, "10.0.1.7 from 10.0.1.2"),
            step(
                "port",
                false,
                1,
                "connection refused by 10.0.1.7:102 (S7 communication)"
            ),
            step("connection", false, 0, FAILING),
        ]
    );
    assert_eq!(
        report.cause,
        "Nothing listens on port 102 (S7 communication) of 10.0.1.7: the host refused the test \
         connection in 1 ms."
    );
    assert!(!report.ok());
}

/// A host that does not answer within `Timeout`. Catches a test connection that waits longer than
/// the block's attempt would, and a missing answer worded as a refusal.
#[test]
fn a_missing_answer_is_named_at_the_port_step() {
    let mut network = Network::default()
        .route("10.0.1.7", "10.0.1.2")
        .port("10.0.1.7", Port::Silent);
    let report = diagnose(
        &client("10.0.1.7", 4001),
        &lists(&["10.0.1.7:4001"], &[]),
        &mut network,
    );
    assert_eq!(
        report.steps[2],
        Step {
            kind: StepKind::Port,
            result: "no answer from 10.0.1.7:4001 within T#3s".into(),
            ok: false,
            ms: 3_000,
        }
    );
    assert_eq!(
        report.cause,
        "10.0.1.7 did not answer on port 4001 within T#3s: the host is off, its address is wrong, \
         or a firewall drops the connection."
    );
    assert_eq!(
        network.asked,
        vec!["route 10.0.1.7", "test 10.0.1.7:4001 within 3000"]
    );
}

/// §8 item 4: steps 3 and 4 run only for an address the list allows. Catches a route or a test
/// connection to an address the block could not reach, and a missing entry not named.
#[test]
fn a_missing_entry_is_named_at_the_list_step_and_nothing_is_tested() {
    let mut network = Network::default();
    let report = diagnose(
        &client("10.0.1.7", 4001),
        &lists(&["10.0.1.0/24:102"], &[]),
        &mut network,
    );
    assert_eq!(
        steps(&report)[0],
        step(
            "list",
            false,
            0,
            "not allowed: 10.0.1.7:4001 is not in [runtime.sockets] connect"
        )
    );
    assert_eq!(report.steps.len(), 2, "{report:?}");
    assert_eq!(
        report.cause,
        "[runtime.sockets] connect does not allow 10.0.1.7:4001; add \"10.0.1.7:4001\" to it."
    );
    assert!(network.asked.is_empty(), "{:?}", network.asked);
}

/// §3 item 2: an attempt resolves no name that no entry can allow, nor does its diagnosis.
/// Catches a query to the name servers for such a name.
#[test]
fn a_name_that_no_entry_can_allow_is_not_resolved() {
    let mut network = Network::default();
    let report = diagnose(
        &client("scale.plant.local", 4001),
        &lists(&["10.0.1.0/24:102"], &[]),
        &mut network,
    );
    assert_eq!(
        steps(&report)[0],
        step(
            "list",
            false,
            0,
            "not allowed: scale.plant.local:4001 is not in [runtime.sockets] connect"
        )
    );
    assert_eq!(
        report.cause,
        "[runtime.sockets] connect does not allow scale.plant.local:4001; add \
         \"scale.plant.local:4001\" to it."
    );
    assert!(network.asked.is_empty(), "{:?}", network.asked);
}

/// §8 item 4: the addresses a name resolves to are tested in order until one accepts, as the
/// attempt tries them. Catches the first refusal taken as the step's outcome, and an address
/// tested after one accepted.
#[test]
fn a_name_with_two_addresses_is_tested_in_order_until_one_accepts() {
    let mut network = Network::default()
        .resolves("scale.plant.local", &["10.0.1.7", "10.0.1.8"], 3)
        .route("10.0.1.7", "10.0.1.2")
        .route("10.0.1.8", "10.0.1.2")
        .port("10.0.1.7", Port::Refuses(1))
        .port("10.0.1.8", Port::Accepts(2));
    let block = Block {
        detail: "scale.plant.local:4001, attempt 37, next in 4 s".into(),
        ..client("scale.plant.local", 4001)
    };
    let report = diagnose(&block, &lists(&["10.0.1.0/24:4001"], &[]), &mut network);
    assert_eq!(
        steps(&report),
        vec![
            step(
                "name",
                true,
                3,
                "scale.plant.local resolves to 10.0.1.7, 10.0.1.8"
            ),
            step(
                "list",
                true,
                0,
                "10.0.1.7 allowed by \"10.0.1.0/24:4001\"; 10.0.1.8 allowed by \
                 \"10.0.1.0/24:4001\""
            ),
            step(
                "route",
                true,
                0,
                "10.0.1.7 from 10.0.1.2; 10.0.1.8 from 10.0.1.2"
            ),
            step(
                "port",
                true,
                3,
                "connection refused by 10.0.1.7:4001; 10.0.1.8:4001 accepted the test connection"
            ),
            step(
                "connection",
                false,
                0,
                "Failed · scale.plant.local:4001, attempt 37, next in 4 s; connection refused by \
                 scale.plant.local:4001; 0 connections, 37 failures, 0 B in, 0 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The port accepts a test connection, but the block's own connection is not open: \
         connection refused by scale.plant.local:4001."
    );
    assert_eq!(
        network.asked,
        vec![
            "resolve scale.plant.local:4001 within 3000",
            "route 10.0.1.7",
            "route 10.0.1.8",
            "test 10.0.1.7:4001 within 2997",
            "test 10.0.1.8:4001 within 2996",
        ]
    );
}

/// §8 item 4: once `Timeout` has passed, the addresses after the one tested stay untested, as an
/// attempt ends there (§4 item 1). Catches a next address tested without time left, whose outcome
/// no attempt would see: here the first address refuses only as the time runs out.
#[test]
fn an_address_tested_until_timeout_passed_leaves_the_next_untested() {
    let mut network = Network::default()
        .resolves("scale.plant.local", &["10.0.1.7", "10.0.1.8"], 3)
        .route("10.0.1.7", "10.0.1.2")
        .route("10.0.1.8", "10.0.1.2")
        .port("10.0.1.7", Port::Refuses(2_997))
        .port("10.0.1.8", Port::Accepts(2));
    let report = diagnose(
        &client("scale.plant.local", 4001),
        &lists(&["10.0.1.0/24:4001"], &[]),
        &mut network,
    );
    assert_eq!(
        steps(&report)[3],
        step("port", false, 2_997, "connection refused by 10.0.1.7:4001")
    );
    assert_eq!(
        report.cause,
        "Nothing listens on port 4001 of 10.0.1.7: the host refused the test connection in \
         2997 ms."
    );
    assert_eq!(
        network.asked,
        vec![
            "resolve scale.plant.local:4001 within 3000",
            "route 10.0.1.7",
            "route 10.0.1.8",
            "test 10.0.1.7:4001 within 2997",
        ]
    );
}

/// §4 item 1: an attempt ends within `Timeout`, a name's resolution included, and so do steps 1
/// to 4. Catches each step given the whole `Timeout` of its own.
#[test]
fn steps_one_to_four_end_within_timeout_together() {
    let mut network = Network::default()
        .resolves("scale.plant.local", &["10.0.1.7"], 2_500)
        .route("10.0.1.7", "10.0.1.2")
        .port("10.0.1.7", Port::Silent);
    let report = diagnose(
        &client("scale.plant.local", 4001),
        &lists(&["10.0.1.0/24:4001"], &[]),
        &mut network,
    );
    assert_eq!(
        network.asked.last().map(String::as_str),
        Some("test 10.0.1.7:4001 within 500")
    );
    assert_eq!(
        (report.steps[0].ms, report.steps[3].ms),
        (2_500, 500),
        "{report:?}"
    );
}

/// §8 item 4: a name that does not resolve, or whose name servers do not answer within `Timeout`.
/// Catches the name servers' reason dropped, a list step for addresses never found, and a route
/// or a test without an address.
#[test]
fn a_name_that_does_not_resolve_is_named_at_the_name_step() {
    let named = lists(&["plc7.plant.local:48898", "10.0.1.0/24:102"], &[]);
    let mut network = Network::default();
    network.names.push((
        "plc7.plant.local",
        Resolution::Failed("Name or service not known".into()),
        4,
    ));
    let report = diagnose(&client("plc7.plant.local", 48898), &named, &mut network);
    assert_eq!(
        steps(&report)[..2],
        [
            step(
                "name",
                false,
                4,
                "cannot resolve plc7.plant.local: Name or service not known"
            ),
            step("list", true, 0, "allowed by \"plc7.plant.local:48898\""),
        ]
    );
    assert_eq!(report.steps[2].kind, StepKind::Connection);
    assert_eq!(
        report.cause,
        "plc7.plant.local does not resolve: Name or service not known."
    );
    // At port 102 only the network entry names the port: with no address, no list step.
    let report = diagnose(&client("plc7.plant.local", 102), &named, &mut network);
    let kinds: Vec<_> = report.steps.iter().map(|step| step.kind).collect();
    assert_eq!(kinds, vec![StepKind::Name, StepKind::Connection]);
    let mut silent = Network::default().resolves("plc7.plant.local", &["10.0.1.7"], 5_000);
    let report = diagnose(&client("plc7.plant.local", 48898), &named, &mut silent);
    assert_eq!(
        steps(&report)[0],
        step(
            "name",
            false,
            3_000,
            "cannot resolve plc7.plant.local within T#3s"
        )
    );
    assert_eq!(
        report.cause,
        "The name servers did not answer for plc7.plant.local within T#3s."
    );
    let mut ipv6 = Network::default().resolves("plc7.plant.local", &[], 2);
    let report = diagnose(&client("plc7.plant.local", 48898), &named, &mut ipv6);
    assert_eq!(
        report.cause,
        "plc7.plant.local does not resolve: no IPv4 address."
    );
}

/// §8 item 4: no network of the computer reaches the host. Catches a test connection without a
/// route, and the operating system's code dropped.
#[test]
fn no_route_is_named_at_the_route_step() {
    let mut network = Network::default();
    network.routes.push(("10.0.1.7", Err(Some(101))));
    let report = diagnose(
        &client("10.0.1.7", 102),
        &lists(&["10.0.1.0/24:102"], &[]),
        &mut network,
    );
    assert_eq!(
        steps(&report)[1],
        step(
            "route",
            false,
            0,
            "no network of this computer reaches 10.0.1.7 (os error 101)"
        )
    );
    assert_eq!(report.steps[2].kind, StepKind::Connection);
    assert_eq!(
        report.cause,
        "No network of this computer reaches 10.0.1.7: check its cable or Wi-Fi, its address and \
         network mask, and its gateway."
    );
}

/// §3 item 1 and §7: the broadcast address of a network entry, and `0.0.0.0`. Catches either
/// taken as a missing entry, whose entry to add would not allow it.
#[test]
fn an_address_no_entry_can_allow_says_why() {
    let allow = lists(&["10.0.1.0/24:102"], &[]);
    let report = diagnose(&client("10.0.1.255", 102), &allow, &mut Network::default());
    assert_eq!(
        report.steps[0].result,
        "not allowed: 10.0.1.255 is a broadcast address; name it in [runtime.sockets] connect"
    );
    assert_eq!(
        report.cause,
        "10.0.1.255 is a broadcast address; name it in [runtime.sockets] connect."
    );
    let report = diagnose(&client("0.0.0.0", 102), &allow, &mut Network::default());
    assert_eq!(report.cause, "0.0.0.0 is no address to reach.");
}

/// §8 item 4 step 2: of the addresses a name resolves to, only those an entry allows are routed
/// and tested, each given with its entry or `in no entry`; when the list allows none, the §7
/// refusal follows them and the cause names the entry to add. Catches an address that no entry
/// allows tested all the same, and a name none of whose addresses is allowed taken as allowed.
#[test]
fn a_names_addresses_that_no_entry_allows_are_not_tested() {
    let allow = lists(&["10.0.1.0/24:4001"], &[]);
    let mut network = Network::default()
        .resolves("scale.plant.local", &["10.0.2.9", "10.0.1.7"], 3)
        .route("10.0.1.7", "10.0.1.2")
        .port("10.0.1.7", Port::Accepts(1));
    let report = diagnose(&client("scale.plant.local", 4001), &allow, &mut network);
    assert_eq!(
        steps(&report)[1..4],
        [
            step(
                "list",
                true,
                0,
                "10.0.2.9 in no entry; 10.0.1.7 allowed by \"10.0.1.0/24:4001\""
            ),
            step("route", true, 0, "10.0.1.7 from 10.0.1.2"),
            step(
                "port",
                true,
                1,
                "10.0.1.7:4001 accepted the test connection"
            ),
        ]
    );
    assert_eq!(
        network.asked,
        vec![
            "resolve scale.plant.local:4001 within 3000",
            "route 10.0.1.7",
            "test 10.0.1.7:4001 within 2997",
        ]
    );

    let mut network = Network::default().resolves("scale.plant.local", &["10.0.2.9"], 3);
    let report = diagnose(&client("scale.plant.local", 4001), &allow, &mut network);
    assert_eq!(
        steps(&report)[1],
        step(
            "list",
            false,
            0,
            "10.0.2.9 in no entry; not allowed: scale.plant.local:4001 is not in [runtime.sockets] \
             connect"
        )
    );
    assert_eq!(
        report.cause,
        "[runtime.sockets] connect does not allow scale.plant.local:4001; add \
         \"scale.plant.local:4001\" to it."
    );
    assert_eq!(
        network.asked,
        vec!["resolve scale.plant.local:4001 within 3000"]
    );
}

/// §8 item 4: while the block's own connection is open, no test connection is made, and step 5
/// gives the connection. Catches a test connection that a device serving one connection at a time
/// could answer by dropping the block's, and a working link reported as failed.
#[test]
fn an_open_connection_is_not_tested_and_the_link_works() {
    let mut network = Network::default().route("10.0.1.7", "10.0.1.2");
    let block = Block {
        state: Some(LinkState::Connected),
        detail: "10.0.1.7:102, open 2 min 5 s, 512 B in, 64 B out".into(),
        last_error: String::new(),
        open: Some((SocketAddrV4::new(ip("10.0.1.7"), 102), SINCE_US)),
        counts: Counts {
            connections: 1,
            failures: 0,
            bytes_in: 512,
            bytes_out: 64,
            last_in_us: Some(SINCE_US + 125_000_000),
            last_out_us: Some(SINCE_US + 124_500_000),
            dropped: 0,
        },
        ..client("10.0.1.7", 102)
    };
    let report = diagnose(&block, &lists(&["10.0.1.0/24:102"], &[]), &mut network);
    assert_eq!(
        steps(&report)[2..],
        [
            step(
                "port",
                true,
                0,
                "not tested: the block's connection to 10.0.1.7:102 (S7 communication) is open"
            ),
            step(
                "connection",
                true,
                0,
                "open since 2026-12-13T10:15:42.123456Z to 10.0.1.7:102 (S7 communication), last \
                 in 2026-12-13T10:17:47.123456Z, last out 2026-12-13T10:17:46.623456Z, keep-alive \
                 T#30s; 1 connection, 0 failures, 512 B in, 64 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The link works: its connection to 10.0.1.7:102 (S7 communication) is open."
    );
    assert!(report.ok());
    assert_eq!(network.asked, vec!["route 10.0.1.7"]);
}

/// §8 item 4: a block switched off shows no address and has step 5 alone; a stopped program's
/// block is tested at the address it last had. Catches a switched-off block tested, and a stopped
/// one reported as working.
#[test]
fn a_switched_off_or_stopped_block_fails_at_the_connection_step() {
    let mut network = Network::default();
    let off = Block {
        target: None,
        state: Some(LinkState::Disabled),
        detail: String::new(),
        last_error: String::new(),
        keep_alive: None,
        counts: Counts::default(),
        ..client("10.0.1.7", 102)
    };
    let report = diagnose(&off, &lists(&["10.0.1.0/24:102"], &[]), &mut network);
    assert_eq!(
        steps(&report),
        vec![step(
            "connection",
            false,
            0,
            "Disabled; 0 connections, 0 failures, 0 B in, 0 B out"
        )]
    );
    assert_eq!(report.cause, "The block is switched off.");
    assert!(network.asked.is_empty(), "{:?}", network.asked);

    let mut network = Network::default()
        .route("10.0.1.7", "10.0.1.2")
        .port("10.0.1.7", Port::Accepts(1));
    let stopped = Block {
        state: None,
        ..client("10.0.1.7", 102)
    };
    let report = diagnose(&stopped, &lists(&["10.0.1.0/24:102"], &[]), &mut network);
    assert_eq!(
        report.steps.last().map(|step| step.result.as_str()),
        Some(
            "the program stopped; connection refused by 10.0.1.7:102 (S7 communication); 0 \
             connections, 37 failures, 0 B in, 0 B out"
        )
    );
    assert_eq!(report.cause, "The program is stopped.");
}

/// §8 item 4: a server's steps give its entry, its port and its client, and test nothing on the
/// network. Catches a server's port probed, which would take it from the block.
#[test]
fn a_servers_steps_give_its_entry_its_port_and_its_client() {
    let allow = lists(&[], &["2000", "192.168.10.5:2222"]);
    let mut network = Network::default();
    let serving = Block {
        state: Some(LinkState::Connected),
        open: Some((SocketAddrV4::new(ip("10.0.0.9"), 50100), SINCE_US)),
        counts: Counts {
            connections: 1,
            ..Counts::default()
        },
        ..server("", 2000)
    };
    let report = diagnose(&serving, &allow, &mut network);
    assert_eq!(
        steps(&report),
        vec![
            step("list", true, 0, "allowed by 2000"),
            step("port", true, 0, "listening on port 2000 of every interface"),
            step(
                "connection",
                true,
                0,
                "open since 2026-12-13T10:15:42.123456Z to 10.0.0.9:50100, keep-alive T#30s; 1 \
                 connection, 0 failures, 0 B in, 0 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The server listens on port 2000; it serves 10.0.0.9:50100."
    );
    let report = diagnose(&server("192.168.10.5", 2222), &allow, &mut network);
    assert_eq!(
        steps(&report),
        vec![
            step("list", true, 0, "allowed by \"192.168.10.5:2222\""),
            step(
                "port",
                true,
                0,
                "listening on port 2222 (EtherNet/IP I/O) of 192.168.10.5"
            ),
            step(
                "connection",
                true,
                0,
                "waiting for a client; 0 connections, 0 failures, 0 B in, 0 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The server listens on port 2222 (EtherNet/IP I/O); no client is connected."
    );
    assert!(network.asked.is_empty(), "{:?}", network.asked);
}

/// §8 item 4: a server that `listen` does not allow, or whose port another socket holds. Catches
/// the entry to add left out, and a port step after a refusal.
#[test]
fn a_server_that_cannot_listen_says_why() {
    let allow = lists(&[], &["2000"]);
    let refused = Block {
        state: Some(LinkState::Failed),
        last_error: Failure::not_in_listen("", 2001).text().into(),
        ..server("", 2001)
    };
    let report = diagnose(&refused, &allow, &mut Network::default());
    assert_eq!(
        steps(&report)[0],
        step(
            "list",
            false,
            0,
            "not allowed: port 2001 is not in [runtime.sockets] listen"
        )
    );
    assert_eq!(report.steps[1].kind, StepKind::Connection);
    assert_eq!(
        report.cause,
        "[runtime.sockets] listen does not allow port 2001; add 2001 to it."
    );
    let report = diagnose(&server("0.0.0.0", 2000), &allow, &mut Network::default());
    assert_eq!(
        report.cause,
        "Not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost empty for \
         every interface."
    );
    let held = Block {
        state: Some(LinkState::Failed),
        last_error: Failure::port_in_use(2000).text().into(),
        ..server("", 2000)
    };
    let report = diagnose(&held, &allow, &mut Network::default());
    assert_eq!(
        steps(&report)[1],
        step("port", false, 0, "port 2000 is in use")
    );
    assert_eq!(
        report.cause,
        "The block cannot listen on port 2000: port 2000 is in use."
    );
}

/// §8 item 5: the build's warning for a client's `Host` and `Port` written as literals is the cause
/// that the list step gives (item 4), and there is none for an address an entry allows or a name
/// that only resolving could tell. Catches a warning about an allowed address, a name refused at
/// build time while an address entry names its port, and an entry advised that `runtime.toml`
/// would refuse.
#[test]
fn a_literal_client_address_is_warned_as_the_list_step_words_it() {
    // §3's example lists, with a network entry for port 4001.
    let allow = lists(
        &[
            "10.0.0.5:44818",
            "10.0.1.0/24:4001",
            "plc7.plant.local:48898",
            "10.0.1.255:2222",
        ],
        &[],
    );
    assert_eq!(connect_warning(&allow, "10.0.0.5", 44818), None);
    assert_eq!(connect_warning(&allow, "10.0.1.9", 4001), None);
    assert_eq!(connect_warning(&allow, "PLC7.Plant.Local.", 48898), None);
    assert_eq!(
        connect_warning(&allow, "scale.plant.local", 4001),
        None,
        "an address entry names port 4001, so only resolving the name could tell"
    );
    assert_eq!(
        connect_warning(&allow, "10.0.0.7", 4001).as_deref(),
        Some(
            "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" to it."
        )
    );
    assert_eq!(
        connect_warning(&allow, "scale.plant.local", 4002).as_deref(),
        Some(
            "[runtime.sockets] connect does not allow scale.plant.local:4002; add \
             \"scale.plant.local:4002\" to it."
        )
    );
    assert_eq!(
        connect_warning(&allow, "10.0.1.255", 4001).as_deref(),
        Some("10.0.1.255 is a broadcast address; name it in [runtime.sockets] connect.")
    );
    assert_eq!(
        connect_warning(&allow, "0.0.0.0", 4001).as_deref(),
        Some("0.0.0.0 is no address to reach.")
    );
    assert_eq!(
        connect_warning(&allow, "10.0.0.256", 4001).as_deref(),
        Some(
            "10.0.0.256 is no IPv4 address or host name, so no entry of [runtime.sockets] connect \
             can allow it; correct the block's Host."
        )
    );
}

/// §8 item 5: the build's warning for a server's `LocalHost` and `Port` written as literals is the
/// cause that the list step gives (item 4). Catches a warning about a port that a port entry
/// allows on every interface, and an empty `LocalHost` taken for an address.
#[test]
fn a_literal_server_address_is_warned_as_the_list_step_words_it() {
    let allow = lists(&[], &["2000", "192.168.10.5:2010"]);
    assert_eq!(listen_warning(&allow, "", 2000), None);
    assert_eq!(listen_warning(&allow, "192.168.10.5", 2000), None);
    assert_eq!(listen_warning(&allow, "192.168.10.5", 2010), None);
    assert_eq!(
        listen_warning(&allow, "", 2010).as_deref(),
        Some("[runtime.sockets] listen does not allow port 2010; add 2010 to it.")
    );
    assert_eq!(
        listen_warning(&allow, "192.168.10.6", 2010).as_deref(),
        Some(
            "[runtime.sockets] listen does not allow 192.168.10.6:2010; add \
             \"192.168.10.6:2010\" to it."
        )
    );
    assert_eq!(
        listen_warning(&allow, "0.0.0.0", 2000).as_deref(),
        Some(
            "Not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost empty \
             for every interface."
        )
    );
}

#[path = "udp_tests.rs"]
mod udp;
