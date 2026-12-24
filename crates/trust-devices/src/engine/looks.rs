//! What this computer sees by itself while a panel is open (specification 25 §2): its USB ports, and the
//! runtimes and boards that announce themselves in its networks. A look reads what the operating system lists
//! and listens for announcements. It opens no port, signs in nowhere, and asks no address but that of a board
//! whose USB cable is this computer's own network.

use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use trust_runtime::discovery::interface_addresses;
use trust_runtime::search::{
    joined, FoundDevice, SearchHost, SearchRegistry, SearchRequest, SearchState, SourceId,
};

use super::lock;

/// How long after one look at the USB ports the next one starts: a board that is plugged in shows up soon.
const USB_EVERY: Duration = Duration::from_secs(3);
/// The same for the announcements of runtimes.
const RUNTIMES_EVERY: Duration = Duration::from_secs(30);
/// How often this computer's own addresses are read.
const ADDRESSES_EVERY: Duration = Duration::from_secs(5);
/// How long a look at the network listens, in milliseconds.
const LISTEN_MS: u64 = 3_000;

/// The looks of this process, which its panels share.
#[derive(Debug, Default)]
pub(super) struct Looks {
    registry: SearchRegistry,
    state: Mutex<State>,
}

/// What this computer sees.
#[derive(Debug, Clone, Default)]
pub(super) struct Seen {
    /// The devices.
    pub(super) devices: Vec<FoundDevice>,
    /// This computer's own addresses.
    pub(super) own: Vec<IpAddr>,
}

#[derive(Debug, Default)]
struct State {
    own: Vec<IpAddr>,
    own_read: Option<Instant>,
    usb: Look,
    runtimes: Look,
    computers: Look,
    /// What a test sees in place of this computer's own ports and networks.
    #[cfg(test)]
    pretended: Option<Seen>,
}

/// One look, taken again and again.
#[derive(Debug, Default)]
struct Look {
    /// The one that is out.
    out: Option<String>,
    /// What it has found so far.
    so_far: Vec<FoundDevice>,
    /// When the last one ended, and what it found.
    ended: Option<Instant>,
    last: Vec<FoundDevice>,
    /// What the one before it found.
    before: Vec<FoundDevice>,
}

impl Looks {
    /// What this computer sees now. Looks that are due start on threads of their own, and nothing waits for
    /// them.
    pub(super) fn seen(&self, now: Instant) -> Seen {
        let mut state = lock(&self.state);
        #[cfg(test)]
        if let Some(pretended) = &state.pretended {
            return pretended.clone();
        }
        let due = |last: Option<Instant>, every: Duration| {
            last.is_none_or(|at| now.saturating_duration_since(at) >= every)
        };
        if due(state.own_read, ADDRESSES_EVERY) {
            state.own_read = Some(now);
            let mut own = interface_addresses();
            own.sort_unstable();
            if own != state.own {
                // Another network: what the old one held goes with the next look.
                state.own = own;
                state.runtimes.start_over();
                state.computers.start_over();
            }
        }
        let State {
            usb,
            runtimes,
            computers,
            ..
        } = &mut *state;
        for (look, every, kinds, listen_ms) in [
            (
                &mut *usb,
                Some(USB_EVERY),
                vec![SourceId::Usb, SourceId::Serial],
                None,
            ),
            (
                &mut *runtimes,
                Some(RUNTIMES_EVERY),
                vec![SourceId::TrustRuntime],
                Some(LISTEN_MS),
            ),
            (
                &mut *computers,
                None,
                vec![SourceId::Computer],
                Some(LISTEN_MS),
            ),
        ] {
            look.follow(&self.registry, now);
            let is_due = match every {
                Some(every) => due(look.ended, every),
                None => look.ended.is_none(),
            };
            if look.out.is_none() && is_due {
                look.start(&self.registry, now, kinds, listen_ms);
            }
        }
        // A port is there or not. An announcement can miss one look, so the look before it counts too.
        let devices = joined(
            usb.last
                .iter()
                .chain(&runtimes.last)
                .chain(&runtimes.so_far)
                .chain(&runtimes.before)
                .chain(&computers.last)
                .chain(&computers.so_far),
        );
        Seen {
            devices,
            own: state.own.clone(),
        }
    }
}

impl Look {
    fn start(
        &mut self,
        registry: &SearchRegistry,
        now: Instant,
        kinds: Vec<SourceId>,
        listen_ms: Option<u64>,
    ) {
        let request = SearchRequest {
            only: Some(kinds),
            deadline_ms: listen_ms,
            ..SearchRequest::default()
        };
        self.out = registry.start(request, SearchHost::ThisHost).ok();
        if self.out.is_none() {
            self.ended = Some(now);
        }
    }

    /// Reads how the one that is out stands.
    fn follow(&mut self, registry: &SearchRegistry, now: Instant) {
        let Some(id) = &self.out else {
            return;
        };
        match registry.status(id, None) {
            Ok(status) if status.state == SearchState::Running => {
                self.so_far = status.devices;
                return;
            }
            Ok(status) => {
                self.before = std::mem::replace(&mut self.last, status.devices);
            }
            Err(_) => {}
        }
        self.so_far.clear();
        self.out = None;
        self.ended = Some(now);
    }

    /// Looks again at once; what was seen stays until that look has ended.
    fn start_over(&mut self) {
        self.before.clear();
        self.out = None;
        self.ended = None;
    }
}

#[cfg(test)]
impl Looks {
    /// Sees `seen` from now on, whatever this computer's ports and networks hold.
    pub(super) fn pretend(&self, seen: Seen) {
        lock(&self.state).pretended = Some(seen);
    }
}
