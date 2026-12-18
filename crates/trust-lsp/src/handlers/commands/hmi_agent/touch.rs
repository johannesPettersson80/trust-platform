//! Touch targets on a phone display (specification 39, §4 item 5, "Phone display"): which objects
//! the display counts as touch targets and the touch area each has, so that the review of a phone
//! viewport lays out the same areas the display does.
//!
//! Port of `editors/vscode/src/hmiBuilder/drawing/touch.ts` (`opens`, `isTouchTarget`,
//! `touchArea`). Which of several overlapping areas a press goes to is decided by the display, as
//! it is pointer handling and not a layout.

use trust_runtime::hmi::page_files::{HmiObject, PLACED_FACEPLATE};

use super::adaptive_shared::CONTROLS;
use super::control_labels::TOUCH;
use super::geometry::{box_of, Rect};

/// Whether a click on an object opens something: its own click, else, for equipment that names its
/// panel, that panel (§21.1). A placed panel opens nothing (`opens`).
fn opens(object: &HmiObject) -> bool {
    object.click.is_some()
        || (object.kind != PLACED_FACEPLATE
            && object
                .faceplate
                .as_deref()
                .is_some_and(|name| !name.is_empty()))
}

/// Whether the display counts an object as a touch target: a control, a page button (one of the
/// controls), or an object with a click or a panel to open (`isTouchTarget`).
#[must_use]
pub(super) fn is_touch_target(object: &HmiObject) -> bool {
    CONTROLS.contains(&object.kind.as_str()) || opens(object)
}

/// An object's touch area in page pixels, as the object lies in the layout at `at` with `size`:
/// its drawn box made larger about its centre to at least 44 × 44 px before it is turned, so a
/// quarter turn swaps the sides of the area as it swaps those of the box (`touchArea`).
#[must_use]
pub(super) fn touch_area(at: [f64; 2], size: [f64; 2], rotation: u16) -> Rect {
    let width = TOUCH.max(size[0]);
    let height = TOUCH.max(size[1]);
    let drawn = box_of(at, size, rotation);
    let (across, down) = if rotation.is_multiple_of(180) {
        (width, height)
    } else {
        (height, width)
    };
    Rect {
        x: drawn.x + drawn.width / 2.0 - across / 2.0,
        y: drawn.y + drawn.height / 2.0 - down / 2.0,
        width: across,
        height: down,
    }
}

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;
