//! `SysSockGetHostByName` (specification 49 §14 item 4, D16, D17): the call answers at once with an
//! address that stands for the name, the connect or the send gives the block the name back, and the
//! runtime decides on it and resolves it.

use std::net::TcpListener;
use std::time::Duration;

use trust_runtime::value::Value;

use super::{entry, err, new_peer, Call, Plc, LOOPBACK};

/// Looks `name` up and gives the answer's code and the address, in host order; 0 without one.
fn look_up(plc: &mut Plc, name: &str) -> (u32, u32) {
    plc.set("msg", Value::String(name.into()));
    plc.set("ip", Value::UDInt(0));
    let code = plc.call(Call::HostByName).0;
    (code, plc.udint("ip"))
}

/// The address that stands for `name`, which must be one of 240.0.0.0/8.
fn address_of(plc: &mut Plc, name: &str) -> u32 {
    let (code, address) = look_up(plc, name);
    assert_eq!(code, err::OK, "{name}");
    assert_eq!(address >> 24, 240, "{name} has an address of 240.0.0.0/8");
    address
}

/// A non-blocking stream socket as handle `slot`, with the program's address set to `ip` and `port`.
fn stream_to(plc: &mut Plc, slot: i16, ip: u32, port: u16) {
    assert_eq!(plc.create(slot, 1), (err::OK, 0));
    plc.non_blocking(slot);
    plc.address(ip, port);
}

/// Catches a name that the layer cannot connect to, one that reaches the server although the list
/// names only a number, and a `SOCK_HOSTENT` whose members are not CODESYS's (items 4 and 11, D16,
/// D17): `connect` lists `localhost` at the server's port. The lookup of `localhost` answers `ERR_OK`,
/// the name, the family 2, the length 4 and two lists that end; the connect to the address it gives
/// answers `ERR_SOCK_WOULDBLOCK` and then `ERR_OK`, the server has the connection, the block's
/// `Host` is the name, and `SysSockGetPeerName` answers the address that the program connected to.
#[test]
fn a_program_resolves_a_name_and_connects_to_the_address() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[format!("localhost:{port}")], &[]);
    let address = address_of(&mut plc, "localhost");
    assert_eq!(plc.text("hostName"), "localhost");
    assert_eq!(plc.number("hostFamily"), 2, "SOCKET_AF_INET");
    assert_eq!(plc.number("hostLength"), 4, "four bytes");
    assert!(plc.bool("listsEnd"), "a NULL ends each list");

    stream_to(&mut plc, 0, address, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    let _peer = server.accept().expect("the client's connection");
    assert_eq!(plc.text("SysSocket.Tcp[1].Host"), "localhost");
    assert_eq!(plc.call(Call::GetPeerName).0, err::OK);
    assert_eq!(
        (plc.udint("fromIp"), plc.uint("fromPort")),
        (address, port),
        "the address that the program connected to"
    );
}

/// Catches a lookup whose address passes a list that has neither the name nor the address that it
/// resolves to (§3, D16): `connect` lists 127.0.0.2 at the server's port, and `localhost` is
/// 127.0.0.1. The connect answers `ERR_SECURITY_CHECKS_FAILED` (16#39), and the block's text names
/// the name.
#[test]
fn a_name_that_the_list_does_not_have_is_refused_by_its_name() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[format!("127.0.0.2:{port}")], &[]);
    let address = address_of(&mut plc, "localhost");
    stream_to(&mut plc, 0, address, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(
        plc.call_until_ready(Call::Connect).0,
        err::SECURITY_CHECKS_FAILED
    );
    assert_eq!(
        plc.text("SysSocket.Tcp[1].LastError"),
        format!("not allowed: localhost:{port} is not in [runtime.sockets] connect")
    );
}

