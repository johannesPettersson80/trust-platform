//! The computers source (specification 11, "Computers"): the SSH identification probe, against
//! servers on the loopback; the `_ssh._tcp.local.` announcements; the targets; and the finds. The
//! USB networks of boards, read from a fake `/sys` that a test builds in a folder of its own, are
//! in `computer_usb_tests.rs`. Each expected value is a literal worked out from the
//! specification; none is read back from the code under test. No test connects to an address
//! outside the loopback, browses mDNS, or reads this computer's network interfaces.

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::{mpsc, Arc};
use std::thread;

use smol_str::SmolStr;

use super::*;
use crate::discovery::DiscoveryState;
use crate::search::merge::Devices;
use crate::search::runner::SourcePlan;
use crate::search::{
    FoundDevice, RuntimeFacts, RuntimeIdentity, SearchHost, SearchOrigin, SearchRegistry,
    SearchRequest, SearchState, SearchStatus, SourceProgress, SourceState,
};

/// The identification line of the `OpenSSH` that Debian 13 ships, which specification 11 quotes.
const OPENSSH: &str = "SSH-2.0-OpenSSH_10.0p2 Debian-5";

pub(super) fn ip(text: &str) -> Ipv4Addr {
    text.parse().expect("an IPv4 address")
}

/// Waits until the search `search_id` of `registry` ends, and answers its status.
fn wait_for_end(registry: &SearchRegistry, search_id: &str) -> SearchStatus {
    let give_up = Instant::now() + Duration::from_secs(20);
    loop {
        let status = registry.status(search_id, None).expect("kept search");
        if status.state != SearchState::Running {
            return status;
        }
        assert!(Instant::now() < give_up, "the search ends");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Runs `source` as the one source of a search on this computer, and answers the status once the
/// search ends.
pub(super) fn run_source(source: impl FnOnce(&SourceSink) + Send + 'static) -> SearchStatus {
    let registry = SearchRegistry::new();
    let plans = vec![(SourceId::Computer, SourcePlan::Run(Box::new(source)))];
    let search_id = registry
        .start_plans(SearchOrigin::ThisHost, Duration::from_secs(30), plans)
        .expect("start");
    wait_for_end(&registry, &search_id)
}

/// A request that names only the Computers source.
fn computer_request() -> SearchRequest {
    SearchRequest::from_params(Some(json!({ "only": ["computer"] }))).expect("request")
}

// ---- the source in a search ----

#[test]
fn computer_source_is_skipped_inside_a_runtime() {
    // Specification 11, "Sources": Computers runs only at origin `this_host`, because truST is
    // installed from the tools' computer; at origin `runtime` it is skipped with its reason in
    // words, which names the tools' own computer and the installation over SSH, and no device is
    // found. Catches a source that runs inside a runtime, and a reason that is a token or says
    // nothing of why.
    let facts = RuntimeFacts {
        project_root: None,
        discovery: Arc::new(DiscoveryState::new()),
        discovery_enabled: true,
        discovery_interfaces: Vec::new(),
        runtime_id: SmolStr::new("test-runtime-id"),
        owned_adapters: Vec::new(),
        mesh: None,
    };
    let registry = SearchRegistry::new();
    let search_id = registry
        .start(computer_request(), SearchHost::Runtime(facts))
        .expect("start");
    let status = wait_for_end(&registry, &search_id);
    assert_eq!(
        status.sources,
        vec![SourceProgress {
            id: SourceId::Computer,
            state: SourceState::Skipped,
            count: None,
            reason: Some(
                "Computers are searched from the tools' own computer, which installs truST over SSH."
                    .to_owned()
            ),
            warnings: Vec::new(),
        }]
    );
    assert_eq!(status.devices, Vec::<FoundDevice>::new());

    // On the tools' own computer the same request runs the source. The plan is not run here: the
    // source would browse mDNS.
    let valid = computer_request()
        .validate(SearchOrigin::ThisHost)
        .expect("a valid request");
    let mut plans = crate::search::sources::plan(&valid, &SearchHost::ThisHost);
    assert_eq!(plans.len(), 1);
    assert!(matches!(
        plans.remove(0),
        (SourceId::Computer, SourcePlan::Run(_))
    ));
}

/// The context of a request that names `hosts` and `cidr` as its targets.
fn context(hosts: &[&str], cidr: Option<&str>) -> SourceContext {
    SourceContext {
        hosts: hosts.iter().map(|host| (*host).to_owned()).collect(),
        cidr: cidr.map(str::to_owned),
        ethercat_adapters: vec![None],
        modbus_unit_ids: vec![1],
        ads_ports: Vec::new(),
        runtime: None,
    }
}

#[test]
fn targets_are_the_hosts_and_the_subnet_only() {
    // Specification 11, "Computers": the probe asks the hosts and the subnet of `targets` (a
    // subnet of at most /24, expanded as the Modbus TCP source expands it: a /30 keeps its two
    // host addresses and loses the network and broadcast address), and nothing else; a plant
    // network is probed only when the user names it. A host waits as long as a known address of
    // the other sources (1,000 ms), a subnet host as long as theirs (150 ms). Catches a default
    // scan of this computer's own subnets, a subnet that keeps its network address, and the port
    // that a host named being dropped.
    let (asks, warnings) = target_asks(&context(
        &["10.0.0.9:2222", "plc.example"],
        Some("192.168.7.0/30"),
    ));
    let host = |authority: &str, millis: u64| Ask::Host {
        authority: authority.to_owned(),
        connect: Duration::from_millis(millis),
    };
    assert_eq!(
        asks,
        vec![
            host("10.0.0.9:2222", 1_000),
            host("plc.example", 1_000),
            host("192.168.7.1", 150),
            host("192.168.7.2", 150),
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());

    let (asks, warnings) = target_asks(&context(&[], None));
    assert_eq!(asks, Vec::<Ask>::new(), "no target, no probe");
    assert_eq!(warnings, Vec::<String>::new());
}

// ---- the finds ----

#[test]
fn computer_find_carries_its_ssh_params() {
    // Specification 11, "Computers": a computer's identity has `kind` `computer`, `name`,
    // `address`, `ssh` (the identification line, when it was read) and `via`; its `params` are
    // `{"ssh": "<address>:<port>"}`; a find whose line was read is `confirmed`. Catches the
    // address missing from the params, the port dropped, the identification line altered, and a
    // `via` that does not say the host was probed.
    let socket = SocketAddr::new(IpAddr::V4(ip("192.168.1.50")), 22);
    let find =
        Computer::probed("192.168.1.50", socket).find(Some(OPENSSH.to_owned()), 1_700_000_000_000);
    assert_eq!(
        serde_json::to_value(&find).expect("the find as JSON"),
        json!({
            "protocol": "computer",
            "source": "ssh_identification",
            "confidence": "confirmed",
            "simulated": false,
            "identity": {
                "kind": "computer",
                "name": "192.168.1.50",
                "address": "192.168.1.50",
                "ssh": "SSH-2.0-OpenSSH_10.0p2 Debian-5",
                "via": "probe"
            },
            "params": { "ssh": "192.168.1.50:22" },
            "last_seen_ms": 1_700_000_000_000_u64
        })
    );

    // A host that names another port is asked, and reported, at that port.
    let named = SocketAddr::new(IpAddr::V4(ip("192.168.1.50")), 2222);
    let find = Computer::probed("192.168.1.50:2222", named).find(Some(OPENSSH.to_owned()), 5);
    assert_eq!(find.params, json!({ "ssh": "192.168.1.50:2222" }));
}

#[test]
fn mdns_ssh_announcement_becomes_a_computer_find() {
    // Specification 11, "Computers": every `_ssh._tcp.local.` service is a computer with the host
    // name and the addresses of its announcement, found through mDNS and not probed. The host name
    // `raspberrypi.local.` is `raspberrypi`; the lowest IPv4 address is where SSH is asked (here
    // 192.168.1.50, not the IPv6 one), the announced port is kept, and every announced address
    // names the same device. Catches a host name that keeps `.local.`, an IPv6 address chosen over
    // an IPv4 one, the announced port dropped, and a service without an address becoming a find.
    let announcement = SshAnnouncement {
        host: "raspberrypi.local.".to_owned(),
        addresses: vec![
            IpAddr::V6("fe80::1".parse().expect("an IPv6 address")),
            IpAddr::V4(ip("192.168.1.50")),
        ],
        port: 2222,
    };
    let find = announced(&announcement, 1_000).expect("a computer");
    assert_eq!(
        serde_json::to_value(&find).expect("the find as JSON"),
        json!({
            "protocol": "computer",
            "source": "mdns",
            "confidence": "likely",
            "simulated": false,
            "identity": {
                "kind": "computer",
                "name": "raspberrypi",
                "address": "192.168.1.50",
                "via": "mdns"
            },
            "params": { "ssh": "192.168.1.50:2222" },
            "last_seen_ms": 1_000
        })
    );
    assert_eq!(
        find.keys,
        vec![
            DeviceKey::Address("192.168.1.50".to_owned()),
            DeviceKey::Address("fe80::1".to_owned())
        ]
    );

    let without_address = SshAnnouncement {
        addresses: Vec::new(),
        ..announcement
    };
    assert_eq!(announced(&without_address, 1_000), None);
    assert_eq!(host_name("Pi5.LOCAL."), "Pi5");
    assert_eq!(host_name("plc.example.com."), "plc.example.com");
}

#[test]
fn a_link_local_address_is_never_where_ssh_is_asked() {
    // Specification 11, "Computers": an announced server is asked at its lowest IPv4 address, or
    // at its lowest IPv6 address that is not link-local; a link-local address (fe80::/10, RFC 4291
    // §2.5.6) reaches the computer only through the interface it belongs to, which an SSH target
    // does not name. A BeagleBone Black on a Raspberry Pi's USB network announced only
    // fe80::3610:5dff:fef9:8be (17 December 2026), and VS Code offered `[fe80::…]:22`, where no
    // connection can be made. Catches a link-local address chosen as the target, and one dropped
    // from the device's addresses.
    let announcement = SshAnnouncement {
        host: "BeagleBone.local.".to_owned(),
        addresses: vec![
            IpAddr::V6("fe80::3610:5dff:fef9:8be".parse().expect("an IPv6 address")),
            IpAddr::V6("2001:db8::5".parse().expect("an IPv6 address")),
        ],
        port: 22,
    };
    let find = announced(&announcement, 1_000).expect("a computer at its routable address");
    assert_eq!(find.params, json!({ "ssh": "[2001:db8::5]:22" }));
    assert_eq!(
        find.keys,
        vec![
            DeviceKey::Address("2001:db8::5".to_owned()),
            DeviceKey::Address("fe80::3610:5dff:fef9:8be".to_owned())
        ]
    );

    // Only link-local addresses: no computer to connect to. Such a board is found on its USB
    // network, or its address is typed.
    let link_local_only = SshAnnouncement {
        addresses: vec![IpAddr::V6(
            "fe80::3610:5dff:fef9:8be".parse().expect("an IPv6 address"),
        )],
        ..announcement
    };
    assert_eq!(announced(&link_local_only, 1_000), None);

    // IPv4's link-local addresses are routed without an interface: 169.254.10.20 is asked.
    let ipv4_link_local = SshAnnouncement {
        addresses: vec![IpAddr::V4(ip("169.254.10.20"))],
        ..link_local_only
    };
    let find = announced(&ipv4_link_local, 1_000).expect("a computer");
    assert_eq!(find.params, json!({ "ssh": "169.254.10.20:22" }));
}

#[test]
fn computer_find_merges_with_a_trust_runtime_at_the_same_address() {
    // Specification 11, "Computers" and "Devices": a computer and a truST runtime that the truST
    // runtimes source finds at the same address are one device, so a computer that already runs
    // truST is shown once, with its runtime, whichever source reports first. The runtime find is
    // keyed as that source keys it: its addresses and its runtime ID. Catches a computer listed
    // beside its runtime as a second device.
    let socket = SocketAddr::new(IpAddr::V4(ip("192.168.7.2")), 22);
    let computer = Computer::probed("192.168.7.2", socket).find(Some(OPENSSH.to_owned()), 1_000);
    let runtime = ProtocolFind::new(
        SourceId::TrustRuntime,
        "mdns",
        DiscoveryConfidence::Confirmed,
        Identity::TrustRuntime(RuntimeIdentity {
            name: "Cell".to_owned(),
            id: "rt-1".to_owned(),
            control: None,
            web: None,
            host_group: None,
            mesh_port: None,
            version: None,
            platform: None,
        }),
        json!({}),
        2_000,
    )
    .keyed(
        "rt-1".to_owned(),
        vec![
            DeviceKey::Address("192.168.7.2".to_owned()),
            DeviceKey::RuntimeId("rt-1".to_owned()),
        ],
    );
    for (first, second) in [(computer.clone(), runtime.clone()), (runtime, computer)] {
        let mut listed = Devices::default();
        listed.add(first);
        listed.add(second);
        let (devices, _) = listed.snapshot(None);
        assert_eq!(devices.len(), 1, "one device");
        assert_eq!(devices[0].id, "dev:ip:192.168.7.2");
        assert_eq!(devices[0].addresses, ["192.168.7.2"]);
        assert_eq!(devices[0].runtime_ids, ["rt-1"]);
        let mut protocols: Vec<SourceId> =
            devices[0].finds.iter().map(|find| find.protocol).collect();
        protocols.sort();
        assert_eq!(protocols, [SourceId::TrustRuntime, SourceId::Computer]);
    }
}

// ---- the probe ----

/// A server on the loopback that runs `serve` on the first connection it accepts.
fn serve_once<T: Send + 'static>(
    serve: impl FnOnce(TcpStream) -> T + Send + 'static,
) -> (SocketAddr, thread::JoinHandle<T>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("the server's address");
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        serve(stream)
    });
    (address, server)
}

