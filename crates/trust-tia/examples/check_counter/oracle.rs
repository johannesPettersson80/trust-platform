//! Hand-derived expectations for the two roots. A shared final value is
//! insufficient to establish the call count or activation order.

use serde::Deserialize;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Case {
    StartupHigh,
    Nominal,
    Doubled,
    Reversed,
    Retained,
    CountOnly,
    EdgeOnly,
    Reset,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    pub warm: bool,
    pub activation: u64,
    pub entry_ns: u64,
    pub exit_ns: u64,
    pub discarded: u64,
    pub inputs: [bool; 2],
    pub totals: [i32; 2],
    pub outputs: [bool; 2],
    pub seen: [i32; 2],
    pub roots: [u64; 3],
    pub nested: [u64; 2],
    pub count: Option<[i32; 2]>,
    pub last_enable: Option<[bool; 2]>,
}

pub(super) fn check(case: Case, rows: &[Row]) -> Result<(), String> {
    let (cold, restarted) = match case {
        Case::StartupHigh => (4, 0),
        Case::Reset => (6, 1),
        _ => (5, 3),
    };
    let count = cold + restarted;
    if rows.len() != count {
        return Err(format!("expected {count} activations, got {}", rows.len()));
    }
    let mut previous: Option<&Row> = None;
    for (index, row) in rows.iter().enumerate() {
        let warm = index >= cold;
        let step = if warm { index - cold } else { index };
        let activation = step as u64 + 1;
        let bad = |field: &str| format!("row {} disagrees on {field}", index + 1);
        if row.warm != warm || row.activation != activation || row.discarded != 0 {
            return Err(bad("activation sequence"));
        }
        if row.entry_ns > row.exit_ns
            || previous.is_some_and(|prior| prior.warm == warm && row.entry_ns <= prior.exit_ns)
        {
            return Err(bad("observed times"));
        }
        previous = Some(row);
        let (inputs, totals) = if case == Case::StartupHigh {
            [
                ([true, false], [1, 0]),
                ([true, true], [1, 1]),
                ([false, true], [1, 1]),
                ([true, false], [2, 1]),
            ][step]
        } else if !warm {
            [
                ([false, false], [0, 0]),
                ([true, false], [1, 0]),
                ([true, true], [1, 1]),
                ([false, true], [1, 1]),
                ([true, true], [2, 1]),
                ([false, false], [2, 1]),
            ][step]
        } else if case == Case::Reset {
            ([false; 2], [0; 2])
        } else {
            let totals = match case {
                Case::Retained => [[2, 1], [2, 1], [3, 1]],
                Case::CountOnly => [[3, 2], [3, 2], [4, 2]],
                Case::EdgeOnly => [[0, 0], [0, 0], [1, 0]],
                _ => [[1, 1], [1, 1], [2, 1]],
            };
            (
                [[true, true], [false, false], [true, false]][step],
                totals[step],
            )
        };
        let seen = if case == Case::Reversed && step == 0 {
            [0, 7]
        } else {
            [7, 7]
        };
        let nested = match case {
            Case::Doubled => activation * 2,
            Case::Retained if warm => activation + 5,
            _ => activation,
        };
        for (mismatch, field) in [
            (row.count.is_some_and(|v| v != totals), "nested count"),
            (row.last_enable.is_some_and(|v| v != inputs), "edge memory"),
            (row.inputs != inputs, "sampled inputs"),
            (row.totals != totals, "totals"),
            (row.outputs != totals.map(|v| v > 0), "outputs"),
            (row.roots != [activation; 3], "root calls"),
            (row.nested != [nested; 2], "nested calls"),
            (row.seen != seen, "producer order"),
        ] {
            if mismatch {
                return Err(bad(field));
            }
        }
    }
    Ok(())
}