/// Catches a program that waits for ever for a name no name server knows, since it expects the
/// lookup to say so as CODESYS's does (item 4, D16): `nothing.invalid`, which never resolves (RFC
/// 6761), is in the list; its connect answers `ERR_SOCK_HOSTNOTFOUND` (16#20B); the name's next
/// lookup answers that too, and the one after it `ERR_OK` with the same address, so that a program
/// which tries again reaches the network again. Another name's lookup in between answers `ERR_OK`.
#[test]
fn a_name_that_does_not_resolve_shows_at_the_connect_and_at_the_next_lookup() {
    let mut plc = Plc::new(&["nothing.invalid:2000".to_string()], &[]);
    let address = address_of(&mut plc, "nothing.invalid");
    stream_to(&mut plc, 0, address, 2000);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::HOSTNOTFOUND);
    assert_eq!(plc.call(Call::Close).0, err::OK);

    address_of(&mut plc, "localhost");
    assert_eq!(look_up(&mut plc, "nothing.invalid"), (err::HOSTNOTFOUND, 0));
    assert_eq!(address_of(&mut plc, "nothing.invalid"), address, "the same");
}

/// Catches a dotted address that is given a number standing for it, and a connect by it that the
/// list decides as a name (item 4): the lookup of `127.0.0.1` gives 127.0.0.1, and the connect
/// passes the list's address entry.
#[test]
fn an_address_of_four_numbers_gives_itself() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(look_up(&mut plc, "127.0.0.1"), (err::OK, LOOPBACK));
    stream_to(&mut plc, 0, LOOPBACK, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
}

/// Catches two names with one address, a name whose address changes while the layer keeps it, one
/// kept in place of a name looked up later, and a connect to an address that stands for nothing any
/// more, which would reach another host (item 4): sixteen names have sixteen addresses; the first
/// one looked up again has its address still; the seventeenth takes the place of the second, the one
/// looked up longest ago, whose address then answers `ERR_SOCK_HOSTNOTFOUND` (16#20B) at the first
/// connect, as 240.9.9.9 does, which the layer never gave. The first name still has its address.
#[test]
fn the_layer_keeps_the_sixteen_names_looked_up_last() {
    let mut plc = Plc::new(&[], &[]);
    let name = |number: usize| format!("host{number}.example");
    let addresses: Vec<u32> = (1..=16)
        .map(|number| address_of(&mut plc, &name(number)))
        .collect();
    let mut different = addresses.clone();
    different.sort_unstable();
    different.dedup();
    assert_eq!(different.len(), 16, "one address each: {addresses:X?}");

    assert_eq!(address_of(&mut plc, &name(1)), addresses[0], "the same one");
    let seventeenth = address_of(&mut plc, &name(17));
    assert!(!addresses.contains(&seventeenth), "an address of its own");
    stream_to(&mut plc, 0, addresses[1], 2000);
    assert_eq!(
        plc.call(Call::Connect).0,
        err::HOSTNOTFOUND,
        "host2 is gone"
    );
    plc.address(0xF009_0909, 2000);
    assert_eq!(plc.call(Call::Connect).0, err::HOSTNOTFOUND, "never given");
    assert_eq!(
        address_of(&mut plc, &name(1)),
        addresses[0],
        "host1 is kept"
    );
}

/// Catches two names with one address once the numbers begin again, which would connect a program to
/// another host than the one it named (item 4): `host1` has the first number; after the last one,
/// 240.255.255.255, the next name gets the second.
#[test]
fn a_kept_names_address_is_given_to_no_other_name() {
    let mut plc = Plc::new(&[], &[]);
    assert_eq!(address_of(&mut plc, "host1.example"), 0xF000_0001);
    plc.set("SysSocket.LastStandIn", Value::UDInt(16_777_214));
    assert_eq!(address_of(&mut plc, "host2.example"), 0xF0FF_FFFF);
    assert_eq!(address_of(&mut plc, "host3.example"), 0xF000_0002);
}

