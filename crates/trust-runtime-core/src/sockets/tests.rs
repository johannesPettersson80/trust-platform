//! Specification 49 §3: every expected value is worked out by hand from the section's text and
//! its example lists. Each test names the wrong behaviour it catches.

use super::*;
use alloc::format;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

/// The example lists of §3.
fn example() -> SocketAllowList {
    let connect = [
        "10.0.0.5:44818",
        "10.0.1.0/24:102",
        "plc7.plant.local:48898",
        "10.0.1.255:2222",
    ]
    .iter()
    .map(|entry| entry.parse().expect("an entry of the example"))
    .collect();
    let listen = vec![
        ListenEntry::every_interface(2000).expect("a port"),
        "192.168.10.5:2222"
            .parse()
            .expect("a port on one interface"),
    ];
    SocketAllowList::new(connect, listen)
}

fn ip(text: &str) -> Ipv4Addr {
    text.parse().expect("an IPv4 address")
}

fn list(connect: &[&str]) -> SocketAllowList {
    let connect = connect
        .iter()
        .map(|entry| entry.parse().expect("an entry"))
        .collect();
    SocketAllowList::new(connect, Vec::new())
}

/// Catches matching an address entry's address without its port, or its port without its address.
#[test]
fn an_address_entry_allows_its_address_at_its_port_only() {
    let list = example();
    assert!(list.allows_address(ip("10.0.0.5"), 44818));
    assert!(!list.allows_address(ip("10.0.0.5"), 502));
    assert!(!list.allows_address(ip("10.0.0.6"), 44818));
}

/// `10.0.1.0/24` holds 10.0.1.0 to 10.0.1.255, whose last is its broadcast address. Catches a mask
/// one bit off, or a network entry that lets its broadcast address through.
#[test]
fn a_network_entry_allows_its_addresses_but_its_last() {
    let list = example();
    assert!(list.allows_address(ip("10.0.1.0"), 102));
    assert!(list.allows_address(ip("10.0.1.7"), 102));
    assert!(list.allows_address(ip("10.0.1.254"), 102));
    assert!(!list.allows_address(ip("10.0.1.255"), 102));
    assert!(!list.allows_address(ip("10.0.2.1"), 102));
    assert!(!list.allows_address(ip("10.0.0.255"), 102));
}

/// The example names `10.0.1.255:2222` itself, which allows that broadcast; only an address entry
/// naming `255.255.255.255` allows the limited broadcast. `255.255.255.254/31` has two addresses,
/// so it keeps its last, but that last is `255.255.255.255`, which no network allows. Catches the
/// network rule applied to address entries, and a network that lets the limited broadcast through.
#[test]
fn a_broadcast_goes_only_to_an_address_an_address_entry_names() {
    assert!(example().allows_address(ip("10.0.1.255"), 2222));
    assert!(!example().allows_address(ip("255.255.255.255"), 2222));
    assert!(list(&["255.255.255.255:2222"]).allows_address(ip("255.255.255.255"), 2222));
    let pair = list(&["255.255.255.254/31:2222"]);
    assert!(pair.allows_address(ip("255.255.255.254"), 2222));
    assert!(!pair.allows_address(ip("255.255.255.255"), 2222));
}

/// `/30` holds 10.0.2.4 to 10.0.2.7 and loses its last; `/31` (10.0.2.8 and .9) and `/32` have fewer
/// than four addresses and keep every one. Catches dropping the last address of every network.
#[test]
fn a_network_of_fewer_than_four_addresses_keeps_its_last() {
    let list = list(&["10.0.2.4/30:502", "10.0.2.8/31:502", "10.0.2.10/32:502"]);
    assert!(list.allows_address(ip("10.0.2.6"), 502));
    assert!(!list.allows_address(ip("10.0.2.7"), 502));
    assert!(list.allows_address(ip("10.0.2.8"), 502));
    assert!(list.allows_address(ip("10.0.2.9"), 502));
    assert!(list.allows_address(ip("10.0.2.10"), 502));
    assert!(!list.allows_address(ip("10.0.2.11"), 502));
}

