//! How wide text is drawn, and the lines a text needs in a width (specification 39, §4 item 5,
//! "Phone display", and §14.2): the widths of the font the HMI ships, and the wrapping of words at
//! spaces.
//!
//! Port of `measure.ts` (`textWidth`) and `wrap.ts` (`wrapLines`). Both sum the letters' advance
//! widths in font units and divide by the font's units per em, in the same order as the
//! `TypeScript`, so that the two layouts agree to the last digit.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::font_metrics::{FONT_CHARS, FONT_UNITS, FONT_WIDTHS};

/// A weight and each letter's width in font units.
type Widths = (u32, HashMap<char, u32>);

/// Each weight's letter widths, decoded once from the table (`WIDTHS` in `measure.ts`).
fn tables() -> &'static [Widths] {
    static TABLES: OnceLock<Vec<Widths>> = OnceLock::new();
    TABLES.get_or_init(|| {
        FONT_WIDTHS
            .iter()
            .map(|(weight, packed)| {
                let digits = packed.as_bytes();
                let widths = FONT_CHARS
                    .chars()
                    .enumerate()
                    .filter_map(|(index, letter)| {
                        let triple = digits.get(index * 3..index * 3 + 3)?;
                        let text = std::str::from_utf8(triple).ok()?;
                        Some((letter, u32::from_str_radix(text, 36).ok()?))
                    })
                    .collect();
                (*weight, widths)
            })
            .collect()
    })
}

/// How wide a text is drawn at a size and weight: the sum of its letters' widths in the shipped
/// font, so that a text of any words and any length is laid out where it really ends. The nearest
/// weight of the table is used, the lighter of two equally near. A letter outside the table counts a
/// full em, so it is measured wide rather than narrow (`textWidth`).
#[must_use]
pub(super) fn text_width(content: &str, size: f64, weight: u32) -> f64 {
    let tables = tables();
    let mut nearest = &tables[0];
    for entry in tables {
        if entry.0.abs_diff(weight) < nearest.0.abs_diff(weight) {
            nearest = entry;
        }
    }
    // Summed as doubles, as the `TypeScript` does, so that the sum is the same for any length.
    let units: f64 = content
        .chars()
        .map(|letter| f64::from(nearest.1.get(&letter).copied().unwrap_or(FONT_UNITS)))
        .sum();
    (units / f64::from(FONT_UNITS)) * size
}

/// The lines of `content` in `width` pixels at a size and weight: words, split at spaces, fill a
/// line as long as it fits; a word wider than the width breaks after the last letter that fits (at
/// least one letter). An empty text is one empty line (`wrapLines`).
#[must_use]
pub(super) fn wrap_lines(content: &str, width: f64, size: f64, weight: u32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in content.split(' ').filter(|part| !part.is_empty()) {
        let joined = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if text_width(&joined, size, weight) <= width {
            line = joined;
            continue;
        }
        if !line.is_empty() {
            lines.push(line);
        }
        let mut letters: Vec<char> = word.chars().collect();
        while letters.len() > 1 && text_width(&collect(&letters), size, weight) > width {
            let mut fit = 1;
            while fit < letters.len() - 1
                && text_width(&collect(&letters[..=fit]), size, weight) <= width
            {
                fit += 1;
            }
            lines.push(collect(&letters[..fit]));
            letters.drain(..fit);
        }
        line = collect(&letters);
    }
    lines.push(line);
    lines
}

/// The letters as a string.
fn collect(letters: &[char]) -> String {
    letters.iter().collect()
}

#[cfg(test)]
#[path = "text_measure_tests.rs"]
mod tests;
