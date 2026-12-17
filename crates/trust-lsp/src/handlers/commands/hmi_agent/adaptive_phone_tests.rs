//! Tests of the layout of a phone display: `adaptivePhone.ts` (`adaptPhone`), specification 39,
//! §4 item 5, "Phone display" and item 11. The pages and the values they must give are the cases of
//! `editors/vscode/src/test/fixtures/hmi-phone-layout/cases.json`, worked out by hand; the drawing's
//! `adaptPage` is held to the same cases by `hmi-drawing-phone-layout.test.ts`, so the two layouts
//! cannot drift apart without one of the two tests failing.

#![allow(clippy::float_cmp)]

use std::path::Path;

use serde_json::Value;
use trust_runtime::hmi::page_files::HmiPage;

use super::super::adaptive::adapt_page;
use super::*;

/// The cases shared with the `TypeScript` layout, as text.
fn cases_text() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../editors/vscode/src/test/fixtures/hmi-phone-layout/cases.json");
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// A pair of whole numbers from the fixture.
fn pair(value: &Value) -> [i64; 2] {
    let numbers: Vec<i64> = value
        .as_array()
        .expect("a pair")
        .iter()
        .map(|number| number.as_i64().expect("a whole number"))
        .collect();
    [numbers[0], numbers[1]]
}

/// The numbers of a list in the fixture.
fn floats(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|number| number.as_f64().expect("a number"))
        .collect()
}

/// Four exact pixel values from the fixture, as a rectangle's x, y, width and height.
fn rectangle(value: &Value) -> Rect {
    let numbers = floats(value);
    Rect {
        x: numbers[0],
        y: numbers[1],
        width: numbers[2],
        height: numbers[3],
    }
}

/// What differs between one case's layout and its values, one line each; empty when it holds.
fn differences(case: &Value) -> Vec<String> {
    let page: HmiPage = serde_json::from_value(case["page"].clone()).expect("the case's page");
    let design = pair(&case["design"]);
    let area = pair(&case["area"]);
    let adapted = adapt_page(
        &page,
        [
            u32::try_from(design[0]).expect("a width"),
            u32::try_from(design[1]).expect("a height"),
        ],
        [
            u32::try_from(area[0]).expect("a width"),
            u32::try_from(area[1]).expect("a height"),
        ],
        true,
    );
    let mut found: Vec<String> = Vec::new();
    let expect = &case["expect"];
    if let Some(size) = expect.get("size") {
        let want = floats(size);
        if adapted.size.to_vec() != want {
            found.push(format!("page size {:?}, wanted {want:?}", adapted.size));
        }
    }
    for (id, want) in expect["objects"].as_object().expect("objects") {
        let Some(index) = adapted
            .page
            .objects
            .iter()
            .position(|object| object.id == *id)
        else {
            found.push(format!("{id}: no such object"));
            continue;
        };
        let object = &adapted.page.objects[index];
        if let Some(at) = want.get("at").map(pair).filter(|at| object.at != *at) {
            found.push(format!("{id}: at {:?}, wanted {at:?}", object.at));
        }
        if let Some(size) = want.get("size") {
            let wanted = pair(size);
            if [i64::from(object.size[0]), i64::from(object.size[1])] != wanted {
                found.push(format!("{id}: size {:?}, wanted {wanted:?}", object.size));
            }
        }
        if let Some(touch) = want.get("touch") {
            let wanted = (!touch.is_null()).then(|| rectangle(touch));
            if adapted.touch[index] != wanted {
                found.push(format!(
                    "{id}: touch {:?}, wanted {wanted:?}",
                    adapted.touch[index]
                ));
            }
        }
        if let Some(caption) = want.get("caption") {
            let wanted: Vec<String> = caption
                .as_array()
                .map(|lines| {
                    lines
                        .iter()
                        .map(|line| line.as_str().expect("a line").to_owned())
                        .collect()
                })
                .unwrap_or_default();
            if adapted.captions[index] != wanted {
                found.push(format!(
                    "{id}: caption {:?}, wanted {wanted:?}",
                    adapted.captions[index]
                ));
            }
        }
    }
    if let Some(pipes) = expect.get("pipes") {
        for (number, wanted) in pipes.as_array().expect("pipes").iter().enumerate() {
            let bends: Vec<[i64; 2]> = wanted.as_array().expect("bends").iter().map(pair).collect();
            if adapted.page.pipes[number].waypoints != bends {
                found.push(format!(
                    "pipe {number}: bends {:?}, wanted {bends:?}",
                    adapted.page.pipes[number].waypoints
                ));
            }
        }
    }
    found
}