/// `0.0.0.0/0` holds every address. Catches a prefix of 0 whose mask overflows or matches nothing,
/// and a network that lets the limited broadcast or `0.0.0.0` through.
#[test]
fn the_network_of_every_address_still_refuses_what_is_no_destination() {
    let list = list(&["0.0.0.0/0:502"]);
    assert!(list.allows_address(ip("192.168.1.20"), 502));
    assert!(!list.allows_address(ip("255.255.255.255"), 502));
    assert!(!list.allows_address(ip("0.0.0.0"), 502));
}

/// §3 item 1: multicast (224.0.0.0 to 239.255.255.255) is refused until it is specified, even in a
/// network that holds it, and even when an entry built in code, not read from text, names it.
/// Catches a network or an address entry letting a multicast address through.
#[test]
fn a_multicast_address_is_refused_even_when_an_entry_names_it() {
    let every = list(&["0.0.0.0/0:5000"]);
    assert!(every.allows_address(ip("223.255.255.254"), 5000));
    assert!(!every.allows_address(ip("224.0.0.251"), 5000));
    assert!(!every.allows_address(ip("239.255.255.255"), 5000));
    assert!(every.allows_address(ip("240.0.0.1"), 5000));
    let named = SocketAllowList::new(
        vec![ConnectEntry {
            host: ConnectHost::Address(ip("224.0.0.251")),
            port: 5353,
        }],
        Vec::new(),
    );
    assert!(!named.allows_address(ip("224.0.0.251"), 5353));
}

/// A network entry built in code with a prefix past 32 counts as one address. Catches a mask that
/// overflows to nothing and so allows every address.
#[test]
fn a_prefix_past_32_allows_one_address_only() {
    let list = SocketAllowList::new(
        vec![ConnectEntry {
            host: ConnectHost::Network {
                first: ip("10.0.0.7"),
                prefix: 40,
            },
            port: 502,
        }],
        Vec::new(),
    );
    assert!(list.allows_address(ip("10.0.0.7"), 502));
    assert!(!list.allows_address(ip("10.0.0.8"), 502));
}

/// Catches a name match that minds case or the final dot, or that ignores the port.
#[test]
fn a_name_entry_allows_its_name_in_any_case() {
    let list = example();
    assert_eq!(
        list.check_name("plc7.plant.local", 48898),
        NameCheck::Allowed
    );
    assert_eq!(
        list.check_name("PLC7.Plant.Local", 48898),
        NameCheck::Allowed
    );
    assert_eq!(
        list.check_name("plc7.plant.local.", 48898),
        NameCheck::Allowed
    );
    assert_eq!(list.check_name("plc7.plant.local", 102), NameCheck::Resolve);
}

/// §3 item 1: a name entry allows its name, not the addresses at its port. Catches a name entry
/// taken as allowing every address at its port, given or resolved.
#[test]
fn a_name_entry_allows_no_address() {
    let list = example();
    assert!(!list.allows_address(ip("10.0.0.77"), 48898));
    assert!(!list.allows_resolved(NameCheck::Resolve, ip("10.0.0.77"), 48898));
}

/// §3 item 2: port 102 has the network entry, 9999 no entry, 48898 only a name entry. Catches
/// resolving every name, a lookup for what nothing can allow.
#[test]
fn a_name_is_resolved_only_when_an_address_entry_names_its_port() {
    let list = example();
    assert_eq!(
        list.check_name("scanner.plant.local", 102),
        NameCheck::Resolve
    );
    assert_eq!(
        list.check_name("scanner.plant.local", 9999),
        NameCheck::Refused
    );
    assert_eq!(
        list.check_name("scanner.plant.local", 48898),
        NameCheck::Refused
    );
}

