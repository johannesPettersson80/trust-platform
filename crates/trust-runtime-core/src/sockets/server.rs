//! The blocks of a program that listen on one address and port (specification 49 §5 item 1): which
//! of them a new client goes to, which link records the clients the port turns away, and how long
//! the port waits after it could not listen. The runtime listens once for these blocks and accepts
//! their clients; the rules are the same on every runtime (§10 item 3).

use alloc::vec::Vec;
use core::time::Duration;

/// What becomes of a new client (§5 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewClient<B> {
    /// The block serves it from now on.
    Served(B),
    /// No block is free, but the client of one has left: the new client waits until that block has
    /// taken the last bytes of the one before.
    Waits,
    /// The clients of all blocks are connected still: the port turns the new one away.
    TurnedAway,
}

/// The place that a block has for its client (§5 items 1 and 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The next client is the block's.
    Free,
    /// The block's client is connected.
    Serving,
    /// The block's client has left, and the block has yet to take the last of its bytes.
    Left,
}

/// A block enabled on the port.
#[derive(Debug, Clone)]
struct Member<B> {
    block: B,
    /// The block's `RetryTime`.
    retry: Duration,
    /// The block's place for its client.
    place: Place,
    /// Whether the block has had a client since it was enabled on the port.
    served: bool,
    /// Whether the block serves one client only (specification 49 §14 item 8).
    once: bool,
}

impl<B> Member<B> {
    /// Whether the block still follows its port, for a client and for what the port does. A block
    /// that serves one client only is that client's from it on, also once it is gone (§14 item 2).
    const fn follows(&self) -> bool {
        !(self.once && self.served)
    }
}

/// The blocks enabled on one address and port, in the order of the walk (§5 item 1), each named
/// by a `B` of the runtime's choosing.
#[derive(Debug, Clone)]
pub struct Port<B> {
    members: Vec<Member<B>>,
}

impl<B> Default for Port<B> {
    fn default() -> Self {
        Self {
            members: Vec::new(),
        }
    }
}

impl<B: PartialEq> Port<B> {
    /// Sets the blocks enabled on the port, in the order of the walk, each with its `RetryTime` and
    /// whether it serves one client only. A block that stays keeps its client; a block that left
    /// no longer has one.
    pub fn set(&mut self, blocks: impl IntoIterator<Item = (B, Duration, bool)>) {
        let before = core::mem::take(&mut self.members);
        self.members = blocks
            .into_iter()
            .map(|(block, retry, once)| {
                let (place, served) = before
                    .iter()
                    .find(|member| member.block == block)
                    .map_or((Place::Free, false), |member| (member.place, member.served));
                Member {
                    block,
                    retry,
                    place,
                    served,
                    once,
                }
            })
            .collect();
    }

    /// Gives a new client to the first block, in the order of the walk, that is free, which serves it
    /// from now on. With no such block the client waits when another's has left, and is turned away
    /// when all of them are connected still.
    pub fn hand_over(&mut self) -> NewClient<&B> {
        let waits = self
            .members
            .iter()
            .any(|member| member.place == Place::Left && member.follows());
        let free = self
            .members
            .iter_mut()
            .find(|member| member.place == Place::Free && member.follows());
        match free {
            Some(member) => {
                member.place = Place::Serving;
                member.served = true;
                NewClient::Served(&member.block)
            }
            None if waits => NewClient::Waits,
            None => NewClient::TurnedAway,
        }
    }

    /// The block's client has left: whether the block follows the port again, which gives it the
    /// next client once it is [free](Self::free) (§5 items 1 and 2). A block that serves one client
    /// only does not, until it leaves the port and comes back, so that the next client goes to
    /// another block (§14 item 8).
    pub fn left(&mut self, block: &B) -> bool {
        self.member(block).is_some_and(|member| {
            member.place = Place::Left;
            member.follows()
        })
    }

    /// The block has taken the last bytes of the client that left: the next client is its (§5 item
    /// 1).
    pub fn free(&mut self, block: &B) {
        if let Some(member) = self.member(block) {
            member.place = Place::Free;
        }
    }

    fn member(&mut self, block: &B) -> Option<&mut Member<B>> {
        self.members
            .iter_mut()
            .find(|member| member.block == *block)
    }

    /// The blocks enabled on the port, in the order of the walk.
    pub fn blocks(&self) -> impl Iterator<Item = &B> {
        self.members.iter().map(|member| &member.block)
    }

    /// The blocks that follow the port, in the order of the walk: each shows the port's failure to
    /// listen unless it serves a client, and its listening again (§5 item 1). A block that serves
    /// one client only follows it until it has had that client (§14 item 2).
    pub fn followers(&self) -> impl Iterator<Item = &B> {
        self.members
            .iter()
            .filter(|member| member.follows())
            .map(|member| &member.block)
    }

    /// The block whose link records the clients the port turns away: the first, in the order of
    /// the walk (§5 item 1, §8 item 2).
    #[must_use]
    pub fn recorder(&self) -> Option<&B> {
        self.members.first().map(|member| &member.block)
    }

    /// How long the port waits after it could not listen: the shortest `RetryTime` of its blocks,
    /// so that no block waits longer than its own. None when no block is enabled on the port.
    #[must_use]
    pub fn retry(&self) -> Option<Duration> {
        self.members.iter().map(|member| member.retry).min()
    }

    /// Whether no block is enabled on the port, so that the runtime stops listening on it.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }
}

#[cfg(test)]
mod tests;
