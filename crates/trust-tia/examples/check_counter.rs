//! Offline engineering fixture for specification 53 §9.
//! Never connects to a simulator or substitutes for an observed run.

#[path = "check_counter/host.rs"]
mod host;
#[path = "check_counter/oracle.rs"]
mod oracle;
#[path = "check_counter/transfer.rs"]
mod transfer;

#[cfg(test)]
#[path = "check_counter/tests.rs"]
mod tests;

use oracle::{Case, Row};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    recording: String,
    review_sha256: String,
    logic: Vec<Row>,
    external: Option<transfer::Capture>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (case, mode) = args
        .split_first()
        .ok_or("expected counter case and input mode")?;
    let case = match case.as_str() {
        "startup_high" => Case::StartupHigh,
        "nominal" => Case::Nominal,
        "doubled" => Case::Doubled,
        "reversed" => Case::Reversed,
        "retained" => Case::Retained,
        "count_only" => Case::CountOnly,
        "edge_only" => Case::EdgeOnly,
        "reset" => Case::Reset,
        _ => return Err("unknown counter case".into()),
    };
    let stdin = std::io::stdin().lock();
    match mode {
        [kind] if kind == "--host" => {
            let logic = host::read(stdin)?;
            oracle::check(case, &logic)?;
            println!(
                "Host logic and image consistent, {} activations. External I/O unverified.",
                logic.len()
            );
        }
        [kind, digest, partition] if kind == "--recording" => {
            let capture: Trace = serde_json::from_reader(stdin)?;
            let partition: u16 = partition.parse()?;
            if capture.recording.trim().is_empty()
                || digest.len() != 64
                || !digest.bytes().all(|b| b.is_ascii_hexdigit())
                || *digest != capture.review_sha256
            {
                return Err("recording or review identity mismatch".into());
            }
            oracle::check(case, &capture.logic)?;
            if capture
                .logic
                .iter()
                .any(|row| row.last_enable.is_none() || row.count.is_none())
            {
                return Err("missing nested count or edge memory".into());
            }
            println!(
                "Logic consistent. First observed time {} ns.",
                capture.logic[0].entry_ns
            );
            let external = capture
                .external
                .as_ref()
                .ok_or("missing independent external I/O capture")?;
            transfer::check(&capture, external, partition)?;
            println!(
                "External rows consistent. Provenance and lab qualification still require review."
            );
        }
        _ => return Err("use --host or --recording REVIEW_SHA256 PARTITION".into()),
    }
    Ok(())
}
