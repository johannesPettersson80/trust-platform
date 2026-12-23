//! What a tool reads from a refused program (specification 11 §6.7.1). The replies are written out as
//! that section gives them.

use serde_json::json;
use trust_runtime_core::components::{Component, Need, Unmet};

use super::*;
use crate::deployment::install::step_failed;

/// The failure of an online change whose runtime answered with `code` and `result`.
fn answered(code: &str, result: Option<Value>) -> anyhow::Error {
    let refused = ControlError::Refused {
        error: "the words of the runtime".into(),
        code: Some(code.into()),
        result,
    };
    step_failed("bytecode.reload", &refused)
}

/// Specification 11 §6.7.1: a missing component reads the same from the tool's own check and from the
/// runtime's answer, and a version that the runtime has is an earlier one. Catches a Download that names
/// the part only when the runtime itself refused it, and one that says that a part is missing which only
/// has to be updated.
#[test]
fn a_missing_component_reads_the_same_whoever_found_it() {
    let checked = |implemented| -> anyhow::Error {
        AdmissionRefusal::Component(Unmet {
            need: Need {
                component: Component::Pwm,
                version: 2,
            },
            implemented,
        })
        .into()
    };
    let pwm = |earlier| {
        Some(Refusal::Component {
            name: "pwm".into(),
            earlier,
        })
    };
    let reply = |implemented: Value| {
        let named = json!({ "component": "pwm", "version": 2, "implemented": implemented });
        answered("component_missing", Some(named))
    };
    assert_eq!(Refusal::of(&checked(None)), pwm(false));
    assert_eq!(Refusal::of(&reply(Value::Null)), pwm(false));
    assert_eq!(Refusal::of(&checked(Some(1))), pwm(true));
    assert_eq!(Refusal::of(&reply(json!(1))), pwm(true));
    assert_eq!(
        Refusal::of(&EarlierRelease.into()),
        Some(Refusal::EarlierRelease)
    );
}

/// Specification 11 §6.7.1: every point of the list with its link, a connection by its name and a driver by
/// its place. Catches a list of which a tool knows the first point only, and a driver that is taken for a
/// connection.
#[test]
fn every_point_that_does_not_fit_is_read_with_its_link() {
    let links = json!({ "links": [
        { "protocol": "s7", "name": "Press", "variable": "speed" },
        { "protocol": "mqtt", "driver": 1, "variable": "Main.Speed" },
    ] });
    let point = |protocol: &str, link, variable: &str| UnfitPoint {
        protocol: protocol.into(),
        link,
        variable: variable.into(),
    };
    assert_eq!(
        Refusal::of(&answered("links_unfit", Some(links))),
        Some(Refusal::Links(vec![
            point("s7", Link::Connection("Press".into()), "speed"),
            point("mqtt", Link::Driver(1), "Main.Speed"),
        ]))
    );
}

/// Every other refusal keeps its words, which the failure still says with the step and the code. Catches a
/// refusal that is hidden because it carries a code that nobody knows.
#[test]
fn another_refusal_is_told_in_its_own_words() {
    let bindings = answered("hmi_bindings_broken", Some(json!({ "bindings": [] })));
    assert_eq!(Refusal::of(&bindings), None);
    assert_eq!(
        format!("{bindings:#}"),
        "bytecode.reload failed: the words of the runtime (hmi_bindings_broken)"
    );
    let unlisted = answered("links_unfit", Some(json!({ "links": [] })));
    assert_eq!(Refusal::of(&unlisted), None);
    assert_eq!(Refusal::of(&anyhow::anyhow!("the link broke off")), None);
}
