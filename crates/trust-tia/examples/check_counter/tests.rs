//! All measurements here are synthetic test inputs. See specification 53 §9.

use super::{host, oracle, transfer, Case, Row, Trace};

fn sample(warm: bool, activation: u64, bits: [u8; 2], totals: [i32; 2], outputs: [u8; 2]) -> Row {
    let inputs = bits.map(|v| v == 1);
    Row {
        warm,
        activation,
        inputs,
        totals,
        outputs: outputs.map(|v| v == 1),
        seen: [7; 2],
        entry_ns: 127 + activation * 50_000_000,
        exit_ns: 247 + activation * 50_000_000,
        roots: [activation; 3],
        nested: [activation; 2],
        discarded: 0,
        count: Some(totals),
        last_enable: Some(inputs),
    }
}

fn nominal() -> Vec<Row> {
    vec![
        sample(false, 1, [0, 0], [0, 0], [0, 0]),
        sample(false, 2, [1, 0], [1, 0], [1, 0]),
        sample(false, 3, [1, 1], [1, 1], [1, 1]),
        sample(false, 4, [0, 1], [1, 1], [1, 1]),
        sample(false, 5, [1, 1], [2, 1], [1, 1]),
        sample(true, 1, [1, 1], [1, 1], [1, 1]),
        sample(true, 2, [0, 0], [1, 1], [1, 1]),
        sample(true, 3, [1, 0], [2, 1], [1, 1]),
    ]
}

#[test]
fn compare_by_activation_and_never_repair_a_trace() {
    let mut rows = nominal();
    oracle::check(Case::Nominal, &rows).unwrap();
    rows[2].discarded = 1;
    assert!(oracle::check(Case::Nominal, &rows).is_err());
    rows[2].discarded = 0;
    rows[3].activation = 3;
    assert!(oracle::check(Case::Nominal, &rows).is_err());
    rows[3].activation = 4;
    rows[2].entry_ns = rows[1].entry_ns;
    assert!(oracle::check(Case::Nominal, &rows).is_err());
    assert!(oracle::check(Case::Nominal, &nominal()[1..]).is_err());
    let mut extra = nominal();
    extra.push(extra[7].clone());
    assert!(oracle::check(Case::Nominal, &extra).is_err());
}

#[test]
fn duplicated_child_and_wrong_order_are_visible_despite_matching_totals() {
    let mut rows = nominal();
    for row in &mut rows {
        row.nested = [2 * row.activation; 2];
    }
    oracle::check(Case::Doubled, &rows).unwrap();
    assert!(oracle::check(Case::Nominal, &rows)
        .unwrap_err()
        .contains("nested calls"));
    let mut reversed = nominal();
    reversed[0].seen[0] = 0;
    reversed[5].seen[0] = 0;
    oracle::check(Case::Reversed, &reversed).unwrap();
    assert!(oracle::check(Case::Nominal, &reversed)
        .unwrap_err()
        .contains("producer order"));
}

#[test]
fn restart_signatures_expose_either_missing_field() {
    for (case, totals, entries) in [
        (Case::Retained, [[2, 1], [2, 1], [3, 1]], [6, 7, 8]),
        (Case::CountOnly, [[3, 2], [3, 2], [4, 2]], [1, 2, 3]),
        (Case::EdgeOnly, [[0, 0], [0, 0], [1, 0]], [1, 2, 3]),
    ] {
        let mut rows = nominal();
        for (i, row) in rows[5..].iter_mut().enumerate() {
            row.totals = totals[i];
            row.count = Some(totals[i]);
            row.outputs = totals[i].map(|v| v != 0);
            row.nested = [entries[i]; 2];
        }
        oracle::check(case, &rows).unwrap();
        assert!(oracle::check(Case::Nominal, &rows).is_err());
    }
}

#[test]
fn nested_values_are_checked_independently_of_the_program_total() {
    let mut rows = nominal();
    rows[2].last_enable = Some([true, false]);
    assert!(oracle::check(Case::Nominal, &rows)
        .unwrap_err()
        .contains("edge memory"));
    rows[2].last_enable = Some([true, true]);
    rows[2].count = Some([1, 0]);
    assert!(oracle::check(Case::Nominal, &rows)
        .unwrap_err()
        .contains("nested count"));
}

