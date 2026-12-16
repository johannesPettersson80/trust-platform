//! The sockets of a program's TCP blocks (specification 49 §10 item 2; specification 34 MEM-12 and
//! Appendix D.2). A program that holds `Comm.TcpClient` and `Comm.TcpServer` blocks takes a pool of
//! sockets from the network when it loads, as its I/O drivers take theirs: one for each block and
//! one more for a program with a server, at most what the chip file gives, each with 2 KiB buffers
//! each way. A block takes a socket of the pool when it is switched on and gives it back when it is
//! switched off.
//!
//! The network steps the blocks' connections in its poll, between the scans, as it steps the
//! drivers' links: the scan asks a [`BlockLink`] for a connection and takes what the connection did
//! since the scan before, and the network does the attempts, the lookups, the listening and the
//! moving of bytes. The rules of the block, its events, its traffic and its failures are the
//! portable core's, so a chip's block does what a computer's does, but for the speed, the memory and
//! the operating system's codes (§10 item 3).

mod adapter;
mod icmp;
mod link;

use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::net::{Ipv4Addr, SocketAddrV4};

use smoltcp::iface::{Context, SocketHandle, SocketSet};
use smoltcp::socket::{dns, raw, tcp};
use smoltcp::wire::{
    IpAddress, IpEndpoint, IpListenEndpoint, IpProtocol, IpVersion, Ipv4Address, Ipv4Cidr,
};
use trust_runtime_core::sockets::client::{Carried, Ends};
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::SocketAllowList;

use self::icmp::Unreachable;
use self::link::Link;
pub use self::link::Target;

/// Bytes of each of a block socket's buffers (§10 item 2).
pub const BLOCK_BYTES: usize = 2_048;

/// The first local port of the blocks' connections, the start of the dynamic ports (RFC 6335).
const FIRST_PORT: u16 = 49_152;

/// How many ICMP packets the network keeps for the blocks between two pumps, and their bytes: a
/// router's report holds the header of the segment it reports and eight bytes after it.
const ICMP_PACKETS: usize = 4;
const ICMP_BYTES: usize = ICMP_PACKETS * 128;

/// How long a socket that turned a client away may take to close in order before it is reset.
const TURN_AWAY_US: u64 = 2_000_000;

/// What the network has done when it steps the blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// The frames that arrived went through the stack: a reset that arrived has ended its socket.
    Ingress,
    /// The stack sent what it had to: a connection given up for silence has ended its socket.
    Egress,
}

/// What the network gives the blocks of one pump.
pub(crate) struct Env<'a> {
    /// The chip's address, none until it has one.
    pub(crate) address: Option<Ipv4Cidr>,
    /// Whether a gateway leads out of the chip's network.
    pub(crate) gateway: bool,
    /// The name servers of the address.
    pub(crate) name_servers: &'a [Ipv4Address],
    /// The chip's clock, in microseconds.
    pub(crate) now_us: u64,
    /// The time of day in microseconds since 1970, which the pieces of traffic carry.
    pub(crate) utc_us: u64,
}

/// What a pump of the blocks works with.
struct Pass<'a> {
    context: &'a mut Context,
    sockets: &'a mut SocketSet<'static>,
    /// The socket that looks the blocks' names up, which holds one query at a time.
    resolver: SocketHandle,
    /// What the routers reported since the last pump.
    unreachable: &'a [Unreachable],
    name_servers: &'a [Ipv4Address],
    address: Option<Ipv4Cidr>,
    gateway: bool,
    /// The local port of the next connection.
    next_port: &'a mut u16,
    now_us: u64,
    utc_us: u64,
    stage: Stage,
}

/// An address and port of the stack, which are IPv4 on this chip.
fn v4(endpoint: IpEndpoint) -> Option<SocketAddrV4> {
    match endpoint.addr {
        IpAddress::Ipv4(address) => Some(SocketAddrV4::new(address, endpoint.port)),
        #[allow(
            unreachable_patterns,
            reason = "another crate of a build may enable smoltcp's IPv6"
        )]
        _ => None,
    }
}

