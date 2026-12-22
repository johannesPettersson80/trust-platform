//! A search inside a runtime (specification 25 §2; specification 11, "One search"), followed by a thread
//! of its own until it ends: a runtime may answer slowly, and no request of the panel waits for it. Each
//! question takes a connection of its own, since a chip serves one client at a time and the panel asks it
//! for more than this.

use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};
use trust_runtime_client::{ControlClient, ControlEndpoint, ControlError, RESPONSE_LINE_LIMIT};

use crate::engine::lock;
use crate::found::Status;
use crate::request::Token;
use crate::texts::search as texts;

/// How long one question may wait for its answer.
const QUESTION_TIMEOUT: Duration = Duration::from_secs(2);
/// How often the runtime is asked how its search stands.
const EVERY: Duration = Duration::from_millis(500);
/// How many questions in a row may stay without an answer before the runtime counts as gone.
const MOST_MISSES: usize = 3;

/// The runtime that a search runs in.
#[derive(Debug, Clone)]
pub(super) struct Reach {
    /// Its name on the canvas.
    pub(super) name: String,
    /// Its control endpoint.
    pub(super) endpoint: String,
    /// The token that VS Code keeps for it.
    pub(super) token: Option<Token>,
}

impl Reach {
    fn ask(&self, kind: &str, params: Value) -> Result<Value, Failure> {
        let endpoint = ControlEndpoint::parse(&self.endpoint).ok_or(Failure::NoAddress)?;
        let token = self.token.as_ref().map(Token::secret);
        let mut client = ControlClient::connect(&endpoint, token, QUESTION_TIMEOUT)
            .map_err(Failure::Control)?
            .with_response_limit(RESPONSE_LINE_LIMIT);
        client
            .request(kind, Some(params))
            .map_err(Failure::Control)
    }
}

/// Why a question has no answer.
#[derive(Debug)]
enum Failure {
    NoAddress,
    Control(ControlError),
}

impl Failure {
    /// Whether the runtime answered and refused, so that asking again changes nothing.
    fn is_refusal(&self) -> bool {
        matches!(
            self,
            Self::NoAddress | Self::Control(ControlError::Refused { .. })
        )
    }

    /// What the shelf says of it.
    fn words(&self, runtime: &str) -> String {
        match self {
            Self::NoAddress => texts::RUNTIME_GONE.to_owned(),
            Self::Control(error) if error.auth_failure().is_some() => texts::wants_token(runtime),
            // A runtime older than this search does not know the question (specification 34 TARGET-05).
            Self::Control(ControlError::Refused { error, .. })
                if error.starts_with("unsupported request") =>
            {
                texts::too_old(runtime)
            }
            Self::Control(ControlError::Refused { error, .. }) => texts::refused(runtime, error),
            Self::Control(_) => texts::no_answer(runtime),
        }
    }
}

/// What the panel wants of a search that runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Wish {
    /// That it goes on.
    #[default]
    GoOn,
    /// That it ends, and that what it found stays.
    Cancel,
    /// That it ends, and nobody looks at it any more.
    Forget,
}

/// How a search inside a runtime stands, as its thread last heard.
#[derive(Debug, Default)]
pub(super) struct Follower {
    state: Mutex<State>,
    wished: Condvar,
}

#[derive(Debug, Default)]
struct State {
    wish: Wish,
    status: Status,
    error: Option<String>,
}

impl Follower {
    /// Starts the search `params` in `runtime` and follows it.
    pub(super) fn start(runtime: Reach, params: Value) -> Arc<Self> {
        let follower = Arc::new(Self::default());
        let own = Arc::clone(&follower);
        let spawned = thread::Builder::new()
            .name("devices-search".to_owned())
            .spawn(move || own.follow(&runtime, params));
        if spawned.is_err() {
            follower.fail(texts::NOT_STARTED.to_owned());
        }
        follower
    }

    /// How it stands, and why it could not go on.
    pub(super) fn stands(&self) -> (Status, Option<String>) {
        let state = lock(&self.state);
        (state.status.clone(), state.error.clone())
    }

    /// Says what the panel wants of it from now on.
    pub(super) fn wish(&self, wish: Wish) {
        lock(&self.state).wish = wish;
        self.wished.notify_all();
    }

    fn fail(&self, error: String) {
        lock(&self.state).error = Some(error);
    }

    /// Waits for the next question, or until the panel wants something other than `known`.
    fn wait(&self, known: Wish) -> Wish {
        let state = lock(&self.state);
        let (state, _) = self
            .wished
            .wait_timeout_while(state, EVERY, |state| state.wish == known)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.wish
    }

    fn follow(&self, runtime: &Reach, params: Value) {
        let search = match runtime.ask("comm.search.start", params) {
            Ok(answer) => match answer["search_id"].as_str() {
                Some(id) => json!({ "search_id": id }),
                None => return self.fail(texts::no_answer(&runtime.name)),
            },
            Err(failure) => return self.fail(failure.words(&runtime.name)),
        };
        let mut wish = Wish::GoOn;
        let mut misses = 0;
        loop {
            let wanted = self.wait(wish);
            if wanted != wish {
                wish = wanted;
                // One that cannot be told ends at its own deadline.
                let _ = runtime.ask("comm.search.cancel", search.clone());
            }
            if wish == Wish::Forget {
                return;
            }
            match runtime.ask("comm.search.status", search.clone()) {
                Ok(answer) => {
                    misses = 0;
                    let status = Status::read(&answer);
                    let ended = !status.running();
                    lock(&self.state).status = status;
                    if ended {
                        return;
                    }
                }
                Err(failure) => {
                    misses += 1;
                    if failure.is_refusal() || misses == MOST_MISSES {
                        return self.fail(failure.words(&runtime.name));
                    }
                }
            }
        }
    }
}