/// How many bytes the client of `stream` sent before it closed the connection; the error kind
/// when it did not close within five seconds.
fn read_until_closed(stream: &mut TcpStream) -> Result<usize, std::io::ErrorKind> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a read timeout");
    let mut received = 0;
    let mut buffer = [0_u8; 64];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => return Ok(received),
            Ok(count) => received += count,
            Err(error) => return Err(error.kind()),
        }
    }
}

/// Asks the server at `address` as a host of the request's targets, in a search of its own.
fn ask_host(address: SocketAddr) -> SearchStatus {
    let asks = vec![Ask::Host {
        authority: address.to_string(),
        connect: Duration::from_millis(500),
    }];
    run_source(move |sink| ask_all(&asks, sink))
}

/// The one find of the one device of `status`.
fn only_find(status: &SearchStatus) -> &ProtocolFind {
    assert_eq!(status.devices.len(), 1, "one device: {:?}", status.devices);
    assert_eq!(status.devices[0].finds.len(), 1);
    &status.devices[0].finds[0]
}

#[test]
fn probe_reads_the_ssh_identification_and_sends_nothing() {
    // Specification 11, "Computers": the probe connects, reads the SSH identification line (RFC
    // 4253 §4.2), and closes; the source never signs in and sends nothing over the connection. The
    // server writes `SSH-2.0-OpenSSH_10.0p2 Debian-5` and then counts what the client sends before
    // it closes. Catches an identification that keeps its CR LF or is cut, a probe that answers
    // the server with an identification of its own (RFC 4253 asks a client to), and a connection
    // that is held open.
    let (address, server) = serve_once(|mut stream| {
        stream
            .write_all(format!("{OPENSSH}\r\n").as_bytes())
            .expect("write the identification");
        read_until_closed(&mut stream)
    });
    let status = ask_host(address);
    assert_eq!(
        server.join().expect("the server thread"),
        Ok(0),
        "the client sent nothing and closed"
    );
    let find = only_find(&status);
    assert_eq!(
        find.identity,
        Identity::Computer(ComputerIdentity {
            name: "127.0.0.1".to_owned(),
            address: "127.0.0.1".to_owned(),
            ssh: Some("SSH-2.0-OpenSSH_10.0p2 Debian-5".to_owned()),
            via: ComputerVia::Probe,
        })
    );
    assert_eq!(find.confidence, DiscoveryConfidence::Confirmed);
    assert_eq!(
        find.params,
        json!({ "ssh": format!("127.0.0.1:{}", address.port()) })
    );
}

