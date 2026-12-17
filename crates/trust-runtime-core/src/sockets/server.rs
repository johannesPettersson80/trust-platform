//! The blocks of a program that listen on one address and port (specification 49 §5 item 1): which
//! of them a new client goes to, which link records the clients the port turns away, and how long
//! the port waits after it could not listen. The runtime listens once for these blocks and accepts
//! their clients; the rules are the same on every runtime (§10 item 3).

use alloc::vec::Vec;
use core::time::Duration;

/// A block enabled on the port.
#[derive(Debug, Clone)]
struct Member<B> {
    block: B,
    /// The block's `RetryTime`.
    retry: Duration,
    /// Whether the block serves a client.
    serving: bool,
    /// Whether the block serves one client only: it is not free again when its client is gone
    /// (specification 49 §14 item 8).
    once: bool,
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
                let serving = before
                    .iter()
                    .any(|member| member.block == block && member.serving);
                Member {
                    block,
                    retry,
                    serving,
                    once,
                }
            })
            .collect();
    }

    /// Gives a new client to the first block, in the order of the walk, that has no client, which
    /// serves it from now on: none when every block serves one, so that the client is closed at
    /// once and turned away.
    pub fn hand_over(&mut self) -> Option<&B> {
        let member = self.members.iter_mut().find(|member| !member.serving)?;
        member.serving = true;
        Some(&member.block)
    }

    /// The block's client is gone: the block is free for the next (§5 item 2), unless it serves
    /// one client only, which stays its own until the block leaves the port, so that the next
    /// client goes to another block (§14 item 8).
    pub fn free(&mut self, block: &B) {
        for member in &mut self.members {
            if member.block == *block && !member.once {
                member.serving = false;
            }
        }
    }

    /// Whether `block` is enabled on the port.
    #[must_use]
    pub fn contains(&self, block: &B) -> bool {
        self.members.iter().any(|member| member.block == *block)
    }

    /// The blocks enabled on the port, in the order of the walk: each shows the port's failure to
    /// listen unless it serves a client, and its listening again (§5 item 1).
    pub fn blocks(&self) -> impl Iterator<Item = &B> {
        self.members.iter().map(|member| &member.block)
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
