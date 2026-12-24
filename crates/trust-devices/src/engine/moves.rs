//! The starts, stops and restarts that VS Code has ended and whose result no gather has read yet
//! (specification 25 §5.5). Until a gather has read it, the panel still holds the state from
//! before, and would show a restarted runtime as stopped for a moment.

use crate::controller::Transition;
use crate::request::HostTransition;

/// What one panel follows of them.
#[derive(Debug, Default)]
pub(super) struct Moves {
    /// What VS Code did at the last view.
    seen: Vec<HostTransition>,
    /// What has ended since, and no gather has started to read.
    ended: Vec<HostTransition>,
    /// What the gather that is out reads.
    read: Vec<HostTransition>,
}

impl Moves {
    /// Adds what has ended and is not read yet to `current`, what VS Code does now. Answers whether
    /// something has just ended, so that a gather has to read the new state.
    pub(super) fn follow(&mut self, current: &mut Vec<HostTransition>) -> bool {
        let moving = |step: &HostTransition, now: &[HostTransition]| {
            now.iter().any(|other| other.managed == step.managed)
        };
        let ended: Vec<HostTransition> = self
            .seen
            .iter()
            .filter(|step| !moving(step, current) && !is_told_by_vs_code(step))
            .cloned()
            .collect();
        self.seen.clone_from(current);
        for waiting in [&mut self.ended, &mut self.read] {
            waiting.retain(|step| !moving(step, current));
        }
        let any = !ended.is_empty();
        self.ended.extend(ended);
        current.extend(self.ended.iter().chain(&self.read).cloned());
        any
    }

    /// A gather has started: it reads the state after everything that has ended.
    pub(super) fn gather_started(&mut self) {
        self.read.append(&mut self.ended);
    }

    /// The gather that was out is the panel's state now.
    pub(super) fn gather_finished(&mut self) {
        self.read.clear();
    }
}

/// The stop of the simulator needs no gather: VS Code itself knows that its session has ended.
fn is_told_by_vs_code(step: &HostTransition) -> bool {
    step.managed.is_none() && step.step == Transition::Stopping
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restart(name: &str) -> HostTransition {
        HostTransition {
            managed: Some(name.to_owned()),
            step: Transition::Restarting,
        }
    }

    /// Specification 25 §5.5: a restart that VS Code has ended stays a restart until a gather that
    /// started after it has been read, so that the card never shows the state from before. Catches
    /// a panel that drops the restart at once, one that a gather of the old state ends, and one that
    /// never ends it.
    #[test]
    fn a_restart_ends_with_the_first_gather_after_it() {
        let mut moves = Moves::default();
        let mut now = vec![restart("line")];
        assert!(!moves.follow(&mut now), "it still runs");

        // A gather of the state from before is out when VS Code is done.
        moves.gather_started();
        let mut now = Vec::new();
        assert!(moves.follow(&mut now), "the new state has to be read");
        assert_eq!(now, vec![restart("line")]);
        moves.gather_finished();
        let mut now = Vec::new();
        assert!(!moves.follow(&mut now));
        assert_eq!(now, vec![restart("line")], "that gather read the old state");

        moves.gather_started();
        moves.gather_finished();
        let mut now = Vec::new();
        assert!(!moves.follow(&mut now));
        assert_eq!(now, Vec::new());
    }

    /// The stop of the simulator is VS Code's own knowledge: its card says `Stopped` at once.
    #[test]
    fn the_simulators_stop_waits_for_no_gather() {
        let mut moves = Moves::default();
        let stop = HostTransition {
            managed: None,
            step: Transition::Stopping,
        };
        moves.follow(&mut vec![stop]);
        let mut now = Vec::new();
        assert!(!moves.follow(&mut now));
        assert_eq!(now, Vec::new());
    }
}
