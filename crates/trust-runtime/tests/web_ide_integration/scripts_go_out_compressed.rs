//! Specification 52 RC-64: the web pages' scripts and style sheets go out compressed to a client that
//! takes gzip, and as they are to every other.

use std::io::{Read as _, Write as _};

use super::*;

/// The head of the answer to `GET path`, in small letters, and its body, for a client that sends
/// `fields` beside `Host`. HTTP/1.0 keeps the body in one piece.
fn fetch(base: &str, path: &str, fields: &str) -> (String, Vec<u8>) {
    let address = base.trim_start_matches("http://");
    let mut stream = std::net::TcpStream::connect(address).expect("connect to the runtime");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    write!(
        stream,
        "GET {path} HTTP/1.0\r\nHost: {address}\r\n{fields}\r\n"
    )
    .expect("the request");
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).expect("the answer");
    let end = answer
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .expect("the end of the head");
    let head = String::from_utf8_lossy(&answer[..end]).to_lowercase();
    (head, answer.split_off(end + 4))
}

#[test]
fn a_script_goes_out_compressed_only_to_a_client_that_takes_gzip() {
    // Gzip takes each of these files to a quarter or a third. Catches compressed bytes without the field
    // that names them, which a browser would run as a script, bytes that a client did not ask for, an
    // answer that a cache would give to both kinds of client, and a style sheet that a browser does not
    // take because it is called a script.
    let project = make_project("compressed-scripts");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let script = "application/javascript";
    for (path, file, kind) in [
        (
            "/ide/assets/ide-monaco.20260215.js",
            "assets/ide-monaco.20260215.js",
            script,
        ),
        (
            "/ide/assets/ide-monaco.20260215.css",
            "assets/ide-monaco.20260215.css",
            "text/css",
        ),
        (
            "/hmi/modules/hmi-drawing.js",
            "modules/hmi-drawing.js",
            script,
        ),
        (
            "/hmi/modules/hmi-display.js",
            "modules/hmi-display.js",
            script,
        ),
    ] {
        let pages = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/web/ui");
        let text = std::fs::read(pages.join(file)).expect("the file");

        let (head, body) = fetch(&base, path, "Accept-Encoding: gzip, br\r\n");
        assert!(head.starts_with("http/1.0 200 "), "{path}: {head}");
        for field in [
            "content-encoding: gzip".to_string(),
            format!("content-type: {kind}"),
            "vary: accept-encoding".to_string(),
            format!("content-length: {}", body.len()),
        ] {
            assert!(
                head.lines().any(|line| line == field),
                "{path}: {field}\n{head}"
            );
        }
        assert!(body.len() < text.len() / 2, "{path}: {} bytes", body.len());
        let mut unpacked = Vec::new();
        flate2::read::GzDecoder::new(body.as_slice())
            .read_to_end(&mut unpacked)
            .expect("gzip");
        assert!(unpacked == text, "{path} unpacks to another text");

        for fields in [
            "",
            "Accept-Encoding: identity\r\n",
            "Accept-Encoding: gzip;q=0\r\n",
        ] {
            let (head, body) = fetch(&base, path, fields);
            assert!(
                !head.contains("content-encoding"),
                "{path}, {fields:?}: {head}"
            );
            assert!(body == text, "{path}, {fields:?}: another text");
        }
    }
    let _ = std::fs::remove_dir_all(project);
}