/// Who holds a socket of the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Free,
    /// A block's link.
    Link,
    /// It listens on a port whose every block has a client, to turn away the next one (§5 item 1).
    Spare,
}

struct Slot {
    handle: SocketHandle,
    owner: Owner,
}

/// The sockets of the pool, as a link finds them.
struct SetView<'a> {
    slots: &'a mut [Slot],
    allow: &'a SocketAllowList,
    /// The sockets the device has for blocks, which the text of `NoFreeSocket` gives.
    device_sockets: usize,
    cycle: u64,
}

impl SetView<'_> {
    /// Gives a link a socket that no block holds, one that turns clients away included.
    fn acquire(&mut self) -> Option<usize> {
        let slot = self
            .slots
            .iter()
            .position(|slot| slot.owner == Owner::Free)
            .or_else(|| {
                self.slots
                    .iter()
                    .position(|slot| slot.owner == Owner::Spare)
            })?;
        self.slots[slot].owner = Owner::Link;
        Some(slot)
    }

    fn release(&mut self, slot: usize) {
        self.slots[slot].owner = Owner::Free;
    }
}

/// A port that listens to turn clients away: its address, its port and the socket.
struct Spare {
    local: Option<Ipv4Addr>,
    port: u16,
    slot: usize,
    /// Since when the socket closes after it turned a client away.
    closing_since: Option<u64>,
}

/// A program's pool of sockets and its links.
struct Set {
    slots: Vec<Slot>,
    links: Vec<Rc<RefCell<Link>>>,
    allow: SocketAllowList,
    device_sockets: usize,
    cycle: u64,
    /// The time of day in microseconds since 1970 at the last pump, which the services read.
    utc_us: u64,
    /// What waits for the scan holds at most these bytes and pieces for each block (§8 item 3).
    limits: (usize, usize),
    spares: Vec<Spare>,
    /// The program ended: the sockets are reset, and given back at the next pump.
    retiring: bool,
}

impl Set {
    /// Steps each link, and the sockets that turn clients away.
    fn pump(&mut self, pass: &mut Pass<'_>) {
        // A link whose block is gone is stepped until it gave its socket back, and then dropped.
        self.links
            .retain(|link| Rc::strong_count(link) > 1 || link.borrow().holds_socket());
        let Self {
            slots,
            links,
            allow,
            device_sockets,
            cycle,
            ..
        } = self;
        let mut view = SetView {
            slots: slots.as_mut_slice(),
            allow,
            device_sockets: *device_sockets,
            cycle: *cycle,
        };
        for link in links.iter() {
            link.borrow_mut().step(&mut view, pass);
        }
        self.turn_away(pass);
    }

    /// The ports of the server blocks that have a client in every block, each with the address its
    /// blocks listen on and the number of its first block (§5 item 1).
    fn full_ports(&self) -> Vec<(Option<Ipv4Addr>, u16, usize)> {
        let mut ports: Vec<(Option<Ipv4Addr>, u16, usize, bool)> = Vec::new();
        for (index, link) in self.links.iter().enumerate() {
            let link = link.borrow();
            let Some(Target::Listen { local_host, port }) = &link.target else {
                continue;
            };
            let local = local_host.parse::<Ipv4Addr>().ok();
            let serving = link.is_open();
            match ports
                .iter_mut()
                .find(|(address, listened, ..)| *address == local && listened == port)
            {
                Some(entry) => entry.3 &= serving,
                None => ports.push((local, *port, index, serving)),
            }
        }
        ports
            .into_iter()
            .filter(|entry| entry.3)
            .map(|(local, port, first, _)| (local, port, first))
            .collect()
    }

