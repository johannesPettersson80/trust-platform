//! A library's crate, which forbids unsafe code (specification 48 RU-08), declares its library code
//! with the kit of specification 48 §4.5.

#![forbid(unsafe_code)]

use trust_plc::family::prelude::*;

/// RU-94: the bytes of a record are its fields in their order. Here a handle has 4 bytes, the array 2
/// elements of 6, and a tuple structure the bytes of its field. Catches a derive that a library's crate
/// cannot use, and one that keeps an order of its own.
#[test]
fn a_record_is_its_fields_in_their_order() {
    #[derive(Clone, Copy, State)]
    #[repr(C)]
    struct Port(u16);

    #[derive(Clone, Copy, State)]
    #[repr(C)]
    struct Client {
        port: Port,
        lost: [i8; 4],
    }

    #[derive(Clone, Copy, State)]
    #[repr(C)]
    struct Socket {
        since: i64,
        level: f32,
        listener: Handle,
        clients: [Client; 2],
        none: (),
        gap: [u8; 4],
    }

    let client = |port| Client {
        port: Port(port),
        lost: [-1, 0, 1, 2],
    };
    let socket = Socket {
        since: 1,
        level: 1.0,
        listener: Handle::NONE,
        clients: [client(0x0102), client(0x0304)],
        none: (),
        gap: [9; 4],
    };

    let expected = [
        &1_i64.to_ne_bytes()[..],
        &1.0_f32.to_ne_bytes(),
        &[0; 4],
        &0x0102_u16.to_ne_bytes(),
        &[255, 0, 1, 2],
        &0x0304_u16.to_ne_bytes(),
        &[255, 0, 1, 2],
        &[9; 4],
    ];
    assert_eq!(socket.as_bytes(), expected.concat());
}
