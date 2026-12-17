//! Tests of the touch targets of a phone display: `touch.ts` (`isTouchTarget`, `touchArea`),
//! specification 39, §4 item 5, "Touch areas".

#![allow(clippy::float_cmp)]

use serde_json::json;
use trust_runtime::hmi::page_files::HmiObject;

use super::*;

fn object(value: serde_json::Value) -> HmiObject {
    serde_json::from_value(value).expect("the fixture is a valid object")
}

fn of(kind: &str, extra: &serde_json::Value) -> HmiObject {
    let mut value = json!({"id": "o", "type": kind, "at": [0, 0], "size": [60, 60]});
    if let (Some(base), Some(more)) = (value.as_object_mut(), extra.as_object()) {
        base.extend(more.clone());
    }
    object(value)
}

// The nine controls are touch targets whatever they do; a text, a tank and a gauge are not. Catches
// a control left without a touch area, and a display counted as one.
#[test]
fn a_control_is_a_touch_target_and_a_display_is_not() {
    for kind in [
        "button",
        "pulse-button",
        "switch",
        "selector",
        "mode-selector",
        "slider",
        "numeric-input",
        "setpoint",
        "page-button",
    ] {
        assert!(is_touch_target(&of(kind, &json!({}))), "{kind}");
    }
    for kind in ["text", "tank", "gauge", "value", "trend", "panel"] {
        assert!(!is_touch_target(&of(kind, &json!({}))), "{kind}");
    }
}

// An object with a click, or equipment that names its panel, opens something and is touched; a placed
// panel (type `faceplate`) names its panel but opens nothing; an empty panel name opens nothing.
#[test]
fn an_object_that_opens_something_is_a_touch_target() {
    assert!(is_touch_target(&of(
        "text",
        &json!({"click": {"page": "next"}})
    )));
    assert!(is_touch_target(&of(
        "valve",
        &json!({"click": {"popup": "details"}})
    )));
    assert!(is_touch_target(&of("pump", &json!({"faceplate": "Pump"}))));
    assert!(!is_touch_target(&of(
        "faceplate",
        &json!({"faceplate": "Pump"})
    )));
    assert!(!is_touch_target(&of("pump", &json!({"faceplate": ""}))));
}

// A 20 × 20 object at (300, 20) has its centre at (310, 30): its area is 44 × 44 about it, from
// (288, 8). An object of 100 × 48 is larger than 44 in both sides: its area is its own box.
#[test]
fn an_area_is_the_box_made_larger_about_its_centre_to_44_by_44() {
    assert_eq!(
        touch_area([300.0, 20.0], [20.0, 20.0], 0),
        Rect {
            x: 288.0,
            y: 8.0,
            width: 44.0,
            height: 44.0
        }
    );
    assert_eq!(
        touch_area([10.0, 10.0], [100.0, 48.0], 0),
        Rect {
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 48.0
        }
    );
}

// 20 × 60 at (100, 100) turned a quarter: drawn as 60 × 20 at (80, 120) about the centre (110, 130).
// The area is 44 × 60 before the turn and 60 × 44 after it: from (80, 108). Catches an area that is
// not turned with the drawing, which would be 44 wide where the drawing is 60.
#[test]
fn a_quarter_turn_swaps_the_sides_of_the_area_about_the_centre_of_the_drawing() {
    assert_eq!(
        touch_area([100.0, 100.0], [20.0, 60.0], 90),
        Rect {
            x: 80.0,
            y: 108.0,
            width: 60.0,
            height: 44.0
        }
    );
    assert_eq!(
        touch_area([100.0, 100.0], [20.0, 60.0], 180),
        Rect {
            x: 88.0,
            y: 100.0,
            width: 44.0,
            height: 60.0
        }
    );
}
