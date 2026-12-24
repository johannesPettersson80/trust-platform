//! The state of a runtime (specification 25 §5.1 and §5.5): its word, its colour, and what is wrong.

use trust_runtime_client::AuthFailure;

use crate::controller::Transition;
use crate::texts::graph as texts;
use crate::texts::states as words;
use crate::texts::story as sentences;
use crate::topology::{ManagedState, SimulatorState};
use crate::view::lifecycle::{Contact, Owner, Subject};
use crate::view::status::{ProgramState, RuntimeStatus};
use crate::view::story::Trouble;
use crate::view::types::Tone;

/// A runtime's state as its card and inspector show it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the runtime"
)]
pub(crate) struct State {
    /// The word.
    pub(crate) word: String,
    /// Its tone.
    pub(crate) tone: Tone,
    /// Whether its dot pulses: only while the runtime runs.
    pub(crate) live: bool,
    /// Whether the runtime itself says so.
    pub(crate) proven: bool,
    /// Whether the program runs.
    pub(crate) running: bool,
    /// Whether the program was started: it runs, is held, or stopped on a fault.
    pub(crate) started: bool,
    /// What is wrong, when something is.
    pub(crate) trouble: Option<Trouble>,
    /// What the state means here, when the word alone does not say it.
    pub(crate) about: Option<&'static str>,
}

impl State {
    /// Whether the runtime answers without saying what its program does.
    pub(super) fn is_unknown(&self) -> bool {
        self.word == texts::UNKNOWN
    }

    fn fixed(word: &str, tone: Tone) -> Self {
        Self {
            word: word.to_owned(),
            tone,
            live: false,
            proven: true,
            running: false,
            started: false,
            trouble: None,
            about: None,
        }
    }

    /// A state that nothing proves yet: never green.
    fn pending(word: &str) -> Self {
        Self {
            proven: false,
            ..Self::fixed(word, Tone::Neutral)
        }
    }

    fn running() -> Self {
        Self {
            live: true,
            running: true,
            started: true,
            ..Self::fixed(texts::RUNNING, Tone::Ok)
        }
    }

    fn stopped() -> Self {
        Self::fixed(texts::STOPPED, Tone::Neutral)
    }

    /// A runtime whose program state the panel cannot know, and why.
    fn unknown(word: &str, trouble: Trouble) -> Self {
        Self {
            tone: Tone::Warning,
            trouble: Some(trouble),
            ..Self::pending(word)
        }
    }

    fn fault(word: &str, trouble: Trouble) -> Self {
        Self {
            trouble: Some(trouble),
            ..Self::fixed(word, Tone::Error)
        }
    }

    /// The simulator that reported itself without a program state: its own word names its
    /// lifecycle, and a word about its connections comes from a program that runs.
    fn of_simulator(word: &str) -> Self {
        match word.trim().to_ascii_lowercase().as_str() {
            "stopped" => Self::stopped(),
            "pending" | "starting" | "" => Self::pending(texts::STARTING),
            "unknown" => Self::pending(texts::UNKNOWN),
            _ => Self::running(),
        }
    }
}