// Every case of the fixture, each with the wrong behaviour it catches: the report names the case and
// what it catches for every difference, so that one run shows every failure and not the first.
#[test]
fn the_layout_gives_the_positions_the_specification_works_out_on_every_case() {
    let all: Value = serde_json::from_str(&cases_text()).expect("the fixture is JSON");
    let cases = all["cases"].as_array().expect("cases");
    assert!(
        cases.len() >= 15,
        "the fixture holds its cases: {}",
        cases.len()
    );
    let mut report: Vec<String> = Vec::new();
    for case in cases {
        for line in differences(case) {
            report.push(format!(
                "{} (catches {}): {line}",
                case["name"].as_str().unwrap_or("?"),
                case["catches"].as_str().unwrap_or("?")
            ));
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}

// A window below 600 px wide or 480 px high is a phone display (item 11): 599 wide is one and 600 is
// not, 479 high is one and 480 is not, a phone turned sideways (844 × 390) is one, and a laptop and a
// tablet in portrait (820 × 1180) are not. Catches the width-only rule of before, and `<=` for `<`.
#[test]
fn a_display_below_600_wide_or_480_high_is_a_phone_display() {
    assert!(is_phone([599, 800]));
    assert!(!is_phone([600, 800]));
    assert!(is_phone([800, 479]));
    assert!(!is_phone([800, 480]));
    assert!(is_phone([844, 390]));
    assert!(is_phone([390, 844]));
    assert!(!is_phone([820, 1180]));
    assert!(!is_phone([1280, 800]));
}

// A page area at least as wide as the design keeps the design on a phone display too, and shared
// regions keep their authored layout: the phone rules lay out a page that is narrower than its design
// width only (item 5, "Phone display").
#[test]
fn a_design_that_fits_the_width_and_shared_regions_are_not_laid_out_again() {
    let page: HmiPage = serde_json::from_value(serde_json::json!({
        "title": "Small",
        "object": [{"id": "a", "type": "text", "at": [10, 10], "size": [200, 64]}]
    }))
    .expect("a page");
    let kept = adapt_page(&page, [360, 600], [390, 844], true);
    assert!(kept.fit);
    assert_eq!(kept.size, [360.0, 600.0]);
    assert_eq!(kept.page.objects[0].at, [10, 10]);
    let regions: HmiPage = serde_json::from_value(serde_json::json!({
        "title": "Regions",
        "regions": [{"at": [0, 0], "size": [640, 400], "objects": ["a"], "pipes": []}],
        "object": [{"id": "a", "type": "text", "at": [100, 100], "size": [200, 64]}]
    }))
    .expect("a page");
    let authored = adapt_page(&regions, [1280, 800], [390, 600], true);
    assert!(!authored.fit);
    assert_eq!(authored.size, [1280.0, 800.0]);
    assert_eq!(authored.page.objects[0].at, [100, 100]);
}

// A page without objects is as wide as the area and as high: nothing to place.
#[test]
fn a_page_without_objects_keeps_the_area() {
    let page: HmiPage =
        serde_json::from_value(serde_json::json!({"title": "Empty"})).expect("a page");
    let adapted = adapt_page(&page, [1280, 800], [390, 844], true);
    assert_eq!(adapted.size, [390.0, 844.0]);
    assert!(adapted.boxes.is_empty());
}
