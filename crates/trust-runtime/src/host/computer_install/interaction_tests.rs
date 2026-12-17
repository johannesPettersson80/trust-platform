//! Specification 34 TARGET-11, "Command line": with `--json` each question is one JSON line on
//! the output and each answer one line on the input; an input that ends, or an answer of another
//! shape, refuses.

use serde_json::{json, Value};

use super::super::events::Step;
use super::*;

fn lines(output: Vec<u8>) -> Vec<Value> {
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn the_panel_answers_each_question_on_a_line_of_its_own() {
    let input = b"{\"host_key\":true}\n{\"password\":\"temppwd\"}\n".as_slice();
    let mut panel = JsonLines::new(input, Vec::new());
    assert!(panel.confirm_host_key("192.168.7.2", "SHA256:abc"));
    assert_eq!(
        panel.password("debian", "192.168.7.2"),
        Some(String::from("temppwd"))
    );
    panel.report(&Event::Removed);
    assert_eq!(
        lines(panel.into_output()),
        [
            json!({"ask": "host_key", "computer": "192.168.7.2", "fingerprint": "SHA256:abc"}),
            json!({"ask": "password", "user": "debian", "computer": "192.168.7.2"}),
            json!({"result": "removed"}),
        ]
    );
}

#[test]
fn an_ended_input_or_another_answer_refuses() {
    // Catches a confirmation taken from a password answer, or a password from a refusal.
    let input = b"{\"password\":\"x\"}\n{\"host_key\":true}\n".as_slice();
    let mut panel = JsonLines::new(input, Vec::new());
    assert!(!panel.confirm_host_key("192.168.7.2", "SHA256:abc"));
    assert_eq!(panel.password("debian", "192.168.7.2"), None);
    assert!(!panel.confirm_host_key("192.168.7.2", "SHA256:abc"));
    assert_eq!(panel.password("debian", "192.168.7.2"), None);
}

/// An output that the panel closed: every write fails.
struct Closed;

impl std::io::Write for Closed {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

#[test]
fn a_question_that_the_panel_did_not_get_is_refused() {
    // Catches a host key confirmed, or a password taken, from a line the panel wrote before it
    // closed its end, as the answer to a question it never saw.
    let input = b"{\"host_key\":true}\n{\"password\":\"temppwd\"}\n".as_slice();
    let mut panel = JsonLines::new(input, Closed);
    panel.report(&Event::Removed);
    assert!(!panel.confirm_host_key("192.168.7.2", "SHA256:abc"));
    assert_eq!(panel.password("debian", "192.168.7.2"), None);
}

#[test]
fn a_line_carries_the_words_that_the_texts_give_for_it() {
    // "Command line": a line that a person reads carries `text`, so that the panel shows the
    // terminal's words. Catches the words left out, written on a line that has none (a step that
    // is done), or put in place of the line's own fields.
    let input = b"{\"host_key\":true}\n".as_slice();
    let mut panel = JsonLines::new(input, Vec::new()).with_texts(|event| match event {
        Event::Started(_) => Some(String::from("Connecting to 192.168.7.2 on port 22")),
        Event::AskHostKey { computer, .. } => Some(format!("{computer} is not known to truST.")),
        _ => None,
    });
    panel.report(&Event::Started(Step::Connect));
    panel.report(&Event::Done(Step::Connect));
    assert!(panel.confirm_host_key("192.168.7.2", "SHA256:abc"));
    assert_eq!(
        lines(panel.into_output()),
        [
            json!({"step": "connect", "state": "started",
                   "text": "Connecting to 192.168.7.2 on port 22"}),
            json!({"step": "connect", "state": "done"}),
            json!({"ask": "host_key", "computer": "192.168.7.2", "fingerprint": "SHA256:abc",
                   "text": "192.168.7.2 is not known to truST."}),
        ]
    );
}