/// Catches a dotted address of 240.0.0.0/8 that a program looks up and that then hides the name the
/// same number stands for (item 4): `host1` has 240.0.0.1 and `localhost` 240.0.0.2; fourteen more
/// names fill the sixteen places, so that `240.0.0.2`, which answers its own number, takes the place
/// of `host1`, in front of `localhost`. A connect to 240.0.0.2 still reaches `localhost`.
#[test]
fn a_dotted_address_does_not_hide_the_name_it_stands_for() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[format!("localhost:{port}")], &[]);
    assert_eq!(address_of(&mut plc, "host1.example"), 0xF000_0001);
    assert_eq!(address_of(&mut plc, "localhost"), 0xF000_0002);
    for number in 3..=16 {
        address_of(&mut plc, &format!("host{number}.example"));
    }
    assert_eq!(look_up(&mut plc, "240.0.0.2"), (err::OK, 0xF000_0002));

    stream_to(&mut plc, 0, 0xF000_0002, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    assert_eq!(plc.text("SysSocket.Tcp[1].Host"), "localhost");
}

/// Catches a name whose failure is forgotten because it was looked up again while the connect was
/// still trying, so that a program waits for ever (item 4, D16): a connect to `nothing.invalid`
/// starts; sixteen other names take every place, and a new lookup of `nothing.invalid` gives it
/// another address. The connect ends with `ERR_SOCK_HOSTNOTFOUND` (16#20B), the name's next lookup
/// says so once, and the one after it answers `ERR_OK`.
#[test]
fn a_name_looked_up_again_while_it_connects_shows_that_it_does_not_resolve() {
    let mut plc = Plc::new(&["nothing.invalid:2000".to_string()], &[]);
    let first = address_of(&mut plc, "nothing.invalid");
    stream_to(&mut plc, 0, first, 2000);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    for number in 1..=16 {
        address_of(&mut plc, &format!("host{number}.example"));
    }
    let again = address_of(&mut plc, "nothing.invalid");
    assert_ne!(again, first, "the name lost its place");

    plc.address(first, 2000);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::HOSTNOTFOUND);
    assert_eq!(
        plc.text("SysSocket.Tcp[1].LastError"),
        "cannot resolve nothing.invalid"
    );
    assert_eq!(look_up(&mut plc, "nothing.invalid"), (err::HOSTNOTFOUND, 0));
    assert_eq!(address_of(&mut plc, "nothing.invalid"), again, "the same");
}

/// Catches a lookup that takes what no host's name is, or writes through `NULL` (item 4): an empty
/// name answers `ERR_SOCK_HOSTNOTFOUND` (16#20B); a name of 82 characters, two more than a `Host`
/// takes, and a `NULL` `pHost` answer `ERR_PARAMETER` (16#2).
#[test]
fn a_lookup_refuses_what_is_no_name() {
    let mut plc = Plc::new(&[], &[]);
    assert_eq!(look_up(&mut plc, ""), (err::HOSTNOTFOUND, 0));
    plc.set("msg", Value::String("n".repeat(41).as_str().into()));
    assert_eq!(plc.call(Call::HostByDoubleName).0, err::PARAMETER);
    assert_eq!(plc.call(Call::HostByNameToNowhere).0, err::PARAMETER);
}

/// Catches a datagram to a looked-up name that is sent to the number that stands for it (item 4):
/// `connect` lists `localhost` at the port of the test's socket, which receives `abc`.
#[test]
fn a_datagram_goes_to_a_name() {
    let (socket, port) = new_peer();
    let mut plc = Plc::new(&[format!("localhost:{port}")], &[]);
    let address = address_of(&mut plc, "localhost");
    assert_eq!(plc.create(0, 2), (err::OK, 0));
    plc.non_blocking(0);
    plc.load("abc");
    plc.address(address, port);
    assert_eq!(plc.call_until_ready(Call::SendTo), (err::OK, 3));
    plc.idle(2);
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let mut buffer = [0u8; 64];
    let (count, _) = socket.recv_from(&mut buffer).expect("the datagram");
    assert_eq!(&buffer[..count], b"abc");
}