#[test]
fn probe_skips_banner_lines_before_the_identification() {
    // RFC 4253 §4.2 lets a server send other lines before its identification, as a TCP wrapper
    // does, and a client skips them. The server sends two such lines, waits, and then sends
    // `SSH-2.0-dropbear_2022.83`. Catches a probe that takes the first line for the answer, and
    // one that gives up when the first complete line is no identification.
    let (address, server) = serve_once(|mut stream| {
        stream
            .write_all(b"This system is for authorized use only.\r\nAccess is logged.\r\n")
            .expect("write the banner");
        thread::sleep(Duration::from_millis(100));
        stream
            .write_all(b"SSH-2.0-dropbear_2022.83\r\n")
            .expect("write the identification");
        read_until_closed(&mut stream)
    });
    let status = ask_host(address);
    assert_eq!(server.join().expect("the server thread"), Ok(0));
    let Identity::Computer(computer) = &only_find(&status).identity else {
        panic!("a computer");
    };
    assert_eq!(computer.ssh.as_deref(), Some("SSH-2.0-dropbear_2022.83"));
}

#[test]
fn probe_of_a_server_that_is_not_ssh_finds_nothing() {
    // Specification 11, "Computers": a host that answers with no SSH identification is no
    // computer. A web server that answers an HTTP reply and closes gives no device and no warning.
    // Catches a host that is reported because its port is open.
    let (address, server) = serve_once(|mut stream| {
        stream
            .write_all(
                b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .expect("write the reply");
    });
    let status = ask_host(address);
    server.join().expect("the server thread");
    assert_eq!(status.devices, Vec::<FoundDevice>::new());
    assert_eq!(status.sources[0].count, Some(0));
    assert_eq!(status.sources[0].warnings, Vec::<String>::new());
}

/// Specification 25 §5.2, "Another device": what answers SSH at an address that the user typed is a
/// computer on which truST can be installed, and anything else is not. Catches the form for signing in
/// that opens for a web server, or for an address at which nobody listens.
#[test]
fn an_address_is_a_computer_when_it_answers_ssh() {
    let asked = |line: &'static [u8]| {
        let (address, server) = serve_once(move |mut stream| {
            stream.write_all(line).expect("write the answer");
        });
        let answer = ssh_identification(&address.to_string());
        server.join().expect("the server thread");
        (answer, address)
    };
    let (answer, gone) = asked(b"SSH-2.0-OpenSSH_10.0p2 Debian-5\r\n");
    assert_eq!(answer.as_deref(), Some("SSH-2.0-OpenSSH_10.0p2 Debian-5"));
    assert_eq!(asked(b"HTTP/1.1 400 Bad Request\r\n\r\n").0, None);
    // Its server has ended with the one connection that it served.
    assert_eq!(ssh_identification(&gone.to_string()), None);
}

