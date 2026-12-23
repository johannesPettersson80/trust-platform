//! The web pages' scripts and style sheets, which the program holds compressed (specification 52
//! RC-64): `build.rs` compresses them, and a browser gets them so.

use std::borrow::Cow;
use std::io::{Cursor, Read as _};

use flate2::read::GzDecoder;
use tiny_http::{Header, Request, Response, StatusCode};

/// A script or a style sheet, compressed with gzip.
#[derive(Clone, Copy)]
pub(super) struct StoredText(pub(super) &'static [u8]);

/// The [`StoredText`] of a file of `web/ui`, or of a style sheet in parts, as `build.rs` names it.
macro_rules! stored_text {
    ($file:literal) => {
        $crate::web::stored_text::StoredText(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/web/",
            $file,
            ".gz"
        )))
    };
}
pub(super) use stored_text;

impl StoredText {
    /// The text itself.
    pub(super) fn bytes(self) -> Vec<u8> {
        let mut text = Vec::new();
        GzDecoder::new(self.0)
            .read_to_end(&mut text)
            .expect("the build compressed it");
        text
    }

    /// The answer to `request`: the compressed text for a client that takes it, and the text itself
    /// for another.
    pub(super) fn answer(self, request: &Request) -> Response<Cursor<Cow<'static, [u8]>>> {
        let mut headers = vec![header("Vary", "Accept-Encoding")];
        let body = if takes_gzip(request.headers()) {
            headers.push(header("Content-Encoding", "gzip"));
            Cow::Borrowed(self.0)
        } else {
            Cow::Owned(self.bytes())
        };
        let length = body.len();
        Response::new(
            StatusCode(200),
            headers,
            Cursor::new(body),
            Some(length),
            None,
        )
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("an ASCII header")
}

/// Whether a request with `headers` takes gzip (RFC 9110 §12.5.3): its `Accept-Encoding` names it, or
/// else `*`, with a weight above 0. A request without the field gets the text itself, as a client that
/// does not say so may not unpack it.
fn takes_gzip(headers: &[Header]) -> bool {
    let named = |names: &[&str]| {
        headers
            .iter()
            .filter(|header| header.field.equiv("Accept-Encoding"))
            .flat_map(|header| header.value.as_str().split(','))
            .find_map(|coding| {
                let (name, weight) = coding.split_once(';').unwrap_or((coding, "q=1"));
                let weight = weight.trim().to_ascii_lowercase();
                let weight = weight.strip_prefix("q=").map(str::parse::<f32>);
                let takes = matches!(weight, Some(Ok(weight)) if weight > 0.0 && weight <= 1.0);
                names
                    .iter()
                    .any(|wanted| name.trim().eq_ignore_ascii_case(wanted))
                    .then_some(takes)
            })
    };
    named(&["gzip", "x-gzip"])
        .or_else(|| named(&["*"]))
        .unwrap_or(false)
}

#[cfg(test)]
#[path = "stored_text_tests.rs"]
mod tests;
