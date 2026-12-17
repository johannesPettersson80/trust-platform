//! Tests of the labels of controls on a phone display: `controlLabels.ts` (`buttonLines`,
//! `controlSize`), specification 39, §4 item 5, "Controls". The widths are worked out by hand from
//! the font's table (§14.2): at 16 px, weight 650 "Reset all" is 65.8 px, "Reset all alarms" 122.2,
//! "alarms now" 89.6; at 15 px, weight 600 "Alarm history" is 97.3 px and "Alarm history overview"
//! 168.0; at 14 px, weight 500 "Supply air setpoint" is 125.1 px, "Supply fan speed setpoint" 174.9 and
//! "Supply fan speed" fits 168 where the whole does not.

#![allow(clippy::float_cmp)]

use serde_json::json;
use trust_runtime::hmi::page_files::HmiObject;

use super::*;

fn object(value: serde_json::Value) -> HmiObject {
    serde_json::from_value(value).expect("the fixture is a valid object")
}

fn control(kind: &str, size: [u32; 2], extra: &serde_json::Value) -> HmiObject {
    let mut value = json!({"id": "c", "type": kind, "at": [0, 0], "size": size});
    if let (Some(base), Some(more)) = (value.as_object_mut(), extra.as_object()) {
        base.extend(more.clone());
    }
    object(value)
}

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|line| (*line).to_owned()).collect()
}

// "Reset all alarms now" in 160 less 52 = 108 px: "Reset all alarms" is 122.2 px, so the line
// breaks after "Reset all" (65.8) and "alarms now" (89.6) is the second. Two lines of 20 px and 24 px
// of padding make 64, more than the 48 designed. Catches a button text cut at its design height or
// wrapped in the whole width, 160 px, where the sign of the outcome needs room.
#[test]
fn a_button_text_wraps_inside_the_width_less_52_and_the_button_grows_by_its_lines() {
    let button = control(
        "button",
        [160, 48],
        &json!({"text": "Reset all alarms now"}),
    );
    assert_eq!(
        button_lines(&button, 160.0),
        lines(&["Reset all", "alarms now"])
    );
    assert_eq!(
        control_size(&button, 160.0),
        ControlSize {
            height: 64.0,
            caption: Vec::new()
        }
    );
}

// A button without text shows its label: the same words in a label give the same two lines.
#[test]
fn a_button_without_text_wraps_its_label() {
    let button = control(
        "pulse-button",
        [160, 48],
        &json!({"label": "Reset all alarms now"}),
    );
    assert_eq!(control_size(&button, 160.0).height, 64.0);
}

// A button never gets lower than 44 px or its design height, and one line needs 24 + 20 = 44:
// 48 designed stays 48, 30 designed becomes 44, and a text of one line in a wide button does not
// grow it. Catches a height taken from the text alone.
#[test]
fn a_button_is_at_least_44_px_and_its_design_height_high() {
    let tall = control("button", [358, 48], &json!({"text": "Go"}));
    let low = control("button", [160, 30], &json!({"text": "Go"}));
    assert_eq!(control_size(&tall, 358.0).height, 48.0);
    assert_eq!(control_size(&low, 160.0).height, 44.0);
}

// In 44 px a button's text has 1 px (the width less 52 is negative, the room is at least 1 px), so
// each letter of "Go" is a line: 24 + 2 × 20 = 64. The layout wraps the label whatever the width.
#[test]
fn a_button_as_narrow_as_a_touch_target_has_a_pixel_for_its_text() {
    let thin = control("button", [20, 48], &json!({"text": "Go"}));
    assert_eq!(button_lines(&thin, 44.0), lines(&["G", "o"]));
    assert_eq!(control_size(&thin, 44.0).height, 64.0);
}

// A page button's text is 15 px, weight 600, in the width less 24 px: in 160 that is 136 px, and
// "Alarm history overview" is 168.0 px, so "overview" is a second line (66.95 px): 24 + 40 = 64.
// Without a label it shows the page it goes to. Catches the button's 52 px used for a page button.
#[test]
fn a_page_button_wraps_in_the_width_less_24_and_shows_the_page_it_goes_to() {
    let named = control(
        "page-button",
        [160, 40],
        &json!({"label": "Alarm history overview"}),
    );
    assert_eq!(
        button_lines(&named, 160.0),
        lines(&["Alarm history", "overview"])
    );
    assert_eq!(control_size(&named, 160.0).height, 64.0);
    let unnamed = control(
        "page-button",
        [160, 40],
        &json!({"click": {"page": "Alarm history overview"}}),
    );
    assert_eq!(
        button_lines(&unnamed, 160.0),
        lines(&["Alarm history", "overview"])
    );
}