/// Catches a resolved name reaching an address that its check does not allow, and a name entry
/// letting a multicast, `0.0.0.0` or the limited broadcast through.
#[test]
fn a_resolved_name_reaches_only_what_its_check_allows() {
    let list = example();
    assert!(list.allows_resolved(NameCheck::Resolve, ip("10.0.1.20"), 102));
    assert!(!list.allows_resolved(NameCheck::Resolve, ip("10.9.9.9"), 102));
    assert!(list.allows_resolved(NameCheck::Allowed, ip("10.9.9.9"), 48898));
    assert!(!list.allows_resolved(NameCheck::Allowed, ip("224.0.0.1"), 48898));
    assert!(!list.allows_resolved(NameCheck::Allowed, ip("255.255.255.255"), 48898));
    assert!(!list.allows_resolved(NameCheck::Allowed, ip("0.0.0.0"), 48898));
    assert!(!list.allows_resolved(NameCheck::Refused, ip("10.0.1.20"), 102));
}

/// §3 item 1: an address entry applies whether a block gives the address or a name that resolves
/// to it, so a name entry beside it takes nothing away. Catches a name allowed by its entry that is
/// then refused the limited broadcast an address entry at its port names.
#[test]
fn an_address_entry_still_applies_to_a_name_a_name_entry_allows() {
    let list = list(&["plc7.plant.local:2222", "255.255.255.255:2222"]);
    assert_eq!(
        list.check_name("plc7.plant.local", 2222),
        NameCheck::Allowed
    );
    assert!(list.allows_resolved(NameCheck::Allowed, ip("255.255.255.255"), 2222));
    assert!(!list.allows_resolved(NameCheck::Allowed, ip("255.255.255.255"), 2223));
}

/// Catches resolving a `Host` that is no host name, such as a mistyped address.
#[test]
fn a_text_that_is_no_host_name_is_refused_without_resolving() {
    let list = example();
    assert_eq!(list.check_name("plc 7", 102), NameCheck::Refused);
    assert_eq!(list.check_name("", 102), NameCheck::Refused);
    assert_eq!(list.check_name("10.0.0.256", 102), NameCheck::Refused);
}

/// §8 item 4: a diagnosis names the entry that allows an address, as `runtime.toml` writes it, by
/// the rules of §3 item 1, and why none does. Catches naming the network entry for its own
/// broadcast address, an entry of another port, and a later entry before the first that allows.
#[test]
fn the_entry_that_allows_an_address_is_the_first_that_does() {
    let list = example();
    let entry = |address: &str, port| {
        list.address_entry(ip(address), port)
            .map(ToString::to_string)
    };
    assert_eq!(entry("10.0.1.7", 102), Ok("10.0.1.0/24:102".into()));
    assert_eq!(entry("10.0.0.5", 44818), Ok("10.0.0.5:44818".into()));
    assert_eq!(entry("10.0.1.255", 2222), Ok("10.0.1.255:2222".into()));
    assert_eq!(entry("10.0.1.255", 102), Err(AddressCheck::Broadcast));
    assert_eq!(entry("10.0.1.7", 44818), Err(AddressCheck::NotListed));
    assert_eq!(entry("0.0.0.0", 102), Err(AddressCheck::NoDestination));
    let both = self::list(&["10.0.0.0/8:102", "10.0.1.7:102"]);
    assert_eq!(
        both.address_entry(ip("10.0.1.7"), 102)
            .map(ToString::to_string),
        Ok("10.0.0.0/8:102".into())
    );
}

