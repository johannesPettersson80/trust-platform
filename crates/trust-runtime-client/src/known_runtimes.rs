//! truST's known runtimes (specification 11, 6.8.0b): the certificates of the `tls://` runtimes
//! that the user trusts, one line each in `tls/known_runtimes` of truST's data folder, as SSH
//! keeps host keys in `known_hosts`. Every client given a `tls://` endpoint and no certificate sum
//! pins the sum that the file records for that endpoint ([`crate::ControlClient::connect`]); the
//! install of a runtime over SSH records its line, and the removal of truST from a computer
//! deletes the lines of its runtimes.

use std::io;
use std::path::{Path, PathBuf};

/// The file's place in truST's data folder.
pub const FILE: &str = "tls/known_runtimes";

/// `tls/known_runtimes` of truST's data folder (specification 44 §4.6), or `None` where this
/// computer gives no data folder.
#[must_use]
pub fn path() -> Option<PathBuf> {
    crate::data_folder().map(|folder| folder.join(FILE))
}

/// The sum that the known runtimes `file` records for `endpoint`, in lower case ([`sum_in`]);
/// `None` when the file is missing or cannot be read, or records nothing for the endpoint.
#[must_use]
pub fn recorded_in(file: &Path, endpoint: &str) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    sum_in(&text, endpoint)
}

/// The sum that `text`, the file's contents, records for `endpoint`: that of the last line whose
/// endpoint is `endpoint`, both compared in lower case, given in lower case. A line is a `tls://`
/// endpoint, a space and 64 hexadecimal digits; an empty line, a line that begins with `#` and a
/// line of another shape are passed over.
#[must_use]
pub fn sum_in(text: &str, endpoint: &str) -> Option<String> {
    let wanted = endpoint.trim().to_ascii_lowercase();
    text.lines()
        .filter_map(entry)
        .rfind(|(named, _)| named.to_ascii_lowercase() == wanted)
        .map(|(_, sum)| sum.to_ascii_lowercase())
}

/// The endpoint and the sum of a line that names a runtime.
fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let mut words = line.split_whitespace();
    let (Some(endpoint), Some(sum), None) = (words.next(), words.next(), words.next()) else {
        return None;
    };
    let is_sum = sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit());
    (endpoint.starts_with("tls://") && is_sum).then_some((endpoint, sum))
}

/// Records the certificate `sum` of the runtime at `endpoint` in the known runtimes `file`
/// ([`with_runtime`]). The file and its folder are made where they are missing, and the file is
/// written whole, to a temporary file that is then renamed over it.
///
/// # Errors
///
/// The file cannot be read, or the folder or the file cannot be written.
pub fn record(file: &Path, endpoint: &str, sum: &str) -> io::Result<()> {
    let text = read_or_empty(file)?;
    write_whole(file, &with_runtime(&text, endpoint, sum))
}

/// Deletes from the known runtimes `file` the lines of the runtimes on `computer`
/// ([`without_computer`]). A file that is missing, or that names none of them, is left as it is.
///
/// # Errors
///
/// The file cannot be read or written.
pub fn forget_computer(file: &Path, computer: &str) -> io::Result<()> {
    let text = read_or_empty(file)?;
    let kept = without_computer(&text, computer);
    if kept == text {
        return Ok(());
    }
    write_whole(file, &kept)
}

/// `text`, the file's contents, with the line `<endpoint> <sum>`, the sum in lower case, in place
/// of every line of that endpoint, at the place of the first of them, or at the end. Every other
/// line stays as it is, and the text ends with a line break.
#[must_use]
pub fn with_runtime(text: &str, endpoint: &str, sum: &str) -> String {
    let endpoint = endpoint.trim();
    let wanted = endpoint.to_ascii_lowercase();
    let line = format!("{endpoint} {}", sum.trim().to_ascii_lowercase());
    let mut lines = Vec::new();
    let mut placed = false;
    for existing in text.lines() {
        if entry(existing).is_some_and(|(named, _)| named.to_ascii_lowercase() == wanted) {
            if !placed {
                lines.push(line.as_str());
                placed = true;
            }
        } else {
            lines.push(existing);
        }
    }
    if !placed {
        lines.push(&line);
    }
    joined(lines)
}

/// `text`, the file's contents, without the lines of the runtimes on `computer`: those whose
/// endpoint's host is `computer`, both compared in lower case and without the brackets of an IPv6
/// address. Every other line stays as it is.
#[must_use]
pub fn without_computer(text: &str, computer: &str) -> String {
    let computer = unbracketed(computer.trim()).to_ascii_lowercase();
    joined(text.lines().filter(|line| {
        entry(line)
            .and_then(|(endpoint, _)| host_of(endpoint))
            .is_none_or(|host| host != computer)
    }))
}

/// `lines`, each ended with a line break.
fn joined<'a>(lines: impl IntoIterator<Item = &'a str>) -> String {
    lines.into_iter().fold(String::new(), |mut text, line| {
        text.push_str(line);
        text.push('\n');
        text
    })
}

/// The host of a `tls://<host>:<port>` endpoint, in lower case and without the brackets of an IPv6
/// address.
fn host_of(endpoint: &str) -> Option<String> {
    let (host, port) = endpoint.strip_prefix("tls://")?.rsplit_once(':')?;
    port.parse::<u16>().ok()?;
    Some(unbracketed(host).to_ascii_lowercase())
}

fn unbracketed(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host)
}

/// The file's text, empty where the file is missing.
fn read_or_empty(file: &Path) -> io::Result<String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

/// Writes `text` to `file` whole: to a temporary file beside it, renamed over it.
fn write_whole(file: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut partial = file.as_os_str().to_owned();
    partial.push(format!(".{}.part", std::process::id()));
    let partial = PathBuf::from(partial);
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })
}

#[cfg(test)]
#[path = "known_runtimes_tests.rs"]
mod tests;
