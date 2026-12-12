//! The TCP options that make a dead connection show (specification 49 §8 item 6): the keep-alive,
//! which probes a connection idle for `KeepAlive` every 5 s, 3 times, and the limit for bytes the
//! peer has not acknowledged, `KeepAlive` plus 15 s, or 45 s when the block sends no probes. Left
//! to its own defaults, an operating system notices an idle dead connection after two hours, or
//! never.

use std::io;
use std::time::Duration;

use socket2::{SockRef, TcpKeepalive};

/// The time between two probes.
const PROBE_INTERVAL: Duration = Duration::from_secs(5);
/// The probes unanswered before the connection is lost.
const PROBES: u32 = 3;
/// How long a peer may acknowledge nothing when the block sends no probes.
const UNPROBED_SILENCE: Duration = Duration::from_secs(45);
/// Windows' code for an option it does not know, `WSAENOPROTOOPT`.
const UNKNOWN_OPTION: i32 = 10_042;

/// How long the peer may answer nothing before the connection is lost: `keep_alive` and the time
/// its probes take, 15 s, or 45 s without probes.
pub(super) fn silence(keep_alive: Option<Duration>) -> Duration {
    keep_alive.map_or(UNPROBED_SILENCE, |idle| idle + PROBE_INTERVAL * PROBES)
}

/// Sets `socket`'s keep-alive to probe after `keep_alive` idle, none for no probes, and its limit
/// for bytes the peer has not acknowledged to [`silence`].
pub(super) fn set(socket: &SockRef<'_>, keep_alive: Option<Duration>) -> io::Result<()> {
    match keep_alive {
        Some(idle) => socket
            .set_tcp_keepalive(
                &TcpKeepalive::new()
                    .with_time(idle)
                    .with_interval(PROBE_INTERVAL)
                    .with_retries(PROBES),
            )
            .or_else(|error| {
                if no_probe_count(&error) {
                    Ok(())
                } else {
                    Err(error)
                }
            })?,
        None => socket.set_keepalive(false)?,
    }
    unacknowledged_limit(socket, silence(keep_alive))
}

/// Whether `error` says the system has no setting for the number of probes, which is set after the
/// idle time and the interval: a Windows before Windows 10 version 1703 has none, and sends 10
/// (§8 item 6).
fn no_probe_count(error: &io::Error) -> bool {
    cfg!(windows) && error.raw_os_error() == Some(UNKNOWN_OPTION)
}

/// Linux's limit for bytes the peer has not acknowledged, `TCP_USER_TIMEOUT`.
#[cfg(target_os = "linux")]
fn unacknowledged_limit(socket: &SockRef<'_>, limit: Duration) -> io::Result<()> {
    socket.set_tcp_user_timeout(Some(limit))
}

/// Windows' `TCP_MAXRT` and macOS' `TCP_RXT_CONNDROPTIME` have no safe setter in the crates this
/// one uses, and this crate forbids unsafe code, so there the system's own limit holds.
#[cfg(not(target_os = "linux"))]
fn unacknowledged_limit(_socket: &SockRef<'_>, _limit: Duration) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::no_probe_count;

    /// Specification 49 §8 item 6: a Windows without a setting for the number of probes answers
    /// `WSAENOPROTOOPT` (10042) once the idle time and the interval are set, and keeps its own
    /// number; the connection goes on. Catches a connection that fails on such a Windows, and any
    /// other error let through, on any system.
    #[test]
    fn only_a_windows_without_a_probe_count_keeps_its_own() {
        assert_eq!(
            no_probe_count(&io::Error::from_raw_os_error(10_042)),
            cfg!(windows)
        );
        assert!(!no_probe_count(&io::Error::from_raw_os_error(10_022)));
        assert!(!no_probe_count(&io::Error::from(
            io::ErrorKind::PermissionDenied
        )));
    }
}
