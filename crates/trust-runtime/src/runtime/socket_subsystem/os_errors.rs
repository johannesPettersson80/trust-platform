//! The operating system's errors as the causes of a socket block (specification 49 §7): the cause
//! each error names, and its text, which ends with the system's own code (§7 item 2).

use std::io;
use std::time::Duration;

use trust_runtime_core::sockets::cause::{listening_on, peer, Failure};

/// The failure of an attempt to connect to `host` and `port` that ended with `error`, the block's
/// `Timeout` being `timeout`, as its `TIME` literal.
pub(super) fn connect_failure(error: &io::Error, host: &str, port: u16, timeout: &str) -> Failure {
    let failure = match error.kind() {
        io::ErrorKind::ConnectionRefused => Failure::refused(host, port),
        io::ErrorKind::TimedOut => Failure::no_answer(host, port, timeout),
        io::ErrorKind::HostUnreachable => Failure::no_route(host),
        io::ErrorKind::NetworkUnreachable => Failure::network_unreachable(host),
        _ => Failure::other(&format!("connect to {}", peer(host, port)), &reason(error)),
    };
    with_code(failure, error)
}

/// The failure to listen on `local_host`, empty for every interface, and `port` with `error` (§5
/// item 1): another socket holds the port, the operating system refuses it to the runtime, or the
/// system's own reason, which says where the server listens (§7).
pub(super) fn listen_failure(error: &io::Error, local_host: &str, port: u16) -> Failure {
    let failure = match error.kind() {
        io::ErrorKind::AddrInUse => Failure::port_in_use(port),
        io::ErrorKind::PermissionDenied => Failure::port_denied(port),
        _ => Failure::other(
            &format!("listen on {}", listening_on(local_host, port)),
            &reason(error),
        ),
    };
    with_code(failure, error)
}

/// The failure to open a UDP socket on `local_host`, empty for every interface, and `port` with
/// `error` (§6 item 1): another socket holds the port, the operating system refuses it to the
/// runtime, or the system's own reason, which says where the socket opens (§7).
pub(super) fn open_failure(error: &io::Error, local_host: &str, port: u16) -> Failure {
    let failure = match error.kind() {
        io::ErrorKind::AddrInUse => Failure::port_in_use(port),
        io::ErrorKind::PermissionDenied => Failure::port_denied(port),
        _ => Failure::other(
            &format!("open a socket on {}", listening_on(local_host, port)),
            &reason(error),
        ),
    };
    with_code(failure, error)
}

/// The failure of an open UDP socket on `local_host` and `port` that ended with `error` while it
/// received (§6 item 1).
pub(super) fn receive_failure(error: &io::Error, local_host: &str, port: u16) -> Failure {
    let what = format!("receive on {}", listening_on(local_host, port));
    with_code(Failure::other(&what, &reason(error)), error)
}

/// Whether `error` of a UDP socket's receive reports an ICMP message that refused an earlier
/// datagram, which Windows gives the socket's next receive and which the runtime ignores (§6 item
/// 1).
pub(super) fn is_refusal_report(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionRefused
    )
}

/// The failure of a UDP socket's send to `host` and `port` that ended with `error` (§6 item 3): a
/// network that gives no route, or the operating system's own reason.
pub(super) fn send_failure(error: &io::Error, host: &str, port: u16) -> Failure {
    let failure = match error.kind() {
        io::ErrorKind::HostUnreachable => Failure::no_route(host),
        io::ErrorKind::NetworkUnreachable => Failure::network_unreachable(host),
        _ => Failure::other(&format!("send to {}", peer(host, port)), &reason(error)),
    };
    with_code(failure, error)
}

/// What an open connection was doing when it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Doing {
    Receiving,
    Sending,
}

/// Windows' code for a connection whose keep-alive probes went unanswered, `WSAENETRESET`.
const KEEP_ALIVE_RESET: i32 = 10_052;

/// The failure of an open connection to `host` and `port` that ended with `error` while it was
/// `doing` it: a peer that answered nothing for `silence`, which the operating system reports as a
/// timeout, or on Windows as a keep-alive reset, is silent (§8 item 6); a reset is a lost
/// connection; anything else the operating system's own reason.
pub(super) fn lost(
    error: &io::Error,
    (host, port): (&str, u16),
    doing: Doing,
    silence: Duration,
) -> Failure {
    if error.kind() == io::ErrorKind::TimedOut
        || (cfg!(windows) && error.raw_os_error() == Some(KEEP_ALIVE_RESET))
    {
        return with_code(Failure::peer_silent(host, port, silence.as_secs()), error);
    }
    let failure = match error.kind() {
        io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe => Failure::connection_lost(host, port, &reason(error)),
        _ => {
            let what = match doing {
                Doing::Receiving => "receive from",
                Doing::Sending => "send to",
            };
            Failure::other(&format!("{what} {}", peer(host, port)), &reason(error))
        }
    };
    with_code(failure, error)
}

/// What failed, `what`, for `error`: the operating system's reason, which ends with its code.
pub(super) fn other(what: &str, error: &io::Error) -> Failure {
    with_code(Failure::other(what, &reason(error)), error)
}

/// The operating system's reason for `error`, without the code its text ends with: the failure
/// adds the code itself, which a cut then keeps (§7 items 2 and 3).
fn reason(error: &io::Error) -> String {
    let text = error.to_string();
    match error.raw_os_error() {
        Some(code) => text
            .strip_suffix(&format!(" (os error {code})"))
            .unwrap_or(&text)
            .to_string(),
        None => text,
    }
}

/// `failure`, its text ending with the code of the operating system's `error`, when it has one.
fn with_code(failure: Failure, error: &io::Error) -> Failure {
    match error.raw_os_error() {
        Some(code) => failure.with_os_code(code),
        None => failure,
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos", windows)))]
mod tests;
