//! The debug adapter's log (specification 13, "The adapter's log"): a line that nobody reads is dropped.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// Specification 13: the log's pipe is closed before the adapter starts, so its first line already finds
/// it closed, as the lines of a session's end do once VS Code has closed it. The adapter answers and ends
/// as if they were read. Catches the panic 'failed printing to stderr: Broken pipe', which ended the thread
/// that logged, and the whole adapter when it logged again on its way out.
#[test]
fn an_adapter_whose_log_nobody_reads_serves_its_session() {
    let (reader, log) = std::io::pipe().expect("a pipe");
    drop(reader);
    let mut adapter = Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-debug")
            .expect("Cargo must provide trust-debug binary while executing integration tests"),
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(log)
    .spawn()
    .expect("the trust-debug binary");
    let mut requests = adapter.stdin.take().expect("its stdin");
    let mut answers = BufReader::new(adapter.stdout.take().expect("its stdout"));
    for (seq, command) in [(1, "initialize"), (2, "disconnect")] {
        let request = format!(
            r#"{{"seq":{seq},"type":"request","command":"{command}","arguments":{{"adapterID":"st"}}}}"#
        );
        write!(
            requests,
            "Content-Length: {}\r\n\r\n{request}",
            request.len()
        )
        .and_then(|()| requests.flush())
        .unwrap_or_else(|error| panic!("the adapter takes '{command}': {error}"));
        let answer = answer_to(&mut answers, seq);
        assert!(answer.contains(r#""success":true"#), "{command}: {answer}");
    }
    drop(requests);
    let status = adapter.wait().expect("the adapter ends");
    assert!(status.success(), "{status:?}");
}

/// The next message that answers the request `seq`; the events before it are passed over.
fn answer_to(messages: &mut impl BufRead, seq: u32) -> String {
    loop {
        let mut length = 0;
        loop {
            let mut line = String::new();
            let read = messages.read_line(&mut line).expect("a header");
            assert!(read > 0, "the adapter ended before it answered {seq}");
            match line.trim_end().strip_prefix("Content-Length:") {
                Some(value) => length = value.trim().parse().expect("a length"),
                None if line.trim_end().is_empty() => break,
                None => {}
            }
        }
        let mut message = vec![0; length];
        messages.read_exact(&mut message).expect("the message");
        let message = String::from_utf8(message).expect("text");
        if message.contains(&format!(r#""request_seq":{seq}"#)) {
            return message;
        }
    }
}
