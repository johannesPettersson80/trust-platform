//! The operating system's errors as the causes of a socket block (specification 49 §7): the cause
//! each error names, and its text, which ends with the system's own code (§7 item 2).

use std::io;

use trust_runtime_core::sockets::cause::{peer, Failure};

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

/// What an open connection was doing when it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Doing {
    Receiving,
    Sending,
}

/// The failure of an open connection to `host` and `port` that ended with `error` while it was
/// `doing` it: a reset is a lost connection, anything else the operating system's own reason.
pub(super) fn lost(error: &io::Error, host: &str, port: u16, doing: Doing) -> Failure {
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