#[test]
fn probe_gives_up_after_two_seconds() {
    // Specification 11, "Computers": the probe waits for the identification at most 2 seconds and
    // closes. The server accepts and stays silent: no find, and the source ends in less than 5 s
    // although the search may run for 30 s (the 3 s of margin over the 2 s wait keep a loaded
    // macOS or Windows runner from failing it); it did wait for the line (not under 1.5 s).
    // Catches a probe that waits for the whole search, and one that does not wait at all.
    let (release, released) = mpsc::channel::<()>();
    let (address, server) = serve_once(move |stream| {
        let _ = released.recv_timeout(Duration::from_secs(10));
        drop(stream);
    });
    let started = Instant::now();
    let status = ask_host(address);
    let elapsed = started.elapsed();
    release.send(()).expect("release the server");
    server.join().expect("the server thread");
    assert_eq!(status.devices, Vec::<FoundDevice>::new());
    assert!(
        elapsed >= Duration::from_millis(1_500) && elapsed < Duration::from_secs(5),
        "the probe took {elapsed:?}"
    );
}

/// The board of the USB network `usb0` of a `BeagleBone` Black whose SSH server is at `address`.
fn board_at(address: SocketAddr) -> Computer {
    Computer {
        name: "BeagleBone Black".to_owned(),
        address: address.ip(),
        other_addresses: Vec::new(),
        port: address.port(),
        via: ComputerVia::UsbNetwork,
        usb: Some(UsbNetwork {
            interface: "usb0".to_owned(),
            name: "BeagleBone Black".to_owned(),
            serial: Some("1234BBBK00A5".to_owned()),
            location: "001-2".to_owned(),
        }),
    }
}