/// §8 item 4: the entry that allows a name, and for each address it resolved to the name's entry
/// or the one that allows the address itself, by the rules of §3 items 1 and 2. Catches an entry
/// named for an address its check refuses, and the name's entry named for the limited broadcast,
/// which only an address entry allows.
#[test]
fn the_entry_that_allows_a_name_or_its_addresses() {
    let list = example();
    let name = |text: &str, port| list.name_entry(text, port).map(ToString::to_string);
    assert_eq!(
        name("PLC7.Plant.Local.", 48898),
        Some("plc7.plant.local:48898".into())
    );
    assert_eq!(name("plc7.plant.local", 102), None);
    assert_eq!(name("plc 7", 48898), None);
    let resolved = |check, name: &str, address: &str, port| {
        list.resolved_entry(check, name, ip(address), port)
            .map(ToString::to_string)
    };
    assert_eq!(
        resolved(NameCheck::Allowed, "plc7.plant.local", "10.9.9.9", 48898),
        Some("plc7.plant.local:48898".into())
    );
    assert_eq!(
        resolved(NameCheck::Resolve, "scanner.plant.local", "10.0.1.20", 102),
        Some("10.0.1.0/24:102".into())
    );
    assert_eq!(
        resolved(NameCheck::Resolve, "scanner.plant.local", "10.9.9.9", 102),
        None
    );
    assert_eq!(
        resolved(NameCheck::Allowed, "plc7.plant.local", "224.0.0.1", 48898),
        None
    );
    assert_eq!(
        resolved(NameCheck::Refused, "scanner.plant.local", "10.0.1.20", 102),
        None
    );
    let broadcast = self::list(&["plc7.plant.local:2222", "255.255.255.255:2222"]);
    assert_eq!(
        broadcast
            .resolved_entry(
                NameCheck::Allowed,
                "plc7.plant.local",
                ip("255.255.255.255"),
                2222
            )
            .map(ToString::to_string),
        Some("255.255.255.255:2222".into())
    );
}

/// §8 item 4: the entry of `listen` that allows a server's port, by the rules of §3 item 3.
/// Catches the entry of one interface named for every interface, or for another interface.
#[test]
fn the_entry_that_allows_a_listening_port() {
    let list = example();
    let entry = |local: Option<&str>, port| {
        list.listen_entry(local.map(ip), port)
            .map(|entry| (entry.address, entry.port))
    };
    assert_eq!(entry(None, 2000), Some((None, 2000)));
    assert_eq!(entry(Some("192.168.10.5"), 2000), Some((None, 2000)));
    assert_eq!(
        entry(Some("192.168.10.5"), 2222),
        Some((Some(ip("192.168.10.5")), 2222))
    );
    assert_eq!(entry(None, 2222), None);
    assert_eq!(entry(Some("192.168.10.6"), 2222), None);
}

/// §3 item 4. Catches an empty list read as no restriction.
#[test]
fn an_empty_list_allows_nothing() {
    let list = SocketAllowList::default();
    assert!(!list.allows_address(ip("10.0.0.5"), 44818));
    assert_eq!(
        list.check_name("plc7.plant.local", 48898),
        NameCheck::Refused
    );
    assert!(!list.allows_listen(None, 2000));
}

/// §3 item 3 and its example: 2000 on every interface, 2222 only on 192.168.10.5. Catches an
/// interface entry allowing every interface, or a port entry refusing a named interface.
#[test]
fn a_port_entry_allows_every_interface_and_an_address_entry_one() {
    let list = example();
    assert!(list.allows_listen(None, 2000));
    assert!(list.allows_listen(Some(ip("192.168.10.5")), 2000));
    assert!(list.allows_listen(Some(ip("192.168.10.5")), 2222));
    assert!(!list.allows_listen(None, 2222));
    assert!(!list.allows_listen(Some(ip("10.0.0.1")), 2222));
    assert!(!list.allows_listen(None, 2001));
}