// A setpoint of 64 px with a label of 211.3 px has 56 px of room (200 less 144): the label goes above
// it over lines of 168 px (200 less 32), "Supply air temperature" and "setpoint", and the control grows
// by 8 + 2 × 18 = 44: 108. A label that fits changes nothing: "Temp" is 38.5 px.
#[test]
fn a_label_that_does_not_fit_goes_above_the_control_and_the_control_grows() {
    let long = control(
        "setpoint",
        [200, 64],
        &json!({"label": "Supply air temperature setpoint"}),
    );
    assert_eq!(
        control_size(&long, 200.0),
        ControlSize {
            height: 108.0,
            caption: lines(&["Supply air temperature", "setpoint"])
        }
    );
    let short = control("setpoint", [200, 64], &json!({"label": "Temp"}));
    assert_eq!(
        control_size(&short, 200.0),
        ControlSize {
            height: 64.0,
            caption: Vec::new()
        }
    );
}

// A setpoint or numeric input of 80 px or more has its label on a line of its own, 168 px in 200,
// and a lower one 56: "Supply air setpoint" (125.1 px) fits the first and not the second, where
// it is one line of 18 px above 8 px: 79 + 26 = 105. Catches the limit at 79 or 81, and the two
// kinds measured differently.
#[test]
fn a_setpoint_of_80_px_has_the_room_of_its_own_label_line() {
    let label = json!({"label": "Supply air setpoint"});
    assert_eq!(
        control_size(&control("setpoint", [200, 80], &label), 200.0).height,
        80.0
    );
    let low = control_size(&control("numeric-input", [200, 79], &label), 200.0);
    assert_eq!(low.height, 105.0);
    assert_eq!(low.caption, lines(&["Supply air setpoint"]));
    let both = json!({"label": "Supply fan speed setpoint"});
    let tall = control_size(&control("numeric-input", [200, 80], &both), 200.0);
    assert_eq!(tall.height, 124.0);
    assert_eq!(tall.caption, lines(&["Supply fan speed", "setpoint"]));
}

// A switch has the width less 82 px: 118 in 200, and "Supply air setpoint" (125.1) does not fit, so
// the 44 px switch grows by 26: 70. A selector has half the width less 20: 80 in 200, so "Supply fan speed
// setpoint" (174.9) is two lines of 168 px: 44 + 8 + 36 = 88. A slider has the width less 8: 192, and
// the label fits. A mode selector draws no label, whatever it says.
#[test]
fn each_kind_has_the_room_for_its_label_where_it_draws_it() {
    let air = json!({"label": "Supply air setpoint"});
    let fan = json!({"label": "Supply fan speed setpoint"});
    assert_eq!(
        control_size(&control("switch", [200, 44], &air), 200.0).height,
        70.0
    );
    let selector = control_size(&control("selector", [200, 44], &fan), 200.0);
    assert_eq!(selector.height, 88.0);
    assert_eq!(selector.caption, lines(&["Supply fan speed", "setpoint"]));
    assert_eq!(
        control_size(&control("slider", [200, 44], &air), 200.0).height,
        44.0
    );
    assert_eq!(
        control_size(&control("mode-selector", [200, 44], &fan), 200.0).height,
        44.0
    );
}

// No label, no caption; and a button never has one, its text is inside it.
#[test]
fn a_control_without_a_label_and_a_button_have_no_caption() {
    let bare = control("setpoint", [200, 64], &json!({}));
    assert_eq!(control_size(&bare, 200.0).caption, Vec::<String>::new());
    let empty = control("setpoint", [200, 64], &json!({"label": ""}));
    assert_eq!(control_size(&empty, 200.0).height, 64.0);
}

// The kinds whose text is their content are the three buttons and no other control.
#[test]
fn only_the_three_buttons_draw_their_text_inside_them() {
    assert!(["button", "pulse-button", "page-button"]
        .iter()
        .all(|kind| is_button(kind)));
    assert!(![
        "switch",
        "selector",
        "mode-selector",
        "slider",
        "numeric-input",
        "setpoint",
        "text"
    ]
    .iter()
    .any(|kind| is_button(kind)));
}
