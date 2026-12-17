//! The numbers of the host interface, specification 44 NX-19, worked out by hand from its table.

use core::net::SocketAddr;

use trust_runtime_core::ports::PeerClass;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_services::capabilities::ResetCauseName;

use super::{last_reset, peer, runtime_id, slot_geometry, state_code, PEER_BYTES};

fn client(tag: u8, address: &[u8], port: u16) -> [u8; PEER_BYTES] {
    let mut bytes = [0xAA; PEER_BYTES];
    bytes[0] = tag;
    bytes[1..=address.len()].copy_from_slice(address);
    bytes[17..].copy_from_slice(&port.to_be_bytes());
    bytes
}

#[test]
fn a_client_is_local_or_a_network_address_with_its_big_endian_port() {
    // Catches a host's IPv4 client read from the wrong bytes (the 12 bytes after the address are
    // the host's filler, here 0xAA), a port read little-endian (8080 is 0x1F90), and a tag the
    // interface does not define taken as some client instead of dropped.
    assert_eq!(peer(&client(0, &[], 8080)), Some(PeerClass::Local));
    let ipv4: SocketAddr = "192.168.1.20:8080".parse().unwrap();
    assert_eq!(
        peer(&client(4, &[192, 168, 1, 20], 8080)),
        Some(PeerClass::Network(ipv4))
    );
    let mut loopback = [0; 16];
    loopback[15] = 1;
    let ipv6: SocketAddr = "[::1]:443".parse().unwrap();
    assert_eq!(
        peer(&client(6, &loopback, 443)),
        Some(PeerClass::Network(ipv6))
    );
    assert_eq!(peer(&client(5, &[], 443)), None);
}

#[test]
fn the_resource_state_codes_are_the_tables() {
    // Catches a code moved between states: a host would run its plant while the program is paused,
    // or think a faulted program stopped cleanly.
    assert_eq!(state_code(ResourceState::Stopped), 1);
    assert_eq!(state_code(ResourceState::Running), 2);
    assert_eq!(state_code(ResourceState::Paused), 3);
    assert_eq!(state_code(ResourceState::Faulted), 4);
    assert_eq!(state_code(ResourceState::Boot), 1);
    assert_eq!(state_code(ResourceState::Ready), 1);
}

#[test]
fn a_boot_reports_the_hosts_cause_and_boot_count() {
    // Catches a watchdog reset reported as a power-on, which hides a hang from the user, and a
    // code the interface does not define taken as some cause instead of refused.
    for (code, cause) in [
        (0, ResetCauseName::PowerOn),
        (1, ResetCauseName::Panic),
        (2, ResetCauseName::Watchdog),
        (3, ResetCauseName::Requested),
    ] {
        let reset = last_reset(code, 7).unwrap();
        assert_eq!(reset.cause, cause, "cause {code}");
        assert_eq!(reset.boot_count, 7);
        assert!(reset.text.is_empty());
    }
    assert!(last_reset(4, 7).is_none());
}

#[test]
fn a_slot_is_whole_erase_units() {
    // Catches slots that are not whole units of 4,096 bytes, whose last erase would reach the next
    // area, and an empty slot, which holds no record.
    let geometry = slot_geometry("program", 16 * 4_096).unwrap();
    assert_eq!(geometry.slot_len(), 65_536);
    assert_eq!(geometry.erase_unit(), 4_096);
    assert_eq!(geometry.program_unit(), 4);
    assert!(slot_geometry("program", 16 * 4_096 + 4).is_err());
    assert!(slot_geometry("checkpoint", 0).is_err());
}

#[test]
fn the_identity_is_wasm_and_the_hosts_identifier_in_16_hexadecimal_digits() {
    // Catches an identity that drops the leading zeros or writes capital letters: specification 44
    // NX-17 gives 16 lower-case hexadecimal digits.
    assert_eq!(runtime_id(0x1234), "wasm-0000000000001234");
    assert_eq!(runtime_id(u64::MAX), "wasm-ffffffffffffffff");
}