/// Catches a host read as the wrong kind, a name kept in its given case, or an entry written back
/// differently from how the section writes it.
#[test]
fn connect_entries_read_and_write_as_the_section_writes_them() {
    let entry = |text: &str| text.parse::<ConnectEntry>().expect("an entry");
    assert_eq!(
        entry("10.0.0.5:44818").host,
        ConnectHost::Address(ip("10.0.0.5"))
    );
    assert_eq!(
        entry("10.0.1.0/24:102").host,
        ConnectHost::Network {
            first: ip("10.0.1.0"),
            prefix: 24
        }
    );
    assert_eq!(
        entry("PLC7.plant.local:48898"),
        ConnectEntry {
            host: ConnectHost::Name("plc7.plant.local".into()),
            port: 48898
        }
    );
    assert_eq!(
        entry("192.0.0.0/2:5000").host,
        ConnectHost::Network {
            first: ip("192.0.0.0"),
            prefix: 2
        }
    );
    // 224.0.0.0/3 runs from 224.0.0.0 to 255.255.255.255: it holds more than multicast, so it is
    // no network inside 224.0.0.0/4.
    assert_eq!(
        entry("224.0.0.0/3:5000").host,
        ConnectHost::Network {
            first: ip("224.0.0.0"),
            prefix: 3
        }
    );
    // A one-address network that is a destination, and a two-address network that holds
    // 255.255.255.255 beside an address it allows.
    assert_eq!(
        entry("10.0.1.255/32:2222").host,
        ConnectHost::Network {
            first: ip("10.0.1.255"),
            prefix: 32
        }
    );
    assert_eq!(
        entry("255.255.255.254/31:2222").to_string(),
        "255.255.255.254/31:2222"
    );
    // RFC 1123 with the underscore, labels of up to 63 characters, names of up to 253.
    assert_eq!(
        entry("_srv.plant_1.local:80").host,
        ConnectHost::Name("_srv.plant_1.local".into())
    );
    let long_label = "a".repeat(63) + ".local";
    assert_eq!(
        entry(&format!("{long_label}:80")).host,
        ConnectHost::Name(long_label)
    );
    let longest = ["a"; 127].join(".");
    assert_eq!(longest.len(), 253);
    assert_eq!(
        entry(&format!("{longest}:80")).host,
        ConnectHost::Name(longest)
    );
    assert_eq!(entry("10.0.0.5:1").port, 1);
    assert_eq!(entry("10.0.0.5:65535").port, 65535);
    assert_eq!(entry("10.0.1.0/24:102").to_string(), "10.0.1.0/24:102");
    assert_eq!(
        entry("Scanner-1.local:9100").to_string(),
        "scanner-1.local:9100"
    );
}

