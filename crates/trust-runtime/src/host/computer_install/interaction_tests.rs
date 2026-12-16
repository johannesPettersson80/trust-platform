//! Specification 34 TARGET-11, "Command line": with `--json` each question is one JSON line on
//! the output and each answer one line on the input; an input that ends, or an answer of another
//! shape, refuses.

use serde_json::{json, Value};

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
