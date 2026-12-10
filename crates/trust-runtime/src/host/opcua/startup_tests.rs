//! The stable startup errors of the OPC UA server (specification 11, "OPC UA server surface,
//! security, and cold start").

use super::{ensure_listen_address_free, startup_failure_message, RuntimeError};

/// An address that another process takes between the check before startup and the server's
/// own bind is refused in the same words as the check refuses it, the operating system's: the
/// panic of opcua's bind, `Could not bind to socket {:?}`, is worded from its error code
/// (specification 11, "OPC UA server surface, security, and cold start"). Wrong behaviour
/// caught: the `Debug` form `Os { code: 98, kind: AddrInUse, .. }` passed on (until checklist
/// G581), which reads as internal text and which the runtime test harness does not take for a
/// port in use, so that its start was not retried on fresh ports.
#[test]
fn a_failed_server_bind_reports_the_same_refusal_as_the_check_before_startup() {
    let occupant = std::net::TcpListener::bind("127.0.0.1:0").expect("occupy a loopback port");
    let port = occupant.local_addr().expect("occupant address").port();
    let checked = match ensure_listen_address_free("127.0.0.1", port) {
        Err(RuntimeError::ControlError(message)) => message.to_string(),
        other => panic!("the check before startup refuses a port in use: {other:?}"),
    };
    let bind_error =
        std::net::TcpListener::bind(("127.0.0.1", port)).expect_err("the port is in use");
    let panicked = format!("Could not bind to socket {bind_error:?}");

    assert_eq!(
        startup_failure_message("127.0.0.1", port, &panicked),
        checked
    );
    #[cfg(target_os = "linux")]
    assert_eq!(
        checked,
        format!(
            "OPC UA listen address 127.0.0.1:{port} is unavailable: Address already in use (os error 98)"
        )
    );
}

/// A bind error without an operating system's code is given as opcua gave it, and a server
/// that ended for another reason is reported as stopped (specification 11). Wrong behaviour
/// caught: a bind error lost, or an exit reported as an address in use.
#[test]
fn other_startup_failures_keep_their_detail() {
    assert_eq!(
        startup_failure_message(
            "127.0.0.1",
            4840,
            "Could not bind to socket Custom { kind: Other, error: \"refused\" }"
        ),
        "OPC UA listen address 127.0.0.1:4840 is unavailable: Could not bind to socket Custom { kind: Other, error: \"refused\" }"
    );
    assert_eq!(
        startup_failure_message("127.0.0.1", 4840, "the server exited"),
        "OPC UA server stopped during startup: the server exited"
    );
}