/// §3 items 1 and 4: a malformed entry is refused, and its text says what to write. Catches an
/// entry that reads as something it does not say: a port of 0 or past 65,535, a signed port, an
/// IPv6 host, a network written with an address in it, a mistyped address taken as a name, or
/// `0.0.0.0` or a multicast address or network, which can allow nothing, as can the one-address
/// networks `0.0.0.0/32` and `255.255.255.255/32`. A network inside 224.0.0.0/4 is refused as
/// multicast before its first address is checked. A name's label is at most 63 characters and the
/// name at most 253; its last label is not all digits, and no label starts or ends with a hyphen.
#[test]
fn malformed_connect_entries_are_refused() {
    let refused = |text: &str| text.parse::<ConnectEntry>().expect_err(text);
    assert_eq!(refused("0.0.0.0:502"), EntryError::Unspecified);
    assert_eq!(
        EntryError::Unspecified.to_string(),
        "0.0.0.0 is no address to reach; write 0.0.0.0/0 to allow every address"
    );
    assert_eq!(refused("224.0.0.251:5353"), EntryError::Multicast);
    assert_eq!(refused("239.255.255.255:5000"), EntryError::Multicast);
    assert_eq!(refused("224.0.0.0/4:5000"), EntryError::Multicast);
    assert_eq!(refused("239.1.0.0/16:5000"), EntryError::Multicast);
    assert_eq!(refused("224.0.0.5/8:5000"), EntryError::Multicast);
    assert_eq!(refused("10.0.0.5"), EntryError::MissingPort);
    assert_eq!(refused("10.0.0.5:0"), EntryError::BadPort);
    assert_eq!(refused("10.0.0.5:65536"), EntryError::BadPort);
    assert_eq!(refused("10.0.0.5:+502"), EntryError::BadPort);
    assert_eq!(refused("10.0.0.5:http"), EntryError::BadPort);
    assert_eq!(refused("10.0.0.5:"), EntryError::BadPort);
    assert_eq!(refused("[::1]:502"), EntryError::NotIpv4);
    assert_eq!(refused("fe80::1:502"), EntryError::NotIpv4);
    assert_eq!(refused("10.0.1.0/33:102"), EntryError::BadPrefix);
    assert_eq!(refused("10.0.1.0/:102"), EntryError::BadPrefix);
    assert_eq!(
        refused("10.0.1.5/24:102"),
        EntryError::NotFirstAddress(ip("10.0.1.0"), 24)
    );
    assert_eq!(refused("0.0.0.0/32:502"), EntryError::Unspecified);
    assert_eq!(
        refused("255.255.255.255/32:2222"),
        EntryError::BroadcastNetwork
    );
    assert_eq!(
        EntryError::BroadcastNetwork.to_string(),
        "a network allows no broadcast; write 255.255.255.255 without /32 to allow it"
    );
    assert_eq!(refused("10.0.0.256:502"), EntryError::BadHost);
    assert_eq!(refused("plc.123:502"), EntryError::BadHost);
    assert_eq!(refused("-plc.local:502"), EntryError::BadHost);
    assert_eq!(refused("plc-.local:502"), EntryError::BadHost);
    assert_eq!(
        refused(&format!("{}.local:502", "a".repeat(64))),
        EntryError::BadHost
    );
    assert_eq!(
        refused(&format!("{}:502", ["a"; 127].join(".") + "a")),
        EntryError::BadHost
    );
    assert_eq!(refused("plc..local:502"), EntryError::BadHost);
    assert_eq!(refused(":502"), EntryError::BadHost);
    assert_eq!(refused(" 10.0.0.5:502"), EntryError::BadHost);
    assert_eq!(refused("plc.local/24:502"), EntryError::BadHost);
    assert_eq!(
        EntryError::NotFirstAddress(ip("10.0.1.0"), 24).to_string(),
        "write the network with its first address, 10.0.1.0/24"
    );
}

/// §3 item 3: a `listen` entry is a port from 1 to 65,535, or `<IPv4 address>:<port>`. Catches a
/// port out of range taken, or a name or a bare port in text taken as an interface.
#[test]
fn listen_entries_are_a_port_or_a_port_on_one_interface() {
    assert_eq!(
        ListenEntry::every_interface(2000),
        Ok(ListenEntry {
            address: None,
            port: 2000
        })
    );
    assert_eq!(
        ListenEntry::every_interface(65535).map(|entry| entry.port),
        Ok(65535)
    );
    assert_eq!(ListenEntry::every_interface(0), Err(EntryError::BadPort));
    assert_eq!(
        ListenEntry::every_interface(65536),
        Err(EntryError::BadPort)
    );
    assert_eq!(ListenEntry::every_interface(-1), Err(EntryError::BadPort));
    let entry = "192.168.10.5:2222".parse::<ListenEntry>();
    assert_eq!(
        entry,
        Ok(ListenEntry {
            address: Some(ip("192.168.10.5")),
            port: 2222
        })
    );
    assert_eq!(
        entry.map(|entry| entry.to_string()),
        Ok("192.168.10.5:2222".into())
    );
    assert_eq!("2222".parse::<ListenEntry>(), Err(EntryError::BadListen));
    assert_eq!(
        "plc.local:2222".parse::<ListenEntry>(),
        Err(EntryError::BadListen)
    );
    assert_eq!(
        "192.168.10.5:0".parse::<ListenEntry>(),
        Err(EntryError::BadPort)
    );
}

