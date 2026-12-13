//! `trust-runtime ctl traffic <link>`: prints the traffic that a socket block keeps, oldest first,
//! a piece per line, or with `--pcapng` saves it as a pcapng file (specification 49 §8 item 3).
//!
//! `comm.traffic` answers the traffic in parts: each next request asks for the pieces after the
//! last one answered, until an answer holds none. With `"format": "pcapng"` the runtime takes the
//! traffic kept at that moment as its capture, whose file is then read part by part as a trace's
//! is, each part's CRC-32 and the whole file's SHA-256 checked before the file is written. The
//! client crate reads both (`trust_runtime_client::traffic`), as Devices & Connections does.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use trust_runtime_client::traffic;

use super::install::{connect, step_failed};
use super::record::now_utc_secs;
use super::ResolvedControlTarget;

/// Prints the traffic of the block whose link is `link`, of the runtime at `target`.
///
/// # Errors
///
/// A request the runtime refuses, such as for a link that no TCP or UDP block has, and an answer
/// that is not a part of the traffic.
pub(super) fn run(target: &ResolvedControlTarget, link: &str) -> anyhow::Result<()> {
    let (mut client, _) = connect(&target.endpoint, target.auth_token.as_deref())?;
    let mut after = None;
    loop {
        let part = traffic::read(&mut client, link, after)
            .map_err(|error| step_failed(traffic::REQUEST, &error))?;
        if part.lost {
            eprintln!(
                "pieces after {} were displaced before they were read",
                after.unwrap_or(0)
            );
        }
        if part.rows.is_empty() {
            return Ok(());
        }
        for row in &part.rows {
            outln!("{}", row.line());
        }
        after = Some(part.next);
    }
}

/// Saves the traffic that the block whose link is `link` keeps now, of the runtime at `target`, as
/// a pcapng file in `out`, by default `traffic-<UTC date and time>.pcapng` in the current folder.
///
/// # Errors
///
/// A request the runtime refuses, such as for a link that no TCP or UDP block has, a part of the
/// file that is not whole, a file with another length or SHA-256 than the runtime gave, and a file
/// that cannot be written.
pub(super) fn capture(
    target: &ResolvedControlTarget,
    link: &str,
    out: Option<&Path>,
) -> anyhow::Result<()> {
    let (mut client, _) = connect(&target.endpoint, target.auth_token.as_deref())?;
    let taken = traffic::capture(&mut client, link)
        .map_err(|error| step_failed(traffic::REQUEST, &error))?;
    let path = out.map_or_else(|| default_file(now_utc_secs()), Path::to_path_buf);
    std::fs::write(&path, &taken.file)
        .with_context(|| format!("cannot write {}", path.display()))?;
    outln!(
        "saved the traffic of {link} to {}, {} bytes",
        path.display(),
        taken.file.len()
    );
    Ok(())
}

/// `traffic-<UTC date and time>.pcapng` for the UTC time `utc_secs`, named as a trace's file is.
fn default_file(utc_secs: i64) -> PathBuf {
    PathBuf::from(trust_runtime::control::utc_file_name(
        "traffic", "pcapng", utc_secs,
    ))
}

#[cfg(test)]
#[path = "traffic_tests.rs"]
mod tests;
