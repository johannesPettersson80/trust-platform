//! Independently recorded module samples, before input sampling and after
//! transfer. Keep the two observation paths separate even if values agree.

use serde::Deserialize;

use super::Trace;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Capture {
    pub recording: String,
    pub review_sha256: String,
    pub partition: u16,
    pub inputs: [String; 2],
    pub outputs: [String; 2],
    pub rows: Vec<Transfer>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Transfer {
    pub warm: bool,
    pub activation: u64,
    pub driven_ns: u64,
    pub sampled_ns: u64,
    pub transferred_ns: u64,
    pub observed_ns: u64,
    pub driven: [bool; 2],
    pub observed: [bool; 2],
    pub forced: bool,
}

pub(super) fn check(record: &Trace, external: &Capture, partition: u16) -> Result<(), String> {
    if record.recording != external.recording
        || record.review_sha256 != external.review_sha256
        || partition == 0
        || external.partition != partition
        || external.inputs != ["%I0.0", "%I0.1"]
        || external.outputs != ["%Q0.0", "%Q0.1"]
    {
        return Err("wrong recording, review, partition or addresses".into());
    }
    if external.rows.len() != record.logic.len() {
        return Err("missing or extra external rows".into());
    }
    let mut previous: Option<&Transfer> = None;
    for (i, (point, row)) in external.rows.iter().zip(&record.logic).enumerate() {
        if point.warm != row.warm
            || point.activation != row.activation
            || point.forced
            || previous.is_some_and(|p| p.warm == point.warm && p.observed_ns >= point.driven_ns)
            || point.driven_ns >= point.sampled_ns
            || point.sampled_ns > row.entry_ns
            || row.exit_ns > point.transferred_ns
            || point.transferred_ns >= point.observed_ns
        {
            return Err(format!("invalid transfer boundary at row {}", i + 1));
        }
        if point.driven != row.inputs || point.observed != row.outputs {
            return Err(format!("external I/O disagrees at row {}", i + 1));
        }
        previous = Some(point);
    }
    Ok(())
}
