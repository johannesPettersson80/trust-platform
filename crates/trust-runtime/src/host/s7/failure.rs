//! Why a connection, a point or a request failed: the named causes of `Comm.S7Error` with their
//! texts (specification 51 §7). Causes 1 to 8 are those of `Comm.SocketError`, with the same
//! values and texts, since an S7 connection is a TCP connection: they are worded by the socket
//! blocks' own failures (specification 49 §7), which name the protocol of port 102.

use std::io;
use std::time::Duration;

use trust_runtime_core::sockets::cause::{peer, Failure as SocketFailure};
use trust_s7::cause::{class_words, item_words};
use trust_s7::Cause;

use crate::value::{format_user_value, Duration as PlcTime, Value};

/// How many characters of a text `LastError` holds (§7 item 4).
pub(crate) const TEXT_LENGTH: usize = 120;

/// Windows' code for a connection whose keep-alive probes went unanswered, `WSAENETRESET`.
const KEEP_ALIVE_RESET: i32 = 10_052;

/// A failure: its cause and its text, cut to [`TEXT_LENGTH`] characters (§7 item 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    cause: Cause,
    text: String,
}

/// What an open connection was doing when it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// Waiting for the CPU's answer or packet.
    Receiving,
    /// Handing a request to the network.
    Sending,
}

impl Failure {
    /// A failure of `cause` that `text` words, cut to [`TEXT_LENGTH`] characters.
    #[must_use]
    pub fn new(cause: Cause, text: &str) -> Self {
        Self {
            cause,
            text: text.chars().take(TEXT_LENGTH).collect(),
        }
    }

    /// Its cause.
    #[must_use]
    pub const fn cause(&self) -> Cause {
        self.cause
    }

    /// Its text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// A socket failure as the S7 cause of the same value, `Other` for a cause only a socket block
    /// has (§7: causes 1 to 8 are `Comm.SocketError`'s).
    #[must_use]
    pub fn from_socket(failure: &SocketFailure) -> Self {
        let cause = match failure.cause().value() {
            value @ 1..=8 => usize::try_from(value)
                .ok()
                .and_then(|index| Cause::ALL.get(index).copied())
                .unwrap_or(Cause::Other),
            _ => Cause::Other,
        };
        Self {
            cause,
            text: failure.text().to_string(),
        }
    }

    /// `[runtime.sockets] connect` allows no entry for the connection's host and port.
    #[must_use]
    pub fn not_allowed(host: &str, port: u16) -> Self {
        Self::from_socket(&SocketFailure::not_in_connect(host, port))
    }

    /// The host's name does not resolve within the attempt's `timeout`, or at all when none is
    /// given.
    #[must_use]
    pub fn cannot_resolve(host: &str, timeout: Option<Duration>) -> Self {
        Self::from_socket(&match timeout {
            Some(timeout) => SocketFailure::cannot_resolve_within(host, &timeout_text(timeout)),
            None => SocketFailure::cannot_resolve(host),
        })
    }

