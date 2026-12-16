//! A UDP socket's diagnosis (specification 49 §8 item 4): its `RemoteHost` and `RemotePort`
//! resolved, listed and routed as a client's `Host` and `Port` are, its `LocalHost` and
//! `LocalPort` listed as a server's are, no test connection, as UDP has none, and its own socket.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use core::net::SocketAddrV4;

use super::{listen_cause, listen_result, utc, Diagnosis, PollProbe, Step, StepKind};
use crate::sockets::udp::check_open;
use crate::sockets::SocketAllowList;

/// A UDP socket's result of the step `port`, which does not fail.
const NO_CONNECTION: &str = "not tested: UDP has no connection to try";

impl<P: PollProbe> Diagnosis<'_, P> {
    /// A UDP socket's steps before its own socket's, which end within its 5 s together (§6 item
    /// 3): `name` for a `RemoteHost` that is a name, `list` for its `LocalHost` and `LocalPort` and
    /// then for its `RemoteHost` and `RemotePort`, `route` to the addresses the list allows, and
    /// `port`, which tries nothing. The steps that test the network run only after a `list` that
    /// passed.
    pub(super) async fn udp(&mut self, local_host: &str, local_port: u16, allow: &SocketAllowList) {
        let listen = local_list(allow, local_host, local_port);
        let first = self.steps.len();
        let deadline = self.probe.now_ms().saturating_add(self.block.timeout_ms);
        let remote = self.block.remote.clone();
        let addresses = match remote.as_ref() {
            Some((host, port)) => self.addresses(host, *port, allow, deadline).await,
            None => None,
        };
        let listed = listen.is_ok();
        self.local_list(first, listen);
        if !listed {
            return;
        }
        match (remote, addresses) {
            (None, _) => {}
            (Some(_), None) => return,
            (Some(_), Some(addresses)) => {
                if self.routes(&addresses).await.is_empty() {
                    return;
                }
            }
        }
        self.passed(StepKind::Port, String::from(NO_CONNECTION), 0);
    }

    /// Puts `listen`, the part of the step `list` for the socket's `LocalHost` and `LocalPort`,
    /// before what the steps from `first` on give for its `RemoteHost` and `RemotePort`, or as the
    /// step `list` alone. A refusal of it gives the cause, as the first part of the step, unless
    /// the step `name` failed before it.
    fn local_list(&mut self, first: usize, listen: Result<String, (String, String)>) {
        let (text, ok, cause) = match listen {
            Ok(text) => (text, true, None),
            Err((text, cause)) => (text, false, Some(cause)),
        };
        match self.steps[first..]
            .iter()
            .position(|step| step.kind == StepKind::List)
        {
            Some(at) => {
                let step = &mut self.steps[first + at];
                step.result = format!("{text}; {}", step.result);
                step.ok &= ok;
            }
            None => self.steps.push(Step {
                kind: StepKind::List,
                result: text,
                ok,
                ms: 0,
            }),
        }
        if let Some(cause) = cause {
            let name_failed = self.steps[first..]
                .iter()
                .any(|step| step.kind == StepKind::Name && !step.ok);
            if !name_failed {
                self.cause = Some(cause);
            }
        }
    }

    /// The socket, open since `since` where it receives, at `local`'s port, with when bytes last
    /// went each way.
    pub(super) fn socket_open(&self, local: SocketAddrV4, since: u64) -> String {
        let local_host = self
            .block
            .target
            .as_ref()
            .map_or("", |(host, _)| host.as_str());
        let mut parts = vec![format!(
            "open since {} on {}",
            utc(since),
            place(local_host, local.port())
        )];
        parts.extend(self.last_bytes());
        parts.join(", ")
    }
}

/// The part of a UDP socket's step `list` for its `LocalHost` and `LocalPort`: a server's for a
/// port other than 0, and otherwise that it needs no entry (§3 item 3, §6 item 1).
///
/// # Errors
///
/// The refusal's §7 text, and the cause it gives.
fn local_list(
    allow: &SocketAllowList,
    local_host: &str,
    local_port: u16,
) -> Result<String, (String, String)> {
    if local_port != 0 {
        return listen_result(allow, local_host, local_port);
    }
    match check_open(allow, local_host, 0) {
        Ok(_) => Ok(String::from("LocalPort 0 needs no entry")),
        Err(failure) => Err((
            failure.text().to_string(),
            listen_cause(&failure, local_host, 0),
        )),
    }
}

/// Where a UDP socket receives, as its `Detail` and its events say it: `every interface, port
/// <port>` or `<LocalHost>, port <port>` (§8 item 2, §9).
pub(super) fn place(local_host: &str, port: u16) -> String {
    if local_host.is_empty() {
        format!("every interface, port {port}")
    } else {
        format!("{local_host}, port {port}")
    }
}
