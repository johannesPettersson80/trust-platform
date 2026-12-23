//! Specification 52 RC-64, with RFC 9110 §12.5.3: which clients get a script compressed.

use super::{header, takes_gzip};

#[test]
fn a_client_gets_gzip_when_it_says_that_it_takes_it() {
    // By RFC 9110: a coding without a weight has 1, `*` stands for each coding that is not named, a
    // weight of 0 means "not acceptable", and names are read without regard to case. A weight that is
    // none, from 0 to 1 behind `q=` (§12.4.2), says nothing, so the client gets the text. Catches a
    // client that says no and gets bytes it cannot read, one of several fields that is passed over, and
    // a client without the field that gets compressed bytes.
    for (fields, taken) in [
        (&[][..], false),
        (&[""], false),
        (&["gzip"], true),
        (&["GZip"], true),
        (&["x-gzip"], true),
        (&["gzip, deflate, br, zstd"], true),
        (&["br;q=1.0, gzip;q=0.8, *;q=0.1"], true),
        (&["gzip; q=0.001"], true),
        (&["*"], true),
        (&["deflate", "gzip"], true),
        (&["identity"], false),
        (&["deflate, br"], false),
        (&["gzipped"], false),
        (&["gzip;q=0"], false),
        (&["gzip; Q=0.000"], false),
        (&["*;q=0"], false),
        (&["*, gzip;q=0"], false),
        (&["gzip;q=high"], false),
        (&["identity, *;1"], false),
        (&["gzip;q=2"], false),
    ] {
        let headers: Vec<_> = fields
            .iter()
            .map(|field| header("Accept-Encoding", field))
            .collect();
        assert_eq!(takes_gzip(&headers), taken, "{fields:?}");
    }
    assert!(!takes_gzip(&[header("Accept", "gzip")]), "another field");
}