#[test]
fn a_board_is_asked_and_is_a_computer_whether_or_not_its_server_answers() {
    // Specification 11, "Computers": the other end of a board's USB network is probed in every
    // search, and `ssh` is present "when it was read". A board whose SSH server answers carries its
    // identification and is `confirmed`; a board whose server answers with something else is still
    // the board that its USB network showed, `likely` and without `ssh`. Both are found by the USB
    // network, and the board is one device with its address and its USB serial number. Catches a
    // board that is dropped for its silent server, and an identification that is invented.
    let (address, server) = serve_once(|mut stream| {
        stream
            .write_all(b"SSH-2.0-dropbear_2022.83\r\n")
            .expect("write the identification");
        read_until_closed(&mut stream)
    });
    let board = board_at(address);
    let status = run_source(move |sink| ask_all(&[Ask::Board(board)], sink));
    assert_eq!(server.join().expect("the server thread"), Ok(0));
    let find = only_find(&status);
    assert_eq!(find.source, "usb_network");
    assert_eq!(find.confidence, DiscoveryConfidence::Confirmed);
    assert_eq!(
        find.identity,
        Identity::Computer(ComputerIdentity {
            name: "BeagleBone Black".to_owned(),
            address: "127.0.0.1".to_owned(),
            ssh: Some("SSH-2.0-dropbear_2022.83".to_owned()),
            via: ComputerVia::UsbNetwork,
        })
    );
    assert_eq!(status.devices[0].usb_serials, ["1234BBBK00A5"]);

    let (address, server) = serve_once(|mut stream| {
        stream
            .write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n")
            .expect("write the reply");
    });
    let board = board_at(address);
    let status = run_source(move |sink| ask_all(&[Ask::Board(board)], sink));
    server.join().expect("the server thread");
    let find = only_find(&status);
    assert_eq!(find.confidence, DiscoveryConfidence::Likely);
    assert_eq!(
        find.identity,
        Identity::Computer(ComputerIdentity {
            name: "BeagleBone Black".to_owned(),
            address: "127.0.0.1".to_owned(),
            ssh: None,
            via: ComputerVia::UsbNetwork,
        })
    );
}

