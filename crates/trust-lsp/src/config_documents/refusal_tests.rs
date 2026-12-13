//! Where the diagnostic of the runtime's refusal of a configuration document is, and what it says
//! (specification 14 §6.6.12; specification 25 §12.3). Each expected place is the heading, key or
//! value that the specification's rules name, found in the document below by hand.

use serde_json::Value;
use tower_lsp::lsp_types::{DiagnosticSeverity, NumberOrString, Position, Range};
use trust_runtime::config::ConfigRefusal;

use super::{diagnostic, name_of_word, quoted_texts, Name};

/// The range of the `occurrence`-th `needle` in `text`, from 0, whose lines hold no character
/// outside ASCII.
fn range_of(text: &str, needle: &str, occurrence: usize) -> Range {
    let start = text
        .match_indices(needle)
        .nth(occurrence)
        .map(|(start, _)| start)
        .expect(needle);
    let line = text[..start].matches('\n').count() as u32;
    let column = (start - text[..start].rfind('\n').map_or(0, |newline| newline + 1)) as u32;
    Range::new(
        Position::new(line, column),
        Position::new(line, column + needle.len() as u32),
    )
}

/// The range of the diagnostic of `refusal` of `text`, whose settings `schema` describes.
fn place(text: &str, schema: &Value, refusal: &ConfigRefusal) -> Range {
    diagnostic(text, schema, "config.runtime", refusal).range
}

/// A refusal of a setting's value: the runtime's `message`, without bytes.
fn refused(message: &str) -> ConfigRefusal {
    ConfigRefusal {
        message: message.into(),
        span: None,
    }
}

fn runtime_schema() -> Value {
    trust_runtime::config::runtime_toml_schema()
}

/// The diagnostic is an error from truST with the code of Compile's issue for the file and the
/// runtime's message, on the bytes that TOML's reading names: a misspelt key, the point where the
/// reading of a text without its closing `"` stops, the end of its line, and a value of the wrong
/// kind. Wrong behaviour caught: a warning that Start's gate ignores, another code than Compile's,
/// or TOML's place lost, so that the error marks the first line or the key of the quoted value.
#[test]
fn toml_bytes_give_the_place_of_the_error() {
    let text = "[resource]\nname = \"main\"\ncycle_intervall_ms = 100\n";
    let refusal = trust_runtime::config::runtime_toml_refusal(text).expect("a refusal");
    let diagnostic = diagnostic(text, &runtime_schema(), "config.runtime", &refusal);
    assert_eq!(diagnostic.range, range_of(text, "cycle_intervall_ms", 0));
    assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::ERROR));
    assert_eq!(
        diagnostic.code,
        Some(NumberOrString::String("config.runtime".into()))
    );
    assert_eq!(diagnostic.source.as_deref(), Some("truST"));
    assert!(
        diagnostic
            .message
            .starts_with("unknown field `cycle_intervall_ms`"),
        "{}",
        diagnostic.message
    );

    let unclosed = "[resource]\nname = \"main\ncycle_interval_ms = 100\n";
    let refusal = trust_runtime::config::runtime_toml_refusal(unclosed).expect("a refusal");
    assert_eq!(
        place(unclosed, &runtime_schema(), &refusal),
        Range::new(Position::new(1, 12), Position::new(1, 12))
    );
    let wrong_kind = "[resource]\nname = \"main\"\ncycle_interval_ms = \"ten\"\n";
    let refusal = trust_runtime::config::runtime_toml_refusal(wrong_kind).expect("a refusal");
    assert_eq!(
        place(wrong_kind, &runtime_schema(), &refusal),
        range_of(wrong_kind, "\"ten\"", 0)
    );
}

/// A refusal of a value marks the setting that its message names, and where the file leaves the
/// setting out, the nearest section around it that the file has. Wrong behaviour caught: the error
/// on the file's first line, away from the setting that the user typed.
#[test]
fn a_refused_value_marks_the_setting_that_its_message_names() {
    let text = "[resource]\nname = \"main\"\ncycle_interval_ms = 0\n";
    assert_eq!(
        place(
            text,
            &runtime_schema(),
            &refused("resource.cycle_interval_ms must be >= 1")
        ),
        range_of(text, "cycle_interval_ms", 0)
    );
    let tls = "[runtime.tls]\nmode = \"provisioned\"\n";
    assert_eq!(
        place(
            tls,
            &runtime_schema(),
            &refused("runtime.tls.cert_path required when TLS is enabled")
        ),
        range_of(tls, "tls", 0)
    );
}

