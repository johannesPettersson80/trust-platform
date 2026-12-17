//! Tests of the text measurement: `measure.ts` (`textWidth`) and `wrap.ts` (`wrapLines`),
//! specification 39, §4 item 5 ("Texts") and §14.2. The widths are the font's advance widths in
//! font units over its 2048 units per em, times the size, worked out by hand from the table: at
//! weight 650 `G` is 1536 units, `o` 1251, a space 500, `S` 1337, `t` 737, `a` 1182, `r` 824.

#![allow(clippy::float_cmp)]

use std::path::Path;

use super::super::font_metrics::FONT_SHA256;
use super::*;

/// The table in `fontMetrics.ts`, the drawing's copy, as text.
fn typescript_table() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../editors/vscode/src/hmiBuilder/drawing/fontMetrics.ts");
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

// `Go` at 16 px, weight 650: (1536 + 1251) / 2048 × 16 = 2787 / 128 = 21.7734375. Catches a sum
// that leaves out a letter, divides by another number than the units per em, or forgets the size.
#[test]
fn a_text_is_as_wide_as_its_letters_advance_widths_at_the_size() {
    assert_eq!(text_width("Go", 16.0, 650), 21.773_437_5);
    assert_eq!(text_width("G", 32.0, 650), 24.0);
    assert_eq!(text_width("", 16.0, 650), 0.0);
}

// A space is 500 units at weight 650: 500 / 2048 × 16 = 3.90625. Catches a space measured as zero,
// which would let a line wrap too late.
#[test]
fn a_space_counts_as_a_letter() {
    assert_eq!(text_width(" ", 16.0, 650), 3.906_25);
}

// `Go` at each weight of the table, by hand: 400 is (1528 + 1228) = 2756 units, 500 is 2768, 550 is
// 2775, 600 is 2781, 650 is 2787, 700 is 2793, 800 is 2809; each over 128. Catches a table of one
// weight used for all.
#[test]
fn each_weight_of_the_table_has_its_own_widths() {
    let widths: Vec<f64> = [400, 500, 550, 600, 650, 700, 800]
        .iter()
        .map(|weight| text_width("Go", 16.0, *weight))
        .collect();
    assert_eq!(
        widths,
        vec![
            21.531_25,
            21.625,
            21.679_687_5,
            21.726_562_5,
            21.773_437_5,
            21.820_312_5,
            21.945_312_5
        ]
    );
}

// A weight between two of the table uses the nearer, and the lighter of two equally near: 520 is
// 20 from 500 and 30 from 550, 525 is 25 from both, 575 is 25 from 550 and 600, 100 and 900 are
// beyond the ends. Catches a rounding to the heavier weight, which `textWidth` does not do.
#[test]
fn a_weight_between_two_uses_the_nearer_and_the_lighter_of_two_equals() {
    assert_eq!(text_width("Go", 16.0, 520), 21.625);
    assert_eq!(text_width("Go", 16.0, 525), 21.625);
    assert_eq!(text_width("Go", 16.0, 575), 21.679_687_5);
    assert_eq!(text_width("Go", 16.0, 100), 21.531_25);
    assert_eq!(text_width("Go", 16.0, 900), 21.945_312_5);
}

// A letter outside the table counts a full em, 16 px at 16 px: `G` is 1536 units, 12 px, so `G漢` is
// 28 px. Catches a missing letter measured as zero, which would let a text run past its box.
#[test]
fn a_letter_outside_the_table_counts_a_full_em() {
    assert_eq!(text_width("漢", 16.0, 650), 16.0);
    assert_eq!(text_width("G漢", 16.0, 650), 28.0);
}

// "Go Start" is 8104 units, 63.3125 px at 16 px, weight 650. In exactly that width it is one line,
// since a line may be as wide as the width. Catches `<` for `<=`.
#[test]
fn words_that_fill_the_width_exactly_stay_on_one_line() {
    assert_eq!(text_width("Go Start", 16.0, 650), 63.3125);
    assert_eq!(wrap_lines("Go Start", 63.3125, 16.0, 650), vec!["Go Start"]);
}