/// §3 item 3: an entry `<address>:<port>` names one of the computer's own interfaces, which
/// `0.0.0.0`, the limited broadcast and a multicast address cannot be; a port alone is every
/// interface. Catches `0.0.0.0:2222` read as one interface, which no block names, so that it
/// allows nothing while it looks like every interface.
#[test]
fn a_listen_address_that_is_no_interface_is_refused() {
    for text in ["0.0.0.0:2222", "255.255.255.255:2222", "224.0.0.1:2222"] {
        assert_eq!(
            text.parse::<ListenEntry>(),
            Err(EntryError::NotAnInterface),
            "{text}"
        );
    }
    assert_eq!(
        EntryError::NotAnInterface.to_string(),
        "the address must be one of the computer's own; write the port alone to allow it on every interface"
    );
}

/// With the example's `10.0.1.0/24:102` and `10.0.1.255:2222`: 10.0.1.255 at 102 is that network's
/// broadcast address, which no address entry names at 102, while an address entry names it at
/// 2222. Catches a refusal that gives another reason than the one the address fails by, which its
/// text would then misstate (§3 item 1, §7).
#[test]
fn a_refused_address_says_why() {
    let list = example();
    let check = |address, port| list.check_address(ip(address), port);
    assert_eq!(check("10.0.1.7", 102), AddressCheck::Allowed);
    assert_eq!(check("10.0.1.255", 2222), AddressCheck::Allowed);
    assert_eq!(check("10.0.1.255", 102), AddressCheck::Broadcast);
    assert_eq!(check("255.255.255.255", 102), AddressCheck::Broadcast);
    assert_eq!(check("255.255.255.255", 7), AddressCheck::Broadcast);
    assert_eq!(check("10.0.2.7", 102), AddressCheck::NotListed);
    assert_eq!(check("10.0.1.7", 103), AddressCheck::NotListed);
    assert_eq!(check("0.0.0.0", 102), AddressCheck::NoDestination);
    assert_eq!(check("224.0.0.1", 102), AddressCheck::NoDestination);
}

/// §3 item 3 and §5 item 1 with §3's example, 2000 on every interface and 2222 on 192.168.10.5
/// only: the address a server listens on, or why not, in §7's words. Catches a block on every
/// interface let onto a port only one address may use, an address let onto a port another address
/// holds, `0.0.0.0` taken for every interface, or a name taken for an address.
#[test]
fn a_server_listens_where_listen_allows_its_local_host_and_port() {
    let list = example();
    assert_eq!(list.check_listen("", 2000), Ok(None));
    assert_eq!(
        list.check_listen("192.168.10.5", 2000),
        Ok(Some(ip("192.168.10.5")))
    );
    assert_eq!(
        list.check_listen("192.168.10.5", 2222),
        Ok(Some(ip("192.168.10.5")))
    );
    let refused = |local_host: &str, port: u16| {
        let failure = list.check_listen(local_host, port).expect_err("a refusal");
        assert_eq!(
            failure.cause(),
            cause::Cause::NotAllowed,
            "{local_host}:{port}"
        );
        failure.text().to_string()
    };
    assert_eq!(
        refused("", 2222),
        "not allowed: port 2222 (EtherNet/IP I/O) is not in [runtime.sockets] listen"
    );
    assert_eq!(
        refused("10.0.0.1", 2222),
        "not allowed: 10.0.0.1:2222 (EtherNet/IP I/O) is not in [runtime.sockets] listen"
    );
    assert_eq!(
        refused("0.0.0.0", 2000),
        "not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost empty \
         for every interface"
    );
    assert_eq!(
        refused("plc7.plant.local", 2000),
        "not allowed: plc7.plant.local:2000 is not in [runtime.sockets] listen"
    );
    assert!(SocketAllowList::default().check_listen("", 2000).is_err());
}
