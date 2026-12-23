//! What a tool can tell the user of a program that did not reach a runtime (specification 11 §6.7.1,
//! "Refusals that a tool acts on"), whether the tool's own check found it before the upload or the
//! runtime answered so.

use serde_json::Value;
use trust_runtime_client::ControlError;
use trust_runtime_core::deployment::AdmissionRefusal;
use trust_runtime_services::protocol::refused::{COMPONENT_MISSING, LINKS_UNFIT};

use super::install::{EarlierRelease, StepFailed};

/// Why a runtime does not take a program, as far as a tool can say what helps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The runtime is of an earlier release, which runs no program that this one built.
    EarlierRelease,
    /// The program needs the component `name`, which the runtime does not implement, or only in an
    /// `earlier` version.
    Component {
        /// The component's name, as `capabilities` lists it.
        name: String,
        /// Whether the runtime implements an earlier version of it.
        earlier: bool,
    },
    /// The changed program does not fit these points of the runtime's links.
    Links(Vec<UnfitPoint>),
}

/// A point of a link that a changed program does not fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfitPoint {
    /// The link's protocol: `s7`, `enip`, `ads`, `opcua_client` or `mqtt`.
    pub protocol: String,
    /// Which link of that protocol it is.
    pub link: Link,
    /// The variable, as the link's configuration names it.
    pub variable: String,
}

/// How the project's files name a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// A connection, by its name.
    Connection(String),
    /// A driver of `io.toml`, by its place among the drivers, counted from 0.
    Driver(usize),
}

impl Refusal {
    /// What `error`, the failure of an install or of an online change, says a tool can act on; none for
    /// every other failure, whose words are all that there is.
    #[must_use]
    pub fn of(error: &anyhow::Error) -> Option<Self> {
        if error.is::<EarlierRelease>() {
            return Some(Self::EarlierRelease);
        }
        if let Some(AdmissionRefusal::Component(unmet)) = error.downcast_ref() {
            return Some(Self::Component {
                name: unmet.need.component.name().to_owned(),
                earlier: unmet.implemented.is_some(),
            });
        }
        let ControlError::Refused {
            code: Some(code),
            result: Some(named),
            ..
        } = &error.downcast_ref::<StepFailed>()?.error
        else {
            return None;
        };
        match code.as_str() {
            COMPONENT_MISSING => Some(Self::Component {
                name: named["component"].as_str()?.to_owned(),
                earlier: !named["implemented"].is_null(),
            }),
            LINKS_UNFIT => {
                let listed = named["links"].as_array()?.iter();
                let points: Vec<_> = listed.filter_map(UnfitPoint::of).collect();
                (!points.is_empty()).then_some(Self::Links(points))
            }
            _ => None,
        }
    }
}

impl UnfitPoint {
    /// The point that an entry of `links` lists; none for one of a link that this release does not know.
    fn of(listed: &Value) -> Option<Self> {
        let text = |key: &str| listed[key].as_str().map(str::to_owned);
        let place = || usize::try_from(listed["driver"].as_u64()?).ok();
        Some(Self {
            protocol: text("protocol")?,
            link: text("name")
                .map(Link::Connection)
                .or_else(|| place().map(Link::Driver))?,
            variable: text("variable")?,
        })
    }
}

#[cfg(test)]
#[path = "refusal_tests.rs"]
mod tests;
