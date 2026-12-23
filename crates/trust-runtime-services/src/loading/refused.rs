//! The refusal of a program, as a reply gives it: its words and, for a refusal that a tool acts on, the code
//! and what the refusal names (specification 11 §6.7.1, "Refusals that a tool acts on").

use alloc::string::{String, ToString};
use core::fmt;

use serde_json::{json, Value};
use trust_runtime_core::components::Unmet;
use trust_runtime_core::deployment::AdmissionRefusal;
use trust_runtime_core::error::{LinkPlace, RuntimeError, UnfitPoint};
use trust_runtime_core::native::program::Refusal;

use super::install::InstallError;
use crate::installation::AdmissionError;
use crate::protocol::ControlResponse;

/// The code of the refusal of a program that needs a component which the runtime does not implement, or
/// implements only in an earlier version.
pub const COMPONENT_MISSING: &str = "component_missing";

/// The code of the refusal of a changed program that the runtime's links do not fit.
pub const LINKS_UNFIT: &str = "links_unfit";

/// Why a program is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    words: String,
    known: Option<(&'static str, Value)>,
}

impl Refused {
    /// The kernel's `refusal` of a program image, whose text is `words`.
    #[must_use]
    pub fn of_image(words: String, refusal: &Refusal) -> Self {
        let known = match refusal {
            Refusal::Need(unmet) | Refusal::Record(AdmissionRefusal::Component(unmet)) => {
                Some(missing(unmet))
            }
            _ => None,
        };
        Self { words, known }
    }

    /// The refusal with `start` before its words.
    #[must_use]
    pub fn after(mut self, start: &str) -> Self {
        self.words.insert_str(0, start);
        self
    }

    /// The reply to the request `id` that the refusal answers.
    #[must_use]
    pub fn reply(self, id: u64) -> ControlResponse {
        match self.known {
            Some((code, named)) => {
                ControlResponse::error_with_code_and_result(id, self.words, code, named)
            }
            None => ControlResponse::error(id, self.words),
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.words)
    }
}

impl From<String> for Refused {
    fn from(words: String) -> Self {
        Self { words, known: None }
    }
}

impl From<&RuntimeError> for Refused {
    fn from(error: &RuntimeError) -> Self {
        let known = match error {
            RuntimeError::DeploymentRefused(AdmissionRefusal::Component(unmet)) => {
                Some(missing(unmet))
            }
            RuntimeError::LinksUnfit(unfit) => {
                let links: Value = unfit.points.iter().map(listed).collect();
                Some((LINKS_UNFIT, json!({ "links": links })))
            }
            _ => None,
        };
        Self {
            words: error.to_string(),
            known,
        }
    }
}

impl From<&InstallError> for Refused {
    fn from(error: &InstallError) -> Self {
        let known = match error {
            InstallError::Admission(AdmissionError::Deployment(error)) => Self::from(error).known,
            InstallError::Image(refusal) => Self::of_image(String::new(), refusal).known,
            _ => None,
        };
        Self {
            words: error.to_string(),
            known,
        }
    }
}

/// The code and the result of a need that the runtime does not meet.
fn missing(unmet: &Unmet) -> (&'static str, Value) {
    let named = json!({
        "component": unmet.need.component.name(),
        "version": unmet.need.version,
        "implemented": unmet.implemented,
    });
    (COMPONENT_MISSING, named)
}

/// `point` as the reply lists it.
fn listed(point: &UnfitPoint) -> Value {
    let mut listed = json!({ "protocol": point.protocol, "variable": point.variable.as_str() });
    match &point.link {
        LinkPlace::Connection(name) => listed["name"] = json!(name.as_str()),
        LinkPlace::Driver(place) => listed["driver"] = json!(place),
    }
    listed
}

#[cfg(test)]
mod tests {
    use alloc::boxed::Box;
    use alloc::vec;

    use trust_runtime_core::components::{Component, Need};
    use trust_runtime_core::error::LinksUnfit;

    use super::*;

    const NET: Unmet = Unmet {
        need: Need {
            component: Component::Net,
            version: 2,
        },
        implemented: Some(1),
    };

    /// Specification 11 §6.7.1: each way in which a program that needs a missing component is refused
    /// answers with the code and the component, and any other refusal of an image without a code.
    /// Catches a refusal whose reply gives only words, and a code at a refusal that names no component.
    #[test]
    fn a_missing_component_is_named_whoever_refuses_the_program() {
        let record = AdmissionRefusal::Component(NET);
        let deployment = RuntimeError::DeploymentRefused(record);
        for refused in [
            Refused::from(&deployment),
            Refused::from(&InstallError::Admission(AdmissionError::Deployment(
                deployment.clone(),
            ))),
            Refused::from(&InstallError::Image(Refusal::Need(NET))),
            Refused::of_image(String::from("refused"), &Refusal::Record(record)),
        ] {
            let reply = refused.reply(7);
            assert!(!reply.ok);
            assert_eq!(reply.error_code.as_deref(), Some("component_missing"));
            assert_eq!(
                reply.result,
                Some(json!({ "component": "net", "version": 2, "implemented": 1 }))
            );
        }
        let other = InstallError::Image(Refusal::WallClock);
        let reply = Refused::from(&other).reply(8);
        assert_eq!((reply.error_code, reply.result), (None, None));
        assert_eq!(reply.error, Some(other.to_string()));
    }

    /// Specification 11 §6.7.1: a point of a connection is listed with the connection's name and one of
    /// a driver of `io.toml` with the driver's place. Catches a list that a tool cannot match with the
    /// project's files.
    #[test]
    fn the_points_that_do_not_fit_are_listed_by_their_links() {
        let point = |protocol, link, variable: &str| UnfitPoint {
            protocol,
            link,
            variable: variable.into(),
        };
        let error = RuntimeError::LinksUnfit(Box::new(LinksUnfit {
            why: "point 'speed' is gone".into(),
            points: vec![
                point("s7", LinkPlace::Connection("Press".into()), "speed"),
                point("mqtt", LinkPlace::Driver(1), "Main.Speed"),
            ],
        }));
        let reply = Refused::from(&error).after("reload: ").reply(9);
        assert_eq!(reply.error_code.as_deref(), Some("links_unfit"));
        assert_eq!(
            reply.result,
            Some(json!({ "links": [
                { "protocol": "s7", "name": "Press", "variable": "speed" },
                { "protocol": "mqtt", "driver": 1, "variable": "Main.Speed" },
            ] }))
        );
        assert_eq!(
            reply.error.as_deref(),
            Some(
                "reload: invalid config 'the changed program does not fit the runtime's links: \
                 point 'speed' is gone'"
            )
        );
    }
}