    /// The failure of an attempt to connect to `host` and `port` that ended with `error`, the
    /// connection's `timeout` being `timeout`.
    #[must_use]
    pub fn connect(error: &io::Error, host: &str, port: u16, timeout: Duration) -> Self {
        let failure = match error.kind() {
            io::ErrorKind::ConnectionRefused => SocketFailure::refused(host, port),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
                SocketFailure::no_answer(host, port, &timeout_text(timeout))
            }
            io::ErrorKind::HostUnreachable => SocketFailure::no_route(host),
            io::ErrorKind::NetworkUnreachable => SocketFailure::network_unreachable(host),
            _ => SocketFailure::other(&format!("connect to {}", peer(host, port)), &reason(error)),
        };
        Self::from_socket(&with_code(failure, error))
    }

    /// The failure of an open connection to `host` and `port` that ended with `error` while it
    /// was `doing` what it was doing, `silence` being how long its peer may answer nothing (§8
    /// item 6): a peer that answered nothing is silent, a reset is a lost connection, and
    /// anything else the operating system's own reason.
    #[must_use]
    pub fn lost(error: &io::Error, host: &str, port: u16, doing: Doing, silence: Duration) -> Self {
        Self::from_socket(&Self::socket_error(error, host, port, doing, silence))
    }

    /// The socket's cause, before the driver gives it its own number.
    pub(super) fn socket_error(
        error: &io::Error,
        host: &str,
        port: u16,
        doing: Doing,
        silence: Duration,
    ) -> SocketFailure {
        if error.kind() == io::ErrorKind::TimedOut
            || (cfg!(windows) && error.raw_os_error() == Some(KEEP_ALIVE_RESET))
        {
            return with_code(
                SocketFailure::peer_silent(host, port, silence.as_secs()),
                error,
            );
        }
        let failure = match error.kind() {
            io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe => {
                SocketFailure::connection_lost(host, port, &reason(error))
            }
            _ => {
                let what = match doing {
                    Doing::Receiving => "receive from",
                    Doing::Sending => "send to",
                };
                SocketFailure::other(&format!("{what} {}", peer(host, port)), &reason(error))
            }
        };
        with_code(failure, error)
    }

    /// The CPU closed the connection: the end of the stream came while the runtime waited for a
    /// packet.
    #[must_use]
    pub fn closed_by_peer(host: &str, port: u16) -> Self {
        Self::from_socket(&SocketFailure::closed_by_peer(host, port))
    }

    /// The request numbered `reference` went unanswered within `timeout` (§7, `NoAnswer`).
    #[must_use]
    pub fn no_answer_to(reference: u16, host: &str, port: u16, timeout: Duration) -> Self {
        Self::new(
            Cause::NoAnswer,
            &format!(
                "no answer to request {reference} from {} within {}",
                peer(host, port),
                timeout_text(timeout)
            ),
        )
    }

    /// What failed, `what`, for `error`: the operating system's reason, which ends with its code.
    #[must_use]
    pub fn other(what: &str, error: &io::Error) -> Self {
        Self::from_socket(&with_code(
            SocketFailure::other(what, &reason(error)),
            error,
        ))
    }

    /// The CPU refused the ISO connection for the route `route` (§7, `ConnectionRejected`).
    #[must_use]
    pub fn connection_rejected(host: &str, route: &str) -> Self {
        Self::new(
            Cause::ConnectionRejected,
            &format!("{host} refused the S7 connection to {route}"),
        )
    }

    /// The device on the port gave no S7 answer: `what` was wrong with it (§7, `BadAnswer`).
    #[must_use]
    pub fn bad_answer(host: &str, port: u16, what: &str) -> Self {
        Self::new(
            Cause::BadAnswer,
            &format!("{} gave no S7 answer: {what}", peer(host, port)),
        )
    }

    /// The CPU refused a request as a whole, with the S7 header's error `class` and `code` (§7
    /// item 1).
    #[must_use]
    pub fn refused(host: &str, class: u8, code: u8) -> Self {
        let cause = Cause::of_refusal(class, code);
        let words = match cause {
            Cause::NotPermitted => "function not available",
            Cause::AddressOutOfRange => item_words(0x05).unwrap_or_default(),
            Cause::AccessDenied => item_words(0x03).unwrap_or_default(),
            Cause::NoSuchObject => item_words(0x0A).unwrap_or_default(),
            _ => class_words(class),
        };
        let mut text =
            format!("{host} refused the request: {words} (error 0x{class:02X}{code:02X})");
        if cause == Cause::NotPermitted {
            text.push_str(
                "; an S7-1200 or S7-1500 refuses so while PUT/GET communication is not permitted",
            );
        }
        Self::new(cause, &text)
    }

    /// The CPU refused one item with the return code `code` (§7 item 2): `address` is the item's
    /// address as §7 item 3 writes it, with the point's global after it for a point.
    #[must_use]
    pub fn item(code: u8, address: &str, global: Option<&str>) -> Self {
        let cause = Cause::of_item(code).unwrap_or(Cause::Rejected);
        let place = global.map_or_else(
            || address.to_string(),
            |global| format!("{address} ({global})"),
        );
        let text = match item_words(code) {
            Some(words) => format!("{place}: {words} (item error 0x{code:02X})"),
            None => format!("{place}: item error 0x{code:02X}"),
        };
        Self::new(cause, &text)
    }

    /// The thread that runs a connection's points and its blocks' requests ended without the
    /// runtime closing the connection (§7 item 6).
    #[must_use]
    pub fn worker_stopped() -> Self {
        Self::new(Cause::Other, "the connection's worker stopped")
    }
}

/// A time as the socket blocks' texts give their `Timeout`: a `TIME` literal, `T#5s`.
pub(crate) fn timeout_text(timeout: Duration) -> String {
    let millis = i64::try_from(timeout.as_millis()).unwrap_or(i64::MAX);
    format_user_value(&Value::Time(PlcTime::from_millis(millis)))
}

/// The operating system's reason for `error`, without the code its text ends with: the failure
/// adds the code itself, which a cut then keeps (§7 item 4).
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
fn with_code(failure: SocketFailure, error: &io::Error) -> SocketFailure {
    match error.raw_os_error() {
        Some(code) => failure.with_os_code(code),
        None => failure,
    }
}

#[cfg(test)]
mod tests;