    /// While every block on a port has a client, a socket that no block holds listens on the port
    /// and turns away the next client: it accepts it, closes it at once and records it in the
    /// first block's link (§5 item 1, §10 item 2). A port that finds no such socket listens on none,
    /// and the stack refuses its next client with a reset.
    fn turn_away(&mut self, pass: &mut Pass<'_>) {
        let wanted = self.full_ports();
        let mut spares = core::mem::take(&mut self.spares);
        // A socket that a block took, or a port that no longer needs it, stops turning away.
        spares.retain(|spare| {
            let ours = self.slots[spare.slot].owner == Owner::Spare;
            let needed = wanted
                .iter()
                .any(|(local, port, _)| *local == spare.local && *port == spare.port);
            if ours && !needed {
                pass.sockets
                    .get_mut::<tcp::Socket>(self.slots[spare.slot].handle)
                    .abort();
                self.slots[spare.slot].owner = Owner::Free;
            }
            ours && needed
        });
        for (local, port, first) in wanted {
            let index = if let Some(index) = spares
                .iter()
                .position(|spare| spare.local == local && spare.port == port)
            {
                index
            } else {
                let Some(slot) = self.slots.iter().position(|slot| slot.owner == Owner::Free)
                else {
                    continue;
                };
                self.slots[slot].owner = Owner::Spare;
                spares.push(Spare {
                    local,
                    port,
                    slot,
                    closing_since: None,
                });
                spares.len() - 1
            };
            self.step_spare(&mut spares[index], first, pass);
        }
        self.spares = spares;
    }

    /// One pump of the socket that turns clients away from a port, whose first block is the link
    /// `first`.
    fn step_spare(&self, spare: &mut Spare, first: usize, pass: &mut Pass<'_>) {
        let socket = pass
            .sockets
            .get_mut::<tcp::Socket>(self.slots[spare.slot].handle);
        match socket.state() {
            tcp::State::Closed => {
                spare.closing_since = None;
                let endpoint = IpListenEndpoint {
                    addr: spare.local.map(IpAddress::Ipv4),
                    port: spare.port,
                };
                let _ = socket.listen(endpoint);
            }
            tcp::State::Listen | tcp::State::SynReceived => {}
            tcp::State::Established | tcp::State::CloseWait if spare.closing_since.is_none() => {
                let ends = socket.remote_endpoint().and_then(v4).map(|peer| Ends {
                    local: socket.local_endpoint().and_then(v4),
                    peer,
                });
                socket.close();
                spare.closing_since = Some(pass.now_us);
                if let Some(ends) = ends {
                    self.links[first]
                        .borrow_mut()
                        .turned_away(ends, pass.utc_us);
                }
            }
            _ => {
                // The client's end of the close is late, or it is in the last wait of the stack:
                // the socket is reset so that the port listens again.
                let since = *spare.closing_since.get_or_insert(pass.now_us);
                if pass.now_us.saturating_sub(since) >= TURN_AWAY_US
                    || socket.state() == tcp::State::TimeWait
                {
                    socket.abort();
                }
            }
        }
    }

    /// The sockets of the pool are reset and given back when the program ended: `true` once they
    /// are gone.
    fn retire(&mut self, sockets: &mut SocketSet<'static>) -> bool {
        if !self.retiring {
            self.retiring = true;
            for slot in &self.slots {
                sockets.get_mut::<tcp::Socket>(slot.handle).abort();
            }
            return false;
        }
        for slot in &self.slots {
            sockets.remove(slot.handle);
        }
        true
    }
}

/// A program's sockets for its TCP blocks, which the program holds for as long as it runs. Its
/// links are the blocks' connections; the network steps them in its poll.
#[derive(Clone)]
pub struct BlockSockets(Rc<RefCell<Set>>);

impl BlockSockets {
    /// A link for the next block of the program, in the order of the walk, whose attempts follow
    /// `timing`. Its connection is idle until the block asks for one.
    #[must_use]
    pub fn link(&self, timing: Timing) -> BlockLink {
        let mut set = self.0.borrow_mut();
        let link = Rc::new(RefCell::new(Link::new(timing, set.limits)));
        set.links.push(Rc::clone(&link));
        BlockLink(link)
    }

