//! The lookup of a host name for a block (specification 49 §3 item 2, §10 item 2): a TCP block's
//! attempt, a UDP socket's send and the name step of a diagnosis all ask the network's one resolver
//! socket, which holds one query at a time, so a lookup waits while another block's query runs.

use alloc::vec::Vec;
use core::net::Ipv4Addr;

use smoltcp::iface::{SocketHandle, SocketSet};
use smoltcp::socket::dns;
use smoltcp::wire::{DnsQueryType, IpAddress};

use super::Pass;

/// What a lookup found out so far.
pub(super) enum Looked {
    /// No answer yet: the name servers have not answered, or another block's query holds the
    /// resolver.
    Pending,
    /// The name resolves to these IPv4 addresses, in the order the name servers gave them.
    Found(Vec<Ipv4Addr>),
    /// The name does not resolve, for the reason the text gives.
    Failed(&'static str),
}

/// The reason of a name that no name server is set for.
pub(super) const NO_SERVER: &str = "the device has no name server";
/// The reason of a name that the name servers could not resolve.
const REFUSED: &str = "the name servers could not resolve it";
/// The reason of a name that resolves to no IPv4 address.
const NO_ADDRESS: &str = "no IPv4 address";

/// The query of one name, started once the resolver is free.
#[derive(Default)]
pub(super) struct Lookup {
    query: Option<dns::QueryHandle>,
}

impl Lookup {
    /// Goes on with the lookup of `name`: starts its query when the resolver is free, and takes the
    /// answer once the name servers gave it.
    pub(super) fn poll(&mut self, name: &str, pass: &mut Pass<'_>) -> Looked {
        let resolver = pass.sockets.get_mut::<dns::Socket>(pass.resolver);
        let query = if let Some(query) = self.query {
            query
        } else {
            if pass.name_servers.is_empty() {
                return Looked::Failed(NO_SERVER);
            }
            let servers: Vec<IpAddress> = pass
                .name_servers
                .iter()
                .map(|server| IpAddress::Ipv4(*server))
                .collect();
            resolver.update_servers(&servers);
            match resolver.start_query(&mut *pass.context, name, DnsQueryType::A) {
                Ok(query) => query,
                // Another block's query is under way: one query at a time (§10 item 2).
                Err(dns::StartQueryError::NoFreeSlot) => return Looked::Pending,
                Err(_) => return Looked::Failed(REFUSED),
            }
        };
        match resolver.get_query_result(query) {
            Err(dns::GetQueryResultError::Pending) => {
                self.query = Some(query);
                Looked::Pending
            }
            Err(dns::GetQueryResultError::Failed) => {
                self.query = None;
                Looked::Failed(REFUSED)
            }
            Ok(found) => {
                self.query = None;
                let addresses: Vec<Ipv4Addr> = found
                    .iter()
                    .filter_map(|address| match address {
                        IpAddress::Ipv4(address) => Some(*address),
                        #[allow(
                            unreachable_patterns,
                            reason = "another crate of a build may enable smoltcp's IPv6"
                        )]
                        _ => None,
                    })
                    .collect();
                if addresses.is_empty() {
                    Looked::Failed(NO_ADDRESS)
                } else {
                    Looked::Found(addresses)
                }
            }
        }
    }

    /// Ends the lookup that is under way, which frees the resolver's one query.
    pub(super) fn cancel(&mut self, sockets: &mut SocketSet<'static>, resolver: SocketHandle) {
        if let Some(query) = self.query.take() {
            sockets.get_mut::<dns::Socket>(resolver).cancel_query(query);
        }
    }
}
