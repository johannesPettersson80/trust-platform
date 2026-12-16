//! truST's known runtimes (specification 11, 6.8.0b): the certificates of the `tls://` runtimes
//! that the user trusts, one line each in `tls/known_runtimes` of truST's data folder, as SSH
//! keeps host keys in `known_hosts`. A client given a `tls://` endpoint and no certificate sum
//! pins the sum that the file records for that endpoint.

use std::path::PathBuf;

/// The file's place in truST's data folder.
pub const FILE: &str = "tls/known_runtimes";

/// `tls/known_runtimes` of truST's data folder (specification 44 §4.6), or `None` where this
/// computer gives no data folder.
#[must_use]
pub fn path() -> Option<PathBuf> {
    crate::native::bundle::data_folder().map(|folder| folder.join(FILE))
}

/// The sum that truST's known runtimes record for `endpoint`, in lower case ([`sum_in`]); `None`
/// when the file is missing or cannot be read, or records nothing for the endpoint.
#[must_use]
pub fn recorded_sum(endpoint: &str) -> Option<String> {
    let text = std::fs::read_to_string(path()?).ok()?;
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

#[cfg(test)]
#[path = "known_runtimes_tests.rs"]
mod tests;