    /// Sets the lists of what the blocks may reach and serve (§3), which each attempt reads.
    pub fn set_allow(&self, allow: SocketAllowList) {
        self.0.borrow_mut().allow = allow;
    }

    /// Sets the number of the scan the traffic's pieces belong to (§8 item 3).
    pub fn set_cycle(&self, cycle: u64) {
        self.0.borrow_mut().cycle = cycle;
    }

    /// How many sockets the pool holds.
    #[must_use]
    pub fn sockets(&self) -> usize {
        self.0.borrow().slots.len()
    }

    /// The time of day in microseconds since 1970 at the network's last pump, or the time since the
    /// chip started while its clock is not set.
    #[must_use]
    pub fn utc_us(&self) -> u64 {
        self.0.borrow().utc_us
    }
}

/// One block's connection, which the block's scan orders and reads. Dropping it closes the
/// connection, and the socket goes back to the pool once it is closed.
pub struct BlockLink(Rc<RefCell<Link>>);

impl Drop for BlockLink {
    fn drop(&mut self) {
        if let Ok(mut link) = self.0.try_borrow_mut() {
            let _ = link.close();
        }
    }
}

impl BlockLink {
    /// Connects to `host` and `port` from now on, with the attempts of `timing`: an attempt that
    /// fails is made again `RetryTime` later (§4 item 1). Another address ends the connection
    /// first.
    pub fn connect(&self, host: &str, port: u16, timing: Timing) {
        let target = Target::Connect {
            host: host.into(),
            port,
        };
        self.0.borrow_mut().order(target, timing);
    }

    /// Serves a client on `local_host`, empty for every interface, and `port` from now on (§5).
    pub fn listen(&self, local_host: &str, port: u16, timing: Timing) {
        let target = Target::Listen {
            local_host: local_host.into(),
            port,
        };
        self.0.borrow_mut().order(target, timing);
    }

    /// The timing of the block's attempts, when only that changed.
    pub fn set_timing(&self, timing: Timing) {
        self.0.borrow_mut().set_timing(timing);
    }

    /// Ends the connection and gives what it did since the scan last took it (§8 items 2 and 3).
    #[must_use]
    pub fn close(&self) -> Last {
        self.0.borrow_mut().close()
    }

    /// Takes the send `id`, whose `bytes` go to the network over the next pumps; nothing happens
    /// without an open connection.
    pub fn send(&self, id: u32, bytes: Vec<u8>) {
        self.0.borrow_mut().send(id, bytes);
    }

    /// The bytes the open connection, or the last one, carried each way so far.
    #[must_use]
    pub fn carried(&self) -> Carried {
        self.0.borrow().carried()
    }

    /// Whether a connection is open, which a send can reach.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.0.borrow().is_open()
    }

    /// What the connection did since the last call, in order: its events, its bytes and, for a
    /// server's first block, the clients its port turned away (§8 items 2 and 3).
    #[must_use]
    pub fn take_happened(&self) -> Vec<Happened> {
        self.0.borrow_mut().take_happened()
    }

    /// Whether what waits for the scan holds what the block's traffic keeps (§8 item 3).
    #[must_use]
    pub fn waiting_full(&self) -> bool {
        self.0.borrow().waiting_full()
    }

    /// Offers the bytes that arrived, at most `limit`, in order, to `deliver`, and drops those it
    /// took, all of them when it gives true: how many.
    pub fn receive(&self, limit: usize, deliver: impl FnOnce(&[u8]) -> bool) -> usize {
        self.0.borrow_mut().receive(limit, deliver)
    }
}

/// The pools of the programs' sockets, with the sockets they share: the one that looks names up and
/// the one that learns of a router's unreachable reports.
pub(crate) struct Blocks {
    sets: Vec<Rc<RefCell<Set>>>,
    resolver: Option<SocketHandle>,
    icmp: Option<SocketHandle>,
    next_port: u16,
}

