//! A failed exchange of the EtherNet/IP driver: its cause, its words and the CIP status that came
//! with it (specification 50 §7).

use std::io;
use std::time::Duration;

use trust_enip::cause::{Cause, Words};
use trust_enip::cip::Reply;
use trust_runtime_core::sockets::cause::{
    peer, Cause as NetworkCause, Failure as NetworkFailure, TEXT_LENGTH,
};

use crate::value::{format_user_value, Duration as PlcTime, Value};

/// Why a message, a connection or a point failed: the cause, the text that words it (at most
/// [`TEXT_LENGTH`] characters, §7) and, when a reply came, the CIP general status and the first
/// word of the extended status, which the block's `Status` and `ExtStatus` give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    cause: Cause,
    text: String,
    status: u8,
    ext: u16,
}

impl Failure {
    /// A failure of `cause` that `text` words, cut to [`TEXT_LENGTH`] characters.
    #[must_use]
    pub fn new(cause: Cause, text: &str) -> Self {
        Self {
            cause,
            text: text.chars().take(TEXT_LENGTH).collect(),
            status: 0,
            ext: 0,
        }
    }

    /// The same failure with the CIP statuses of the reply that brought it.
    #[must_use]
    pub fn with_status(mut self, status: u8, ext: u16) -> Self {
        self.status = status;
        self.ext = ext;
        self
    }

    /// The cause.
    #[must_use]
    pub fn cause(&self) -> Cause {
        self.cause
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The reply's general status; 0 without a reply.
    #[must_use]
    pub fn status(&self) -> u8 {
        self.status
    }

    /// The first word of the reply's extended status; 0 without one.
    #[must_use]
    pub fn ext_status(&self) -> u16 {
        self.ext
    }

    /// A failure of the sockets' rules (the allow list, the name servers, the connection) as the
    /// driver words it: the causes have the same names, and a connection that ended is lost.
    #[must_use]
    pub fn from_network(failure: &NetworkFailure) -> Self {
        let cause = match failure.cause() {
            NetworkCause::None => Cause::None,
            NetworkCause::NotAllowed => Cause::NotAllowed,
            NetworkCause::CannotResolve => Cause::CannotResolve,
            NetworkCause::Refused => Cause::Refused,
            NetworkCause::NoAnswer => Cause::NoAnswer,
            NetworkCause::Unreachable => Cause::Unreachable,
            NetworkCause::ClosedByPeer
            | NetworkCause::ConnectionLost
            | NetworkCause::PeerSilent => Cause::ConnectionLost,
            _ => Cause::Other,
        };
        Self::new(cause, failure.text())
    }

    /// `[runtime.sockets] connect` allows no entry for the host and the port (§3 item 2).
    #[must_use]
    pub fn not_allowed(host: &str, port: u16) -> Self {
        Self::from_network(&NetworkFailure::not_in_connect(host, port))
    }

    /// The name of `host` does not resolve (within `timeout`, when the resolver did not answer).
    #[must_use]
    pub fn cannot_resolve(host: &str, timeout: Option<Duration>) -> Self {
        Self::from_network(&match timeout {
            Some(timeout) => NetworkFailure::cannot_resolve_within(host, &time_text(timeout)),
            None => NetworkFailure::cannot_resolve(host),
        })
    }

    /// The attempt to connect to `host` and `port` ended with `error`; `timeout` is the time it
    /// had.
    #[must_use]
    pub fn connect(error: &io::Error, host: &str, port: u16, timeout: Duration) -> Self {
        let failure = match error.kind() {
            io::ErrorKind::ConnectionRefused => NetworkFailure::refused(host, port),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
                NetworkFailure::no_answer(host, port, &time_text(timeout))
            }
            io::ErrorKind::HostUnreachable => NetworkFailure::no_route(host),
            io::ErrorKind::NetworkUnreachable => NetworkFailure::network_unreachable(host),
            _ => NetworkFailure::other(&format!("connect to {}", peer(host, port)), &reason(error)),
        };
        Self::from_network(&with_code(failure, error))
    }

