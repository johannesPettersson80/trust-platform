//! What a connection's `Test` says (specification 25 §5.14 and §5.5): exactly what it proved, or how the
//! device got lost, in the same words as everywhere else.

use serde_json::{json, Value};

use crate::actions::config::test_message;

/// The answer of a runtime to `comm.test`, for a device at `target`.
fn answer(ok: bool, detail: &str, target: &str) -> Value {
    json!({ "ok": ok, "detail": detail, "evidence": { "target": target, "timeout_ms": 500 } })
}

/// A test of a Modbus device or an MQTT broker reaches its port and nothing behind it. Catches a message
/// that promises more, so that the user looks elsewhere for a wrong register or a wrong topic.
#[test]
fn a_reached_port_is_no_proof_of_the_values() {
    let says = "The port answers. The running program shows whether its values arrive.";
    let modbus = answer(true, "Modbus device port is reachable.", "192.168.1.50:502");
    let mqtt = answer(true, "MQTT broker port is reachable.", "192.168.1.5:1883");
    assert_eq!(test_message("modbus_tcp", &modbus), says);
    assert_eq!(test_message("mqtt", &mqtt), says);
}

/// The sentences of §5.5, with what to check. Catches the words of the operating system, such as
/// `Connection refused (os error 111)`, shown to the user, and a second wording of the same event.
#[test]
fn a_failed_test_says_what_happened_as_the_card_does() {
    let refused = answer(
        false,
        "Modbus device port is not reachable: Connection refused (os error 111)",
        "192.168.1.50:502",
    );
    assert_eq!(
        test_message("modbus_tcp", &refused),
        "The device refuses the connection. The address exists, but nothing listens on port 502 there. \
         Check that the address is right and the device serves Modbus TCP."
    );
    let silent = answer(
        false,
        "MQTT broker port is not reachable: connection timed out",
        "192.168.1.5:1883",
    );
    assert_eq!(
        test_message("mqtt", &silent),
        "The broker does not answer. Check that it is on, that 192.168.1.5:1883 is its address, and \
         that no firewall is in between."
    );
}

/// Everything else keeps what the runtime says of it. Catches a server's refusal or a driver without a
/// network test replaced by a sentence about a port.
#[test]
fn other_answers_keep_their_own_words() {
    let detail = "Connection test could not start.";
    assert_eq!(
        test_message("modbus_tcp", &answer(false, detail, "")),
        detail
    );
    let local = "This driver does not require a network connection test.";
    assert_eq!(test_message("simulated", &answer(true, local, "")), local);
    let server = "OPC UA endpoint handshake succeeded.";
    assert_eq!(
        test_message("opcua_client", &answer(true, server, "")),
        server
    );
}
