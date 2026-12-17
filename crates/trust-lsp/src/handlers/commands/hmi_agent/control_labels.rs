//! The labels of controls on a phone display (specification 39, §4 item 5, "Phone display"): a
//! label is never cut. A button's text wraps inside its pill; another control's label stays where
//! the control draws it when it fits there on one line, and otherwise wraps over lines above the
//! control. The layout grows the control by the lines, and the drawers draw the same lines.
//!
//! Port of `editors/vscode/src/hmiBuilder/drawing/controlLabels.ts`. The words are measured as
//! written: the language server does not know the language the display is shown in.

use trust_runtime::hmi::page_files::{HmiClick, HmiObject};

use super::text_measure::{text_width, wrap_lines};

/// The least height of a touch target (`TOUCH`, §3.5 item 2).
pub(super) const TOUCH: f64 = 44.0;
/// The size of the letters of a control's caption (`CAPTION`).
const CAPTION_SIZE: f64 = 14.0;
/// The weight of the letters of a control's caption.
const CAPTION_WEIGHT: u32 = 500;
/// The height of a line of a control's caption.
const CAPTION_LINE: f64 = 18.0;
/// The room above the first line of a control's caption.
const CAPTION_TOP: f64 = 8.0;
/// The setpoint's height from which its label has a line of its own (`TALL`, §5.8).
const TALL: f64 = 80.0;

/// How a button's text is set: the size and weight of its letters, the height of a line, the
/// height kept above and below the lines, and the width left out of the room for the sign of an
/// outcome.
struct ButtonText {
    /// The size of the letters in pixels.
    size: f64,
    /// The weight of the letters.
    weight: u32,
    /// The height of a line.
    line: f64,
    /// The height kept above and below the lines.
    padding: f64,
    /// The width left out of the room for the text.
    away: f64,
}

/// A button's text (`BUTTON`).
const BUTTON: ButtonText = ButtonText {
    size: 16.0,
    weight: 650,
    line: 20.0,
    padding: 24.0,
    away: 52.0,
};
/// A page button's text (`PAGE_BUTTON`).
const PAGE_BUTTON: ButtonText = ButtonText {
    size: 15.0,
    weight: 600,
    line: 20.0,
    padding: 24.0,
    away: 24.0,
};

/// A control laid out in a width: its height and, for a control whose label does not fit its
/// place, the lines of the label drawn above it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ControlSize {
    /// The height, at least 44 and the design height.
    pub(super) height: f64,
    /// The lines of the caption, empty when there is none.
    pub(super) caption: Vec<String>,
}

/// Whether a control's text is its content, drawn inside it: the buttons (`isButton`).
fn is_button(kind: &str) -> bool {
    matches!(kind, "button" | "pulse-button" | "page-button")
}

/// How the text of a button is set: a page button's differs from the others'.
fn button_text(object: &HmiObject) -> &'static ButtonText {
    if object.kind == "page-button" {
        &PAGE_BUTTON
    } else {
        &BUTTON
    }
}

/// The lines a button's text takes in a width: its text, else its label (a page button's, else the
/// page it goes to) (`buttonLines`).
fn button_lines(object: &HmiObject, width: f64) -> Vec<String> {
    let style = button_text(object);
    let page = match (&object.click, object.kind.as_str()) {
        (Some(HmiClick::Page(page)), "page-button") => page.as_str(),
        _ => "",
    };
    let own = object
        .text
        .as_deref()
        .or(object.label.as_deref())
        .unwrap_or(page);
    wrap_lines(own, (width - style.away).max(1.0), style.size, style.weight)
}

/// The room a control draws its label in on one line, at 14 px, or `None` where it draws none;
/// `body` is the height of the control's body (`labelRoom`).
fn label_room(kind: &str, width: f64, body: f64) -> Option<f64> {
    match kind {
        "setpoint" | "numeric-input" => Some(if body >= TALL {
            width - 32.0
        } else {
            width - 144.0
        }),
        "switch" => Some(width - 82.0),
        "selector" => Some(width / 2.0 - 20.0),
        "slider" => Some(width - 8.0),
        _ => None,
    }
}

/// The lines of a control's caption, when its label does not fit its place on one line: the label
/// wrapped within the width less 32 px. Buttons have none, their text is inside them, and neither
/// has a control without a label (`captionLines`).
fn caption_lines(object: &HmiObject, width: f64, body: f64) -> Vec<String> {
    let Some(label) = object.label.as_deref().filter(|label| !label.is_empty()) else {
        return Vec::new();
    };
    if is_button(&object.kind) {
        return Vec::new();
    }
    let Some(room) = label_room(&object.kind, width, body) else {
        return Vec::new();
    };
    if text_width(label, CAPTION_SIZE, CAPTION_WEIGHT) <= room {
        return Vec::new();
    }
    wrap_lines(label, width - 32.0, CAPTION_SIZE, CAPTION_WEIGHT)
}

/// A control laid out in a width on a phone display: its height, at least 44 px and its design
/// height, and for a button its text's lines, else its caption above it, whose lines it keeps
/// (`controlSize`).
#[must_use]
pub(super) fn control_size(object: &HmiObject, width: f64) -> ControlSize {
    let base = TOUCH.max(f64::from(object.size[1]));
    if is_button(&object.kind) {
        let style = button_text(object);
        let lines = count(button_lines(object, width).len());
        return ControlSize {
            height: base.max(style.padding + style.line * lines),
            caption: Vec::new(),
        };
    }
    let caption = caption_lines(object, width, base);
    let height = if caption.is_empty() {
        base
    } else {
        base + CAPTION_TOP + CAPTION_LINE * count(caption.len())
    };
    ControlSize { height, caption }
}

/// A count of lines as a float.
#[allow(clippy::cast_precision_loss)] // A label has far fewer lines than 2^53.
fn count(lines: usize) -> f64 {
    lines as f64
}

#[cfg(test)]
#[path = "control_labels_tests.rs"]
mod tests;