#[test]
fn identification_rules_follow_rfc_4253() {
    // RFC 4253 §4.2: the identification is a line that starts `SSH-`, ends in CR LF, has at most
    // 255 bytes with them, and is printable US-ASCII; a line before it that does not start `SSH-`
    // is skipped. `SSH-2.0-`, 245 letters and CR LF are 255 bytes; one more letter is 256. A line
    // that is not complete is waited for while it can still fit: 254 bytes that end in CR may
    // still get their line feed (255 in all), and 255 bytes without a line feed cannot fit.
    // Catches a limit that is off by one, an identification without its CR, and a control
    // character in the line.
    let line = |letters: usize| format!("SSH-2.0-{}\r\n", "a".repeat(letters));
    let identified = |text: &str| Received::Identification(text.to_owned());
    assert_eq!(
        identification_in(format!("{OPENSSH}\r\n").as_bytes()),
        identified(OPENSSH)
    );
    assert_eq!(
        identification_in(b"Welcome\r\nSSH-2.0-x\r\n"),
        identified("SSH-2.0-x")
    );
    assert_eq!(
        identification_in(line(245).as_bytes()),
        identified(&format!("SSH-2.0-{}", "a".repeat(245)))
    );
    assert_eq!(identification_in(line(246).as_bytes()), Received::NotSsh);
    assert_eq!(identification_in(b"SSH-2.0-x\n"), Received::NotSsh, "no CR");
    assert_eq!(identification_in(b"SSH-2.0-\x01\r\n"), Received::NotSsh);
    assert_eq!(identification_in(b"SSH-2.0-Open"), Received::Waiting);
    assert_eq!(identification_in(b"SS"), Received::Waiting);
    let cr_pending = format!("SSH-2.0-{}\r", "a".repeat(245));
    assert_eq!(
        identification_in(cr_pending.as_bytes()),
        Received::Waiting,
        "254 bytes ending in CR still fit with their line feed"
    );
    let no_line_feed = format!("SSH-2.0-{}", "a".repeat(247));
    assert_eq!(
        identification_in(no_line_feed.as_bytes()),
        Received::NotSsh,
        "255 bytes without a line feed cannot fit"
    );
    assert_eq!(
        identification_in(b"HTTP/1.1 400 Bad Request\r\n\r\n"),
        Received::Waiting
    );
    assert_eq!(identification_in(b"ssh-2.0-x\r\n"), Received::Waiting);
}
