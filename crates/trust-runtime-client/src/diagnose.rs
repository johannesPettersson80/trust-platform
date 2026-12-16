//! A socket block's link tested step by step, as a client asks for it (specification 49 §8 item 4).
//! `comm.diagnose` answers each step with its result, whether it is what a working link gives and
//! how long it took, and the sentence that names the cause. `trust-runtime ctl diagnose` prints
//! them, and Devices & Connections shows them in a socket block's drawer (specification 25 §5.13).

use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use crate::{ControlClient, ControlError};

/// The control request that tests a block's link.
pub const REQUEST: &str = "comm.diagnose";

/// How long a client waits for the answer: the steps end within the block's `Timeout`, and an
/// operating system gives up a connection or a name well within this.
pub const REPLY_TIMEOUT: Duration = Duration::from_mins(3);

/// A block's link tested step by step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnosis {
    /// The steps that apply, in order.
    pub steps: Vec<Step>,
    /// The cause, in one sentence: the first failed step's.
    pub cause: String,
}

impl Diagnosis {
    /// Whether no step failed.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.steps.iter().all(|step| step.ok)
    }
}

/// A step of a diagnosis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// Its name: `name`, `list`, `route`, `port` or `connection`.
    pub step: String,
    /// What it found.
    pub result: String,
    /// Whether that is what a working link gives.
    pub ok: bool,
    /// How long it took, in milliseconds.
    pub ms: u64,
}

impl Step {
    /// `ok` when the step found what a working link gives, else `failed`.
    #[must_use]
    pub const fn outcome(&self) -> &'static str {
        if self.ok {
            "ok"
        } else {
            "failed"
        }
    }

    /// How long it took, in milliseconds (`3 ms`).
    #[must_use]
    pub fn time(&self) -> String {
        format!("{} ms", self.ms)
    }

    /// The step as `trust-runtime ctl diagnose` prints it, in columns: its name, its
    /// [`outcome`](Self::outcome), its [`time`](Self::time) and its result.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{:<12}{:<6}{:>8}  {}",
            self.step,
            self.outcome(),
            self.time(),
            self.result
        )
    }
}

/// Tests the link of the block whose link is `link`. The runtime answers once the steps ran, which
/// takes up to the block's `Timeout`, so the client's reply wait must allow for it.
///
/// # Errors
///
/// A request the runtime refuses, such as for a link that no TCP or UDP block has, and an answer
/// that is no diagnosis.
pub fn run(client: &mut ControlClient, link: &str) -> Result<Diagnosis, ControlError> {
    diagnosis(&client.request(REQUEST, Some(json!({ "link": link })))?)
}

/// The diagnosis an answer of `comm.diagnose` gives.
pub(crate) fn diagnosis(answer: &Value) -> Result<Diagnosis, ControlError> {
    let malformed =
        || ControlError::Malformed(format!("{REQUEST} answered no diagnosis: {answer}"));
    let (Some(steps), Some(cause)) = (
        answer.get("steps").and_then(Value::as_array),
        answer.get("cause").and_then(Value::as_str),
    ) else {
        return Err(malformed());
    };
    let steps = steps
        .iter()
        .map(|step| {
            Some(Step {
                step: step.get("step")?.as_str()?.to_string(),
                result: step.get("result")?.as_str()?.to_string(),
                ok: step.get("ok")?.as_bool()?,
                ms: step.get("ms")?.as_u64()?,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(malformed)?;
    Ok(Diagnosis {
        steps,
        cause: cause.to_string(),
    })
}