// 0.0125 px less and "Start" goes to a line of its own: "Go" is 21.77 px, "Start" 37.63 px.
#[test]
fn a_word_that_does_not_fit_starts_the_next_line() {
    assert_eq!(wrap_lines("Go Start", 63.3, 16.0, 650), vec!["Go", "Start"]);
}

// "Start" in 25 px: "St" is 2074 units, 16.2 px, and "Sta" 3256 units, 25.4 px, so the word
// breaks after the last letter that fits, "St", and "art" (2743 units, 21.4 px) fits the rest.
// Catches a word wider than the width that is left wide, or cut off instead of continued.
#[test]
fn a_word_wider_than_the_width_breaks_after_the_last_letter_that_fits() {
    assert_eq!(wrap_lines("Start", 25.0, 16.0, 650), vec!["St", "art"]);
}

// Each `W` is wider than 1 px, and a line holds at least one letter: two lines of one letter, not
// an endless loop and not empty lines.
#[test]
fn every_line_holds_at_least_one_letter() {
    assert_eq!(wrap_lines("WW", 1.0, 16.0, 650), vec!["W", "W"]);
}

// Empty text is one empty line, and spaces only separate words: runs of them and the spaces at the
// ends are not drawn, as the drawers draw the words.
#[test]
fn an_empty_text_is_one_line_and_extra_spaces_are_dropped() {
    assert_eq!(wrap_lines("", 100.0, 16.0, 650), vec![""]);
    assert_eq!(
        wrap_lines("  Go   Start ", 1000.0, 16.0, 650),
        vec!["Go Start"]
    );
}

// The generated table is the drawing's: the font's file hash, its units per em, the letters and the
// widths of each weight equal those of `fontMetrics.ts`, which `build-font-metrics.py` writes next
// to this file's table. Catches one of the two layouts measuring with another font or table.
#[test]
fn the_table_is_the_one_the_drawing_measures_with() {
    assert_eq!(typescript_constant("FONT_SHA256"), FONT_SHA256);
    assert_eq!(typescript_constant("FONT_UNITS"), FONT_UNITS.to_string());
    assert_eq!(typescript_constant("FONT_CHARS"), FONT_CHARS);
    let drawing: Vec<(u32, String)> = typescript_table()
        .lines()
        .filter_map(|line| {
            let (weight, rest) = line.trim().split_once(": ")?;
            Some((weight.parse().ok()?, unquote(rest)))
        })
        .collect();
    let server: Vec<(u32, String)> = FONT_WIDTHS
        .iter()
        .map(|(weight, packed)| (*weight, (*packed).to_owned()))
        .collect();
    assert_eq!(drawing, server);
}

/// The value of `export const <name> = ...;` in `fontMetrics.ts`, on the line of the name or the
/// line below it, as the text the literal holds.
fn typescript_constant(name: &str) -> String {
    let table = typescript_table();
    let mut lines = table.lines();
    let head = lines
        .by_ref()
        .find(|line| line.starts_with(&format!("export const {name} =")))
        .unwrap_or_else(|| panic!("{name} is in fontMetrics.ts"));
    let same_line = head.split_once('=').map_or("", |(_, rest)| rest.trim());
    if same_line.is_empty() {
        unquote(lines.next().unwrap_or("").trim())
    } else {
        unquote(same_line)
    }
}

/// The text a `TypeScript` string or number literal holds: a closing `;` or `,` and the quotes are
/// taken off, and a backslash escapes the letter after it (the generator writes `\"` and `\\`).
fn unquote(literal: &str) -> String {
    let literal = literal.trim_end_matches([';', ',']);
    let inner = literal
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(literal);
    let mut text = String::new();
    let mut letters = inner.chars();
    while let Some(letter) = letters.next() {
        if letter == '\\' {
            text.extend(letters.next());
        } else {
            text.push(letter);
        }
    }
    text
}
