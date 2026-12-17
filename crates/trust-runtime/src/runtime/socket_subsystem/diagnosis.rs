//! The diagnosis of a socket block's link on this computer's network (specification 49 §8 item 4).
//! The portable core runs the steps and words them; this asks the network as a block's attempt
//! does: the operating system's resolver for a name, the route a UDP socket would take, which
//! sends nothing, and a test connection, closed at once. It takes the block's turn, so that the
//! test connection never overlaps the block's own attempts.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{BlockKind, LinkState};
use trust_runtime_core::sockets::diagnose::{diagnose, Block, Probe, Report, Resolution};
use trust_runtime_core::sockets::SocketAllowList;

use super::os_errors;
use super::traffic::TrafficStore;
use super::turn::{Testing, Turn};

/// The port a route is asked for, the discard service's: a UDP socket's connect sends nothing to
/// it, but takes a port.
const DISCARD_PORT: u16 = 9;

/// The diagnosis of the block whose link is `link`, as the scans last showed it in `traffic`,
/// whose `[runtime.sockets]` lists are `allow`, its steps run on the network now; none when no
/// block has that link. It first waits for the block's attempt that runs, if one does, which
/// ends within the block's `Timeout` (§4 item 1); then it takes as long as its steps, at most the
/// block's `Timeout` and what the operating system takes to find a route, while the block makes
/// no attempt.
#[must_use]
pub fn diagnose_link(
    traffic: &TrafficStore,
    link: &str,
    allow: &SocketAllowList,
) -> Option<Report> {
    let mut network = Network {
        start: Instant::now(),
    };
    diagnose_on(traffic, link, allow, &mut network)
}

/// [`diagnose_link`], its steps asking `network`, whose clock only times them. The block's turn
/// is held from before the link's view is read until the steps end.
fn diagnose_on(
    traffic: &TrafficStore,
    link: &str,
    allow: &SocketAllowList,
    network: &mut impl Probe,
) -> Option<Report> {
    let turn = traffic.turn(link);
    let testing = turn.as_deref().map(Turn::test);
    let mut block = traffic.link_view(link)?.diagnosed();
    if let Some(open) = testing.as_ref().and_then(Testing::open) {
        opened_since_the_scan(&mut block, open);
    }
    Some(diagnose(&block, allow, network))
}

/// `block`, whose connection to `reached` is open since `since`, in microseconds since 1970
/// (UTC), as the block's turn shows it: a client that the scan its link shows left connecting or
/// failed counts as open, with the counters as that scan left them (§8 item 4). A block that the
/// scan showed open stays as it showed it, and one switched off, or whose program stopped, too:
/// its connection closes.
fn opened_since_the_scan(block: &mut Block, (reached, since): (SocketAddrV4, u64)) {
    let not_open = matches!(block.state, Some(LinkState::Connecting | LinkState::Failed));
    if block.kind == BlockKind::TcpClient && not_open {
        block.state = Some(LinkState::Connected);
        block.open = Some((reached, since));
    }
}

/// This computer's network, as a diagnosis asks it.
struct Network {
    start: Instant,
}

impl Probe for Network {
    fn now_ms(&mut self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// The resolver blocks and cannot be stopped, so it runs on a thread of its own, as a block's
    /// does (§4 item 1); one that the name servers keep waiting ends when the resolver gives up,
    /// after the diagnosis.
    fn resolve(&mut self, name: &str, port: u16, within_ms: u64) -> Resolution {
        let (answer, answered) = mpsc::channel();
        let name = name.to_string();
        let asked = std::thread::Builder::new()
            .name("socket-diagnosis".into())
            .spawn(move || {
                let found = (name.as_str(), port)
                    .to_socket_addrs()
                    .map(Iterator::collect::<Vec<_>>);
                // The diagnosis may have stopped waiting for it.
                let _ = answer.send(found);
            });
        if let Err(error) = asked {
            return Resolution::Failed(error.to_string());
        }
        match answered.recv_timeout(Duration::from_millis(within_ms)) {
            Ok(Ok(found)) => Resolution::Found(
                found
                    .into_iter()
                    .filter_map(|address| match address {
                        SocketAddr::V4(address) => Some(*address.ip()),
                        SocketAddr::V6(_) => None,
                    })
                    .collect(),
            ),
            Ok(Err(error)) => Resolution::Failed(error.to_string()),
            Err(_) => Resolution::NoAnswer,
        }
    }

    fn route(&mut self, to: Ipv4Addr) -> Result<Ipv4Addr, Option<i32>> {
        let code = |error: std::io::Error| error.raw_os_error();
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(code)?;
        socket.connect((to, DISCARD_PORT)).map_err(code)?;
        match socket.local_addr().map_err(code)? {
            SocketAddr::V4(local) => Ok(*local.ip()),
            SocketAddr::V6(_) => Err(None),
        }
    }

    fn test(&mut self, to: SocketAddrV4, within_ms: u64, timeout: &str) -> Result<(), Failure> {
        let host = to.ip().to_string();
        // The attempt's time is up: an operating system takes no wait of 0.
        if within_ms == 0 {
            return Err(Failure::no_answer(&host, to.port(), timeout));
        }
        match TcpStream::connect_timeout(&SocketAddr::V4(to), Duration::from_millis(within_ms)) {
            // The test connection closes as it is dropped.
            Ok(_connection) => Ok(()),
            Err(error) => Err(os_errors::connect_failure(
                &error,
                &host,
                to.port(),
                timeout,
            )),
        }
    }
}

#[cfg(test)]
mod tests;