fn recording(logic: Vec<Row>) -> (Trace, transfer::Capture) {
    let record = Trace {
        recording: "test".into(),
        review_sha256: "a".repeat(64),
        logic,
        external: None,
    };
    let capture = transfer::Capture {
        recording: record.recording.clone(),
        review_sha256: record.review_sha256.clone(),
        partition: 2,
        inputs: ["%I0.0".into(), "%I0.1".into()],
        outputs: ["%Q0.0".into(), "%Q0.1".into()],
        rows: record
            .logic
            .iter()
            .map(|r| transfer::Transfer {
                warm: r.warm,
                activation: r.activation,
                driven_ns: r.entry_ns - 2,
                sampled_ns: r.entry_ns - 1,
                transferred_ns: r.exit_ns + 1,
                observed_ns: r.exit_ns + 2,
                driven: r.inputs,
                observed: r.outputs,
                forced: false,
            })
            .collect(),
    };
    (record, capture)
}

#[test]
fn startup_high_counts_the_first_edge_once_and_rejects_swapped_outputs() {
    // P1 starts high, stays high, then falls and rises. P2 rises only
    // on the second sample. No restart may split the four observations.
    let rows = vec![
        sample(false, 1, [1, 0], [1, 0], [1, 0]),
        sample(false, 2, [1, 1], [1, 1], [1, 1]),
        sample(false, 3, [0, 1], [1, 1], [1, 1]),
        sample(false, 4, [1, 0], [2, 1], [1, 1]),
    ];
    let (mut record, mut capture) = recording(rows);
    oracle::check(Case::StartupHigh, &record.logic).unwrap();
    assert!(oracle::check(Case::Nominal, &record.logic).is_err());
    transfer::check(&record, &capture, 2).unwrap();
    capture.rows[0].observed.swap(0, 1);
    assert!(transfer::check(&record, &capture, 2)
        .unwrap_err()
        .contains("row 1"));
    record.logic[1].totals[0] = 2;
    assert!(oracle::check(Case::StartupHigh, &record.logic)
        .unwrap_err()
        .contains("totals"));
}

#[test]
fn reset_exposes_an_output_stuck_high_despite_correct_program_values() {
    let mut rows = nominal();
    rows.truncate(5);
    rows.push(sample(false, 6, [0, 0], [2, 1], [1, 1]));
    rows.push(sample(true, 1, [0, 0], [0, 0], [0, 0]));
    let (record, mut capture) = recording(rows);
    oracle::check(Case::Reset, &record.logic).unwrap();
    transfer::check(&record, &capture, 2).unwrap();
    capture.rows[6].observed[1] = true;
    assert!(transfer::check(&record, &capture, 2)
        .unwrap_err()
        .contains("row 7"));
}

#[test]
fn external_io_trace_exposes_one_scan_delay() {
    let (record, mut capture) = recording(nominal());
    transfer::check(&record, &capture, 2).unwrap();
    assert!(transfer::check(&record, &capture, 1).is_err());
    capture.rows[1].observed = [false; 2];
    assert!(transfer::check(&record, &capture, 2)
        .unwrap_err()
        .contains("row 2"));
    capture.rows[1].observed = [true, false];
    capture.rows[2].forced = true;
    assert!(transfer::check(&record, &capture, 2).is_err());
    capture.rows[2].forced = false;
    capture.rows[2].driven_ns = capture.rows[2].sampled_ns;
    assert!(transfer::check(&record, &capture, 2).is_err());
    capture.rows[2].driven_ns -= 1;
    capture.recording = "other".into();
    assert!(transfer::check(&record, &capture, 2).is_err());
}

#[test]
fn a_write_acknowledgement_cannot_replace_the_actual_scan() {
    let stale = br#"{"id":1,"ok":true,"result":{"status":"queued"}}
{"id":2,"ok":true,"result":{"status":"queued"}}
{"id":3,"ok":true,"result":{"cycles":1,"state":"running","time_ns":0}}
{"id":4,"ok":true,"result":{"state":"running","quality":"good","values":[],"scan":0,"time_ns":0}}
{"id":5,"ok":true,"result":{"snapshot":{"scan":1}}}"#;
    assert!(host::read(stale.as_slice())
        .unwrap_err()
        .contains("disagree at scan 0"));
}