/// Two tasks that both set `interval_ms`.
const TASKS: &str = "[[resource.tasks]]\nname = \"Fast\"\ninterval_ms = 10\n\n\
                     [[resource.tasks]]\nname = \"Slow\"\ninterval_ms = 0\n";

/// Where several entries of a list have the setting, the error marks the one in the entry that
/// holds the text that the message quotes; where the message quotes none, the nearest section
/// around them that the file has once, and else the first line. Wrong behaviour caught: the error
/// on a task that the runtime does not refuse.
#[test]
fn several_entries_mark_the_one_whose_text_the_message_quotes() {
    let schema = runtime_schema();
    assert_eq!(
        place(
            TASKS,
            &schema,
            &refused("resource.tasks[].interval_ms of task 'Slow' must be >= 1")
        ),
        range_of(TASKS, "interval_ms", 1)
    );
    let with_resource = format!("[resource]\nname = \"main\"\n\n{TASKS}");
    assert_eq!(
        place(
            &with_resource,
            &schema,
            &refused("resource.tasks[].interval_ms must be >= 1")
        ),
        range_of(&with_resource, "resource", 0)
    );
    assert_eq!(
        place(
            TASKS,
            &schema,
            &refused("resource.tasks[].interval_ms must be >= 1")
        ),
        range_of(TASKS, "[[resource.tasks]]", 0)
    );
}

/// The runtime's message `io.drivers[1].name must not be empty` names the second driver, counted
/// from 0, so the error marks that driver's `name`. Wrong behaviour caught: the first driver's
/// `name` marked, or the place in the name ignored.
#[test]
fn a_place_in_the_name_marks_that_entry() {
    let text = "[[io.drivers]]\nname = \"loopback\"\n\n[[io.drivers]]\nname = \"\"\n";
    let refusal = trust_runtime::config::io_toml_refusal(text).expect("a refusal");
    assert_eq!(refusal.message, "io.drivers[1].name must not be empty");
    let schema = trust_runtime::config::io_toml_schema();
    assert_eq!(place(text, &schema, &refusal), range_of(text, "name", 1));
}

/// One ADS connection, named `name`, which talks to port `port` and has one point bound to `var`.
fn ads_connection(name: &str, port: u32, var: &str) -> String {
    format!(
        "[[connections]]\nname = \"{name}\"\ntarget_net_id = \"5.23.91.12.1.1\"\n\
         host = \"192.0.2.10\"\nams_port = {port}\n\n[[connections.points]]\n\
         symbol = \"MAIN.Ready\"\nvar = \"{var}\"\ntype = \"BOOL\"\naccess = \"read\"\n\n"
    )
}

/// The runtime's message `connections 'line-b' ams_port must be >= 1` names the setting by its
/// last name, a key of the document, before the list's heading, and the connection by its name:
/// the error marks `ams_port` of `line-b`. Wrong behaviour caught: the `[[connections]]` heading
/// marked, or `line-a`'s port, which the runtime takes.
#[test]
fn a_single_name_marks_a_key_in_the_entry_that_the_message_quotes() {
    let text = format!(
        "{}{}",
        ads_connection("line-a", 851, "ready_a"),
        ads_connection("line-b", 0, "ready_b")
    );
    let refusal = trust_runtime::config::ads_toml_refusal(&text).expect("a refusal");
    assert_eq!(
        refusal.message,
        "connections 'line-b' ams_port must be >= 1"
    );
    let schema = trust_runtime::ads::ads_toml_schema();
    assert_eq!(
        place(&text, &schema, &refusal),
        range_of(&text, "ams_port", 1)
    );
}

