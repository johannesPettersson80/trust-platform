//! Specification 34 TARGET-11, "Command line": the JSON lines of `--json`, compared as JSON
//! values with the shapes the specification gives.

use serde_json::{json, Value};

use super::*;

fn value(line: &str) -> Value {
    assert!(!line.contains('\n'), "one line: {line}");
    serde_json::from_str(line).expect("JSON")
}

#[test]
fn each_step_is_a_json_line_with_the_specifications_name() {
    // The steps `connect`, `sign_in`, `check`, `package`, `send`, `install`, `service`, `ready`
    // and `remove`, each `{"step":<step>,"state":"started"|"done"}`. Catches a renamed step, which
    // the panel would not show.
    let steps = [
        (Step::Connect, "connect"),
        (Step::SignIn, "sign_in"),
        (Step::Check, "check"),
        (Step::Package, "package"),
        (Step::Send, "send"),
        (Step::Install, "install"),
        (Step::Service, "service"),
        (Step::Ready, "ready"),
        (Step::Remove, "remove"),
    ];
    for (step, name) in steps {
        assert_eq!(
            value(&Event::Started(step).json_line()),
            json!({"step": name, "state": "started"})
        );
        assert_eq!(
            value(&Event::Done(step).json_line()),
            json!({"step": name, "state": "done"})
        );
    }
}

#[test]
fn progress_reports_its_bytes_and_a_total_or_null() {
    assert_eq!(
        value(
            &Event::Progress {
                step: Step::Send,
                bytes: 1_048_576,
                total: Some(47_185_920)
            }
            .json_line()
        ),
        json!({"step": "send", "bytes": 1_048_576, "total": 47_185_920})
    );
    assert_eq!(
        value(
            &Event::Progress {
                step: Step::Package,
                bytes: 0,
                total: None
            }
            .json_line()
        ),
        json!({"step": "package", "bytes": 0, "total": null})
    );
}

#[test]
fn the_questions_and_the_ends_have_the_specifications_shapes() {
    assert_eq!(
        value(
            &Event::AskHostKey {
                computer: String::from("192.168.7.2"),
                fingerprint: String::from("SHA256:9dCcntjFjk8h/66cnys/e+ytdU3xSnwtKnC5bG4oAwI"),
            }
            .json_line()
        ),
        json!({"ask": "host_key", "computer": "192.168.7.2",
               "fingerprint": "SHA256:9dCcntjFjk8h/66cnys/e+ytdU3xSnwtKnC5bG4oAwI"})
    );
    assert_eq!(
        value(
            &Event::AskPassword {
                user: String::from("debian"),
                computer: String::from("192.168.7.2"),
            }
            .json_line()
        ),
        json!({"ask": "password", "user": "debian", "computer": "192.168.7.2"})
    );
    let sum = "a".repeat(64);
    assert_eq!(
        value(
            &Event::Installed {
                runtime: String::from("plc"),
                endpoint: String::from("tls://192.168.7.2:9901"),
                cert_sha256: sum.clone(),
                token: String::from("token-43"),
                version: String::from("0.46.0"),
            }
            .json_line()
        ),
        json!({"result": "installed", "runtime": "plc", "endpoint": "tls://192.168.7.2:9901",
               "cert_sha256": sum, "token": "token-43", "version": "0.46.0"})
    );
    assert_eq!(
        value(
            &Event::Updated {
                version: String::from("0.46.0"),
                previous: Some(String::from("0.45.0")),
            }
            .json_line()
        ),
        json!({"result": "updated", "version": "0.46.0"})
    );
    assert_eq!(
        value(&Event::Removed.json_line()),
        json!({"result": "removed"})
    );
    // A reason over two lines, such as a journal's, stays one JSON line.
    assert_eq!(
        value(
            &Event::Failed {
                step: Step::Ready,
                error: String::from("first\nsecond"),
            }
            .json_line()
        ),
        json!({"result": "failed", "step": "ready", "error": "first\nsecond"})
    );
}

#[test]
fn answers_of_the_specifications_shapes_are_read_and_anything_else_refuses() {
    // TARGET-11: `{"host_key":true}`, `{"host_key":false}` and `{"password":<password>}`; an
    // answer of another shape is a refusal. Catches an install that takes `"yes"` or an object
    // with more members as a confirmation.
    assert_eq!(
        Answer::parse("{\"host_key\":true}"),
        Some(Answer::HostKey(true))
    );
    assert_eq!(
        Answer::parse("{\"host_key\":false}\n"),
        Some(Answer::HostKey(false))
    );
    assert_eq!(
        Answer::parse("{\"password\":\"s3cret pass\"}"),
        Some(Answer::Password(String::from("s3cret pass")))
    );
    for refused in [
        "",
        "yes",
        "{\"host_key\":\"yes\"}",
        "{\"host_key\":1}",
        "{\"host_key\":true,\"password\":\"x\"}",
        "{\"password\":null}",
        "[true]",
    ] {
        assert_eq!(Answer::parse(refused), None, "{refused}");
    }
}

#[test]
fn debug_output_never_shows_a_password_or_a_token() {
    // TARGET-11: the password is never written to a log; the token is shown once, at the end.
    let answer = format!("{:?}", Answer::Password(String::from("s3cret")));
    assert!(!answer.contains("s3cret"), "{answer}");
    let installed = format!(
        "{:?}",
        Event::Installed {
            runtime: String::from("plc"),
            endpoint: String::from("tls://192.168.7.2:9901"),
            cert_sha256: "b".repeat(64),
            token: String::from("t0ken-value"),
            version: String::from("0.46.0"),
        }
    );
    assert!(!installed.contains("t0ken-value"), "{installed}");
}