    /// An open connection to `host` and `port` ended with `error` while it sent or received: no
    /// reply within `timeout`, a connection the peer ended or reset, or the system's own reason.
    #[must_use]
    pub fn lost(error: &io::Error, host: &str, port: u16, timeout: Duration) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
                Self::no_reply(host, port, timeout)
            }
            io::ErrorKind::UnexpectedEof => {
                Self::from_network(&NetworkFailure::closed_by_peer(host, port))
            }
            io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe => Self::from_network(&with_code(
                NetworkFailure::connection_lost(host, port, &reason(error)),
                error,
            )),
            _ => Self::from_network(&with_code(
                NetworkFailure::other(&format!("talk to {}", peer(host, port)), &reason(error)),
                error,
            )),
        }
    }

    /// No reply came from `host` and `port` within `timeout`.
    #[must_use]
    pub fn no_reply(host: &str, port: u16, timeout: Duration) -> Self {
        Self::new(
            Cause::NoReply,
            &format!(
                "{} sent no reply within {}",
                peer(host, port),
                time_text(timeout)
            ),
        )
    }

    /// The device refused the session with the encapsulation status `status`, in words.
    #[must_use]
    pub fn session_refused(host: &str, port: u16, status: &trust_enip::Error) -> Self {
        Self::new(
            Cause::SessionRefused,
            &format!("{} refused the session: {status}", peer(host, port)),
        )
    }

    /// A reply that is not EtherNet/IP, or that does not answer the request, for `why`.
    #[must_use]
    pub fn bad_reply(host: &str, port: u16, why: &dyn std::fmt::Display) -> Self {
        Self::new(
            Cause::BadReply,
            &format!(
                "{} sent a reply that is not EtherNet/IP: {why}",
                peer(host, port)
            ),
        )
    }

    /// The controller's reply `reply` to a request for `tag` says it failed, worded by the cause
    /// its status is (§7 item 3); `host` and `slot` name the route.
    #[must_use]
    pub fn of_reply(reply: &Reply<'_>, tag: &str, host: &str, slot: u8) -> Self {
        let words = Words::of(reply);
        let cause = Cause::of_reply(reply);
        let text = match cause {
            Cause::RouteFailed => format!("{host} cannot reach slot {slot}: {words}"),
            Cause::TagNotFound => format!("tag {tag} not found in the controller: {words}"),
            Cause::TypeMismatch => words.to_string(),
            Cause::OutOfRange => format!("tag {tag} has fewer elements than asked: {words}"),
            Cause::AccessDenied => format!("the controller refused {tag}: {words}"),
            _ => format!("{tag}: {words}"),
        };
        Self::new(cause, &text).with_status(reply.status, reply.ext_status())
    }

    /// The tag's type in the controller is not the variable's.
    #[must_use]
    pub fn type_mismatch(tag: &str, controller: &str, var: &str, declared: &str) -> Self {
        Self::new(
            Cause::TypeMismatch,
            &format!(
                "tag {tag} is {controller} in the controller, {var} is {declared}: declare {var} as {controller}"
            ),
        )
    }

    /// `Data` holds `have` bytes and the reply has `need`.
    #[must_use]
    pub fn reply_too_large(have: usize, need: usize) -> Self {
        Self::new(
            Cause::NoRoom,
            &format!("Data holds {have} bytes, the reply has {need}"),
        )
    }

    /// `Data` holds `have` bytes and the write needs `need`.
    #[must_use]
    pub fn write_too_large(have: usize, need: usize) -> Self {
        Self::new(
            Cause::NoRoom,
            &format!("Data holds {have} bytes, the write needs {need}"),
        )
    }

    /// `tag` is no tag name, for `why`.
    #[must_use]
    pub fn bad_tag(tag: &str, why: &dyn std::fmt::Display) -> Self {
        Self::new(
            Cause::BadTag,
            &format!("tag '{tag}' is not a tag name: {why}"),
        )
    }

    /// An input of the block is not usable.
    #[must_use]
    pub fn bad_input(text: &str) -> Self {
        Self::new(Cause::BadInput, text)
    }

    /// `Data` is out of reach, for `why`.
    #[must_use]
    pub fn no_buffer(why: &str) -> Self {
        Self::new(Cause::NoBuffer, &format!("no Data: {why}"))
    }

    /// The thread that runs a block's messages ended without answering the one it held (§7
    /// item 4).
    #[must_use]
    pub fn worker_stopped() -> Self {
        Self::new(Cause::Other, "the message's worker stopped")
    }

    /// `what` failed, for the operating system's reason `error`.
    #[must_use]
    pub fn other(what: &str, error: &io::Error) -> Self {
        Self::from_network(&with_code(
            NetworkFailure::other(what, &reason(error)),
            error,
        ))
    }
}

/// `time` as a `TIME` literal, `T#5s`, which the texts give.
#[must_use]
pub fn time_text(time: Duration) -> String {
    let millis = i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
    format_user_value(&Value::Time(PlcTime::from_millis(millis)))
}

/// The operating system's reason for `error`, without the code its text ends with.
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
fn with_code(failure: NetworkFailure, error: &io::Error) -> NetworkFailure {
    match error.raw_os_error() {
        Some(code) => failure.with_os_code(code),
        None => failure,
    }
}

/// The failure that the encapsulation or the CIP layer's `error` is: a frame that does not read.
#[must_use]
pub fn of_codec(error: &trust_enip::Error, host: &str, port: u16) -> Failure {
    match error {
        trust_enip::Error::Encapsulation { .. } => Failure::session_refused(host, port, error),
        _ => Failure::bad_reply(host, port, error),
    }
}
