//! The mesh names that take nothing (specification 11, "A mesh name that takes nothing is warned
//! about").
//!
//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.

use indexmap::IndexMap;
use serde_json::json;
use smol_str::SmolStr;

use super::unmatched_mesh_names;
use crate::harness::TestHarness;

const SOURCE: &str = "
FUNCTION_BLOCK Tank
VAR_OUTPUT
    Level : REAL;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Filling
VAR
    Speed : INT;
    Tank1 : Tank;
    Levels : ARRAY[1..3] OF INT;
END_VAR
VAR CONSTANT
    Limit : INT := 5;
    Bounds : ARRAY[1..2] OF INT := [1, 2];
END_VAR
END_PROGRAM

PROGRAM Draining
VAR
    Speed : INT;
END_VAR
END_PROGRAM

CONFIGURATION Plant
VAR_GLOBAL
    Mode : INT;
END_VAR
RESOURCE Controller ON PLC
TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Main WITH Fast : Filling;
PROGRAM Drain WITH Fast : Draining;
END_RESOURCE
END_CONFIGURATION
";

fn names(texts: &[&str]) -> Vec<SmolStr> {
    texts.iter().copied().map(SmolStr::new).collect()
}

/// Specification 11, "A mesh name that takes nothing is warned about", worked by hand against
/// `SOURCE`. `publish` takes what a read reaches: the variable `Main.Speed`, the global `Mode`, the
/// member `Main.Tank1.Level`, the element `Main.Levels[2]` and the constant `Main.Limit`, whose
/// value reads; it warns of `Speedd`, which names nothing, `Speed`, which both programs declare,
/// `Main.Tank1.Lvl`, `Main.Levels[4]` beyond the bounds 1..3, and the instances `Main.Tank1` and
/// `Main`. `subscribe` takes what a write reaches, so it warns of the constant `Main.Limit` and the
/// element `Main.Bounds[1]` of a constant as well, beside the instance `Main.Tank1`,
/// `Main.Levels[0]` and `Rate`, and takes `Main.Speed`, `Mode` and `Main.Tank1.Level`. The warnings
/// come in the file's order, `publish` first, each with the words that refuse its path.
///
/// Catches a name that a read or a write reaches warned about, a constant's `publish` warned about
/// or its `subscribe` passed over (the two settings checked by one rule), an instance taken as a
/// value, a reason other than the path's refusal, and warnings out of the file's order.
#[test]
fn each_name_that_takes_nothing_is_warned_about_with_the_words_that_refuse_it() {
    let harness = TestHarness::from_source(SOURCE).expect("the program builds");
    let state = harness.runtime().snapshot().expect("the program's state");
    let publish = names(&[
        "Main.Speed",
        "Mode",
        "Main.Tank1.Level",
        "Main.Levels[2]",
        "Main.Limit",
        "Speedd",
        "Speed",
        "Main.Tank1.Lvl",
        "Main.Levels[4]",
        "Main.Tank1",
        "Main",
    ]);
    let subscribe: IndexMap<SmolStr, SmolStr> = [
        ("PlcB:P1.Speed", "Main.Speed"),
        ("PlcB:P1.Mode", "Mode"),
        ("PlcB:P1.Level", "Main.Tank1.Level"),
        ("PlcB:P1.Limit", "Main.Limit"),
        ("PlcB:P1.Bound", "Main.Bounds[1]"),
        ("PlcB:P1.Tank", "Main.Tank1"),
        ("PlcB:P1.Low", "Main.Levels[0]"),
        ("PlcB:P1.Rate", "Rate"),
    ]
    .into_iter()
    .map(|(key, name)| (SmolStr::new(key), SmolStr::new(name)))
    .collect();

    let published = |name: &str, reason: &str| {
        json!({
            "event_id": "TRUST-RT-MESH-NAME-001",
            "setting": "publish",
            "name": name,
            "reason": reason,
        })
    };
    let subscribed = |subscription: &str, name: &str, reason: &str| {
        json!({
            "event_id": "TRUST-RT-MESH-NAME-001",
            "setting": "subscribe",
            "subscription": subscription,
            "name": name,
            "reason": reason,
        })
    };
    assert_eq!(
        unmatched_mesh_names(&state, &publish, &subscribe),
        vec![
            published("Speedd", "Speedd names no variable"),
            published("Speed", "Speed names a variable of several programs"),
            published("Main.Tank1.Lvl", "Main.Tank1.Lvl names no member"),
            published(
                "Main.Levels[4]",
                "Main.Levels[4] is not an element of an array"
            ),
            published(
                "Main.Tank1",
                "Main.Tank1 is an instance, which holds no value"
            ),
            published("Main", "Main is an instance, which holds no value"),
            subscribed("PlcB:P1.Limit", "Main.Limit", "Main.Limit is a constant"),
            subscribed(
                "PlcB:P1.Bound",
                "Main.Bounds[1]",
                "Main.Bounds[1] is a constant"
            ),
            subscribed(
                "PlcB:P1.Tank",
                "Main.Tank1",
                "Main.Tank1 is an instance, which holds no value"
            ),
            subscribed(
                "PlcB:P1.Low",
                "Main.Levels[0]",
                "Main.Levels[0] is not an element of an array"
            ),
            subscribed("PlcB:P1.Rate", "Rate", "Rate names no variable"),
        ]
    );
}