/// The state of a runtime (specification 25 §5.1, §5.5 and §6.5): the managed runtime's lifecycle,
/// the simulator's, why the runtime could not be asked, and the program state that its `status`
/// names. The states of its devices are not in it.
pub(crate) fn state(subject: &Subject<'_>) -> State {
    if let Some(step) = subject.transition {
        return match step {
            Transition::Stopping => State::pending(texts::STOPPING),
            // The start goes on by itself once the compiler is there.
            _ if subject.preparing_compiler => State {
                about: Some(sentences::PREPARING_COMPILER),
                ..State::pending(texts::PREPARING_COMPILER)
            },
            Transition::Starting => State::pending(texts::STARTING),
            Transition::Restarting => State::pending(texts::RESTARTING),
        };
    }
    match subject.owner {
        Owner::Managed(managed) => match managed.state {
            ManagedState::Stopped if subject.failed_start.is_some() => {
                return State::fault(words::DID_NOT_START, Trouble::NotStarted)
            }
            ManagedState::Stopped => return State::stopped(),
            ManagedState::Starting => return State::pending(texts::STARTING),
            ManagedState::Stopping => return State::pending(texts::STOPPING),
            ManagedState::Unavailable if managed.ports.is_some() => {
                return State::unknown(words::PORT_IN_USE, Trouble::NotStarted)
            }
            ManagedState::Unavailable => {
                return State::unknown(words::NO_ANSWER, Trouble::Unanswered)
            }
            // Its process runs; its `status` says whether its program does.
            ManagedState::Running => {
                return match subject.contact {
                    Contact::Answered(status) => of_program(status),
                    _ => State::running(),
                }
            }
        },
        Owner::Simulator if !subject.simulator_answered => {
            if subject.simulator_failed {
                return State::fault(words::DID_NOT_START, Trouble::NotStarted);
            }
            return match subject.simulator {
                SimulatorState::Running => State::running(),
                SimulatorState::Starting => State::pending(texts::STARTING),
                SimulatorState::NotStarted if subject.failed_start.is_some() => {
                    State::fault(words::DID_NOT_START, Trouble::NotStarted)
                }
                SimulatorState::NotStarted => {
                    let another = subject.simulates_another;
                    let about = another.then_some(sentences::SIMULATES_ANOTHER);
                    State {
                        about,
                        ..State::stopped()
                    }
                }
            };
        }
        Owner::Simulator | Owner::Session => {}
    }
    match subject.contact {
        Contact::AuthFailed(AuthFailure::Missing) => {
            State::unknown(words::LOGIN_REQUIRED, Trouble::TokenMissing)
        }
        Contact::AuthFailed(AuthFailure::Rejected) => {
            State::unknown(words::LOGIN_REQUIRED, Trouble::TokenRejected)
        }
        Contact::UnknownCertificate(certificate) => {
            State::unknown(words::NOT_TRUSTED, Trouble::UnknownCertificate(certificate))
        }
        Contact::Unreachable => State::unknown(words::NOT_REACHABLE, Trouble::Unreachable),
        Contact::Unanswered => State::unknown(words::NO_ANSWER, Trouble::Unanswered),
        Contact::Answered(status)
            if status.state.is_some() || subject.owner != Owner::Simulator =>
        {
            of_program(status)
        }
        Contact::Answered(_) | Contact::NotAsked | Contact::NoEndpoint => {
            if subject.owner == Owner::Simulator {
                return State::of_simulator(subject.own_word);
            }
            State {
                about: Some(if subject.announced {
                    sentences::ANNOUNCED
                } else if subject.endpoint.is_some() {
                    sentences::SEEN_BY_ANOTHER
                } else {
                    sentences::NO_ADDRESS
                }),
                ..State::pending(words::NOT_ASKED)
            }
        }
    }
}

/// The state that a runtime's `status` names.
fn of_program(status: &RuntimeStatus) -> State {
    match status.state {
        Some(ProgramState::Running) => State::running(),
        Some(ProgramState::Stopped) if status.has_no_program() => State {
            about: Some(sentences::NO_PROGRAM),
            ..State::fixed(crate::texts::controller::NO_PROGRAM, Tone::Neutral)
        },
        Some(ProgramState::Stopped) => State::stopped(),
        Some(ProgramState::Faulted) => State {
            started: true,
            ..State::fault(words::FAULT, Trouble::Faulted)
        },
        Some(ProgramState::Paused) => State {
            started: true,
            about: Some(if status.hold.is_some() {
                sentences::HELD
            } else {
                sentences::PAUSED
            }),
            ..State::fixed(texts::PAUSED, Tone::Warning)
        },
        Some(ProgramState::Ready) => State {
            about: Some(sentences::READY),
            ..State::fixed(texts::READY, Tone::Neutral)
        },
        Some(ProgramState::Boot) => State::pending(texts::STARTING),
        None => State {
            about: Some(sentences::STATE_NOT_REPORTED),
            ..State::pending(texts::UNKNOWN)
        },
    }
}