/// A message that names no setting of the document but quotes a text that one key holds marks that
/// key; a message that names nothing, and quotes nothing that the document holds, marks the first
/// line. Wrong behaviour caught: no place, or one that the message does not name.
#[test]
fn a_quoted_text_or_else_the_first_line() {
    let schema = trust_runtime::config::io_toml_schema();
    let drivers = "[[io.drivers]]\nname = \"gpoi\"\n";
    assert_eq!(
        place(drivers, &schema, &refused("unknown driver 'gpoi'")),
        range_of(drivers, "name", 0)
    );
    let web = "[runtime.web]\nauth = \"token\"\n";
    assert_eq!(
        place(
            web,
            &runtime_schema(),
            &refused("the runtime refuses this file")
        ),
        range_of(web, "[runtime.web]", 0)
    );
}

/// The simulation's refusal of a plant's command `Main.Levels[1]`, which is neither an address nor
/// a program variable (specification 46 §13.1), names no setting of `simulation.toml` and quotes a
/// text that no key holds but a list does: the error marks that text, its quotes among them, in
/// the plant's `command_sources`. Where two lists hold the text, nothing tells which, and the first
/// line is marked. Wrong behaviour caught: the error on the first line, far from the plant's text,
/// or on a text that the message does not quote.
#[test]
fn a_quoted_text_in_a_list_marks_that_text() {
    let schema = trust_runtime::simulation::simulation_toml_schema();
    let text = "[simulation]\nenabled = true\n\n[[plants]]\nid = \"tank\"\n\
                model = \"gravity_tank\"\ncommand_sources = [\"Main.Levels[1]\"]\n\
                feedback_targets = [\"%IL0\"]\ninitial_state = [1.5]\n\
                initial_input = [0.0245]\n\n[plants.parameters]\narea_m2 = 0.2\n\
                outflow_coefficient_m2_sqrt_m_per_s = 0.02\n";
    let refusal = trust_runtime::config::simulation_toml_refusal(text).expect("a refusal");
    assert_eq!(
        refusal.message,
        "plant command is neither an address nor a program variable: 'Main.Levels[1]'"
    );
    assert_eq!(
        place(text, &schema, &refusal),
        range_of(text, "\"Main.Levels[1]\"", 0)
    );
    let twice = text.replacen("[\"%IL0\"]", "[\"Main.Levels[1]\"]", 1);
    assert_eq!(
        place(&twice, &schema, &refusal),
        range_of(&twice, "[simulation]", 0)
    );
}

/// The runtime's message for an empty list of OPC UA connections names the list in the brackets of
/// its heading; the document gives the list as a key, which the error marks. Wrong behaviour
/// caught: the brackets kept in the name, so that nothing matches and the first line is marked.
#[test]
fn a_name_in_a_headings_brackets_is_the_name() {
    let text = "# The OPC UA servers.\nconnections = []\n";
    let refusal = trust_runtime::config::opcua_client_toml_refusal(text).expect("a refusal");
    assert_eq!(
        refusal.message,
        "opcua_client.toml requires at least one [[connections]] entry"
    );
    let schema = trust_runtime::opcua::opcua_client_toml_schema();
    assert_eq!(
        place(text, &schema, &refusal),
        range_of(text, "connections", 0)
    );
}

/// A word of a message is read as a name without the brackets of a heading around it, a `[]` at
/// its end or a full stop after it, with the place of an entry where it gives one; a word with
/// a part that is no TOML name, or a place that is no number, is no name. Wrong behaviour caught:
/// a name missed for its punctuation, or a word such as `a.b[x]` read as a place.
#[test]
fn a_word_of_a_message_reads_as_a_name() {
    let parts = |word: &str| name_of_word(word).map(|name: Name| name.parts);
    let plain = |names: &[&str]| -> Option<Vec<(String, Option<usize>)>> {
        Some(
            names
                .iter()
                .map(|name| ((*name).to_owned(), None))
                .collect(),
        )
    };
    assert_eq!(parts("[[connections]]"), plain(&["connections"]));
    assert_eq!(parts("resource.tasks[]."), plain(&["resource", "tasks"]));
    assert_eq!(
        parts("io.drivers[1].name"),
        Some(vec![
            ("io".to_owned(), None),
            ("drivers".to_owned(), Some(1)),
            ("name".to_owned(), None)
        ])
    );
    assert_eq!(parts("a.b[x]"), None);
    assert_eq!(parts("opc.tcp://"), None);
    assert_eq!(
        quoted_texts("connections 'line-b' uses transport='plain' and `x`"),
        ["line-b", "plain", "x"]
    );
}