impl Blocks {
    /// No pools yet; the local ports start at an offset from `random_seed`, so that a chip that
    /// resets does not reuse the ports of its connections before the reset at once.
    pub(crate) fn new(random_seed: u64) -> Self {
        let span = u64::from(u16::MAX - FIRST_PORT) + 1;
        Self {
            sets: Vec::new(),
            resolver: None,
            icmp: None,
            next_port: FIRST_PORT + u16::try_from(random_seed.rotate_left(17) % span).unwrap_or(0),
        }
    }

    /// A pool of `pool` sockets for a program's blocks, of the `device_sockets` that the device has
    /// for them, whose blocks keep at most `limits` bytes and pieces of traffic (§8 item 3).
    pub(crate) fn add(
        &mut self,
        sockets: &mut SocketSet<'static>,
        pool: usize,
        device_sockets: usize,
        limits: (usize, usize),
    ) -> BlockSockets {
        if self.resolver.is_none() {
            self.resolver = Some(sockets.add(dns::Socket::new(&[], vec![None])));
        }
        if self.icmp.is_none() {
            let reports = raw::PacketBuffer::new(
                vec![raw::PacketMetadata::EMPTY; ICMP_PACKETS],
                vec![0; ICMP_BYTES],
            );
            let nothing = raw::PacketBuffer::new(vec![raw::PacketMetadata::EMPTY; 1], vec![0; 1]);
            self.icmp = Some(sockets.add(raw::Socket::new(
                Some(IpVersion::Ipv4),
                Some(IpProtocol::Icmp),
                reports,
                nothing,
            )));
        }
        let slots = (0..pool)
            .map(|_| {
                let mut socket = tcp::Socket::new(
                    tcp::SocketBuffer::new(vec![0; BLOCK_BYTES]),
                    tcp::SocketBuffer::new(vec![0; BLOCK_BYTES]),
                );
                socket.set_nagle_enabled(false);
                socket.set_ack_delay(None);
                Slot {
                    handle: sockets.add(socket),
                    owner: Owner::Free,
                }
            })
            .collect();
        let set = Rc::new(RefCell::new(Set {
            slots,
            links: Vec::new(),
            allow: SocketAllowList::default(),
            device_sockets,
            cycle: 0,
            utc_us: 0,
            limits,
            spares: Vec::new(),
            retiring: false,
        }));
        self.sets.push(Rc::clone(&set));
        BlockSockets(set)
    }

    /// Steps the connections of every program's blocks, which `env` and `stage` say what the network
    /// has done for; a program that ended gives its sockets back.
    pub(crate) fn pump(
        &mut self,
        context: &mut Context,
        sockets: &mut SocketSet<'static>,
        env: &Env<'_>,
        stage: Stage,
    ) {
        self.sets
            .retain(|set| Rc::strong_count(set) > 1 || !set.borrow_mut().retire(sockets));
        let (Some(resolver), Some(icmp)) = (self.resolver, self.icmp) else {
            return;
        };
        let mut reports = Vec::new();
        let socket = sockets.get_mut::<raw::Socket>(icmp);
        while let Ok(packet) = socket.recv() {
            reports.extend(icmp::parse(packet));
        }
        let mut pass = Pass {
            context,
            sockets,
            resolver,
            unreachable: &reports,
            name_servers: env.name_servers,
            address: env.address,
            gateway: env.gateway,
            next_port: &mut self.next_port,
            now_us: env.now_us,
            utc_us: env.utc_us,
            stage,
        };
        for set in &self.sets {
            let mut set = set.borrow_mut();
            set.utc_us = env.utc_us;
            if !set.retiring {
                set.pump(&mut pass);
            }
        }
    }

    /// When the blocks next have work of their own, in microseconds on the chip's clock: an attempt
    /// that is due or a deadline that comes.
    pub(crate) fn due_us(&self) -> Option<u64> {
        self.sets
            .iter()
            .flat_map(|set| {
                set.borrow()
                    .links
                    .iter()
                    .filter_map(|link| link.borrow().due_us())
                    .collect::<Vec<_>>()
            })
            .min()
    }
}
