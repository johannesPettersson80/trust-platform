//! What a form says when its values are refused (specification 25 §5.14): what to correct, by the name of
//! the field, or the one question that is open. The projects are folders of the tests, and a saved
//! connection reaches nobody: the broker's address is one that no network has (RFC 5737).

use std::time::Instant;

use serde_json::{json, Value};

use super::config::{configured_topology, request, seen_in, RUNTIME};
use crate::actions::act;
use crate::request::{ActOp, ActRequest};
use crate::test_project::TempFolder;
use crate::view::types::{ActReply, Emphasis, Op, Tone};

const BROKER: &str = "192.0.2.10";

/// `action` of the MQTT form on `RUNTIME`, as a user leaves it who typed only the broker's address.
fn with_broker(action: &str) -> ActRequest {
    let mut asked = request(
        action,
        json!({ "form": format!("mqtt@{RUNTIME}"), "protocol": "mqtt", "runtime": RUNTIME }),
    );
    for (field, value) in [
        ("broker", json!(BROKER)),
        ("topic_in", json!("trust/io/in")),
        ("topic_out", json!("trust/io/out")),
        ("tls", json!(false)),
        ("allow_insecure_remote", json!(false)),
        ("reconnect_ms", json!(500)),
        ("keep_alive_s", json!(5)),
    ] {
        asked.values.insert(field.to_owned(), value);
    }
    asked
}

fn answer(project: &TempFolder, asked: ActRequest) -> ActReply {
    let (mut panel, _view) = seen_in(project, Some(configured_topology(false)), Vec::new());
    act(panel.session("dc-test", Instant::now()), asked)
}

/// A broker on another computer without encryption is the most usual one. The form says who can read
/// what and goes on with one button, and only the user's yes is written. Catches `allow_insecure_remote:
/// must be true …`, which sends the user to look for a switch under the fold, and a connection that is
/// made without the question.
#[test]
fn a_broker_without_encryption_is_one_question_with_one_button() {
    let project = TempFolder::new("without-encryption");
    let asked = with_broker("connection.save");
    let values = asked.values.clone();
    let reply = answer(&project, asked);
    assert!(!reply.ok && !reply.close_pane);
    let question = reply.notice.expect("a question");
    assert_eq!(
        (question.tone, question.text.as_str()),
        (Tone::Warning, "This connection is not encrypted.")
    );
    assert_eq!(
        question.detail.as_deref(),
        Some(
            "Others on the network can read its values, and its password if it has one. When the \
             broker offers encryption, turn on Encrypt instead."
        )
    );
    assert!(question.field_errors.is_empty(), "nothing is wrong");
    let [go_on] = question.actions.as_slice() else {
        panic!("one button: {:?}", question.actions);
    };
    assert_eq!(
        (go_on.label.as_str(), go_on.emphasis),
        ("Continue without encryption", Emphasis::Primary)
    );
    assert!(
        !project.join("io.toml").exists(),
        "nothing is written before the answer"
    );

    let Op::Rust { action, payload } = go_on.op.clone() else {
        panic!("the button saves");
    };
    assert_eq!(action, "connection.save");
    let mut yes = request("connection.save", Value::Null);
    yes.op = ActOp { action, payload };
    yes.values = values;
    let reply = answer(&project, yes);
    assert!(reply.ok && reply.close_pane, "{reply:?}");
    let io = std::fs::read_to_string(project.join("io.toml")).expect("the connection was saved");
    let io: toml::Value = toml::from_str(&io).expect("valid TOML");
    let drivers = io["io"]["drivers"].as_array().expect("the drivers");
    let broker = drivers
        .iter()
        .find(|driver| driver["name"].as_str() == Some("mqtt"))
        .expect("the broker");
    assert_eq!(broker["params"]["broker"].as_str(), Some("192.0.2.10:1883"));
    assert_eq!(
        broker["params"]["allow_insecure_remote"].as_bool(),
        Some(true)
    );
}

/// What is wrong is corrected first, in a sentence that names the field as the form does. Catches the
/// key of the file, `keep_alive_s: must be …`, and a question whose answer leads to the next refusal.
#[test]
fn a_wrong_value_is_named_as_the_form_names_it() {
    let project = TempFolder::new("named-as-the-form");
    let mut asked = with_broker("connection.save");
    asked
        .values
        .insert("keep_alive_s".to_owned(), json!(70_000));
    let refused = answer(&project, asked).notice.expect("a reason");
    assert_eq!(refused.tone, Tone::Error);
    assert!(refused.actions.is_empty(), "no way on past a wrong value");
    let [wrong] = refused.field_errors.as_slice() else {
        panic!("one wrong field: {:?}", refused.field_errors);
    };
    assert_eq!(wrong.field, "keep_alive_s");
    assert!(
        wrong
            .message
            .starts_with("\"Checks the connection every\" must be a whole number")
            && wrong.message.ends_with('.'),
        "{}",
        wrong.message
    );
    assert!(!wrong.message.contains("keep_alive_s"), "{}", wrong.message);
    assert_eq!(refused.text, wrong.message);
}
