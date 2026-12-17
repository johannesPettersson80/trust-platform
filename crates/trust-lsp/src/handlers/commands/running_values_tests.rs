//! Running values without a debug session (specification 14 §7.1.3): the variables that the
//! visible lines of a source name are read with one `variables.read` over the window's connection,
//! with the token that Connect authenticated with, and each is shown as the IEC 61131-3 literal of
//! the type that the source declares. Every expected value is worked out by hand from the
//! specification: 2026-12-16 is 20,803 days after 1970-01-01, so 1,797,379,200,000 ms, and 08:30 is
//! 30,600,000 ms after midnight.

use serde_json::{json, Value};
use tower_lsp::lsp_types::Url;

use super::super::run_targets::fake_runtime::{closed_endpoint, FakeRuntime};
use super::{literal, read};
use crate::state::controller::Connection;
use crate::state::ServerState;
use trust_ide::running_values::Shown;

/// The token that Connect authenticated with in these tests.
const TOKEN: &str = "viewer-token";

/// A program that the configuration runs as `Main`, with one variable of each kind that a running
/// value shows, and a global that it names through `VAR_EXTERNAL`. Its body starts on line 19.
const SOURCE: &str = "\
TYPE
    Mode : (Idle, Run, Fault);
END_TYPE

PROGRAM Line
VAR
    Running : BOOL;
    Count : DINT;
    Level : REAL;
    Wait : TIME;
    Day : DATE;
    Shift : TOD;
    Note : STRING;
    Wide : WSTRING;
    State : Mode;
END_VAR
VAR_EXTERNAL
    Alarm : BOOL;
END_VAR
Running := Count > 3 AND NOT Alarm;
Level := Level + 0.5;
Wait := Wait;
Day := Day;
Shift := Shift;
Note := Note;
Wide := Wide;
State := State;
END_PROGRAM

CONFIGURATION Plant
VAR_GLOBAL
    Alarm : BOOL;
END_VAR
RESOURCE Cpu ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

/// What the running program holds, by path, as `variables.read` gives each value.
fn held() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        ("Main.Running", "BOOL", json!(true)),
        ("Main.Count", "DINT", json!(42)),
        ("Alarm", "BOOL", json!(false)),
        ("Main.Level", "REAL", json!(1.5)),
        ("Main.Wait", "TIME", json!(1_500_000_000_i64)),
        ("Main.Day", "DATE", json!(1_797_379_200_000_i64)),
        ("Main.Shift", "TOD", json!(30_600_000)),
        ("Main.Note", "STRING", json!("it's")),
        ("Main.Wide", "WSTRING", json!("wide")),
        ("Main.State", "Mode", json!("Run")),
    ]
}

/// A runtime that answers `variables.read` with what it holds of the paths asked, and refuses a
/// read that names one of `missing` as the running program refuses a path it does not hold.
fn runtime_holding(missing: &'static [&'static str]) -> FakeRuntime {
    FakeRuntime::start(move |request| {
        let paths: Vec<String> = request["params"]["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .collect();
        let refused = paths
            .iter()
            .find(|path| missing.iter().any(|gone| gone.eq_ignore_ascii_case(path)));
        if let Some(path) = refused {
            let error = format!("unknown variable: {path}");
            return Some(json!({ "id": request["id"], "ok": false, "error": error }).to_string());
        }
        let values: Vec<Value> = paths
            .iter()
            .map(|path| {
                let (_, ty, value) = held()
                    .into_iter()
                    .find(|(held, _, _)| held.eq_ignore_ascii_case(path))
                    .expect("the program holds every path asked");
                json!({ "path": path, "type": ty, "value": value })
            })
            .collect();
        let result = json!({ "scan": 7, "time_ns": 70_000_000, "state": "running",
                             "quality": "good", "values": values });
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    })
}

/// A window connected to `endpoint` with [`TOKEN`], with [`SOURCE`] open.
fn connected_to(endpoint: &str) -> (ServerState, Url) {
    let state = ServerState::new();
    *state.controller.connection.write() = Some(Connection {
        id: 1,
        endpoint: endpoint.to_owned(),
        runtime_id: "line-3".to_owned(),
        auth_token: Some(TOKEN.to_owned()),
        debug_disabled: true,
    });
    let uri = Url::parse("file:///plant/src/line.st").expect("a file URI");
    state.open_document(uri.clone(), 1, SOURCE.to_owned());
    (state, uri)
}

/// `runningValues` for lines `first` to `last` of `uri` on the target at `endpoint`, online.
fn ask(uri: &Url, endpoint: &str, first: u32, last: u32) -> Value {
    json!({
        "uri": uri,
        "range": { "start": { "line": first, "character": 0 },
                   "end": { "line": last + 1, "character": 0 } },
        "runtimeMode": "online",
        "endpoint": endpoint,
        "projectEndpoint": "",
    })
}

/// Each value of `answer` as the source text it stands after and its text.
fn shown(answer: &Value) -> Vec<(String, String)> {
    let lines: Vec<&str> = SOURCE.lines().collect();
    answer["values"]
        .as_array()
        .expect("values")
        .iter()
        .map(|value| {
            let range = &value["range"];
            let line = lines[range["start"]["line"].as_u64().expect("a line") as usize];
            let start = range["start"]["character"].as_u64().expect("a start") as usize;
            let end = range["end"]["character"].as_u64().expect("an end") as usize;
            let text = value["text"].as_str().expect("a text").to_owned();
            (line[start..end].to_owned(), text)
        })
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect()
}

/// §7.1.3: the body's variables are read once, each path once in the order the source names it:
/// a program's variable by its instance's name, the global that `VAR_EXTERNAL` names by its own;
/// each is shown after its name as the literal of its declared type. Catches a read per variable
/// or a path asked twice, a program variable named by its program instead of its instance, a read
/// without the connection's token, and values shown in JSON's form (`1500000000`, `true`,
/// `"it's"`) instead of IEC 61131-3's.
#[test]
fn the_visible_lines_are_read_once_and_shown_as_iec_literals() {
    let runtime = runtime_holding(&[]);
    let (state, uri) = connected_to(&runtime.endpoint);
    let answer = read(&state, ask(&uri, &runtime.endpoint, 19, 26)).expect("an answer");
    assert_eq!(answer["connected"], true, "{answer}");
    assert_eq!(
        shown(&answer),
        pairs(&[
            ("Running", " = TRUE"),
            ("Count", " = 42"),
            ("Alarm", " = FALSE"),
            ("Level", " = 1.5"),
            ("Level", " = 1.5"),
            ("Wait", " = T#1500ms"),
            ("Wait", " = T#1500ms"),
            ("Day", " = D#2026-12-16"),
            ("Day", " = D#2026-12-16"),
            ("Shift", " = TOD#08:30:00.000"),
            ("Shift", " = TOD#08:30:00.000"),
            ("Note", " = 'it$'s'"),
            ("Note", " = 'it$'s'"),
            ("Wide", " = \"wide\""),
            ("Wide", " = \"wide\""),
            ("State", " = Run"),
            ("State", " = Run"),
        ])
    );
    let first = &answer["values"][0]["range"];
    assert_eq!(
        first,
        &json!({ "start": { "line": 19, "character": 0 },
                               "end": { "line": 19, "character": 7 } })
    );
    let requests = runtime.requests();
    assert_eq!(requests.len(), 1, "one read: {requests:?}");
    assert_eq!(requests[0]["type"], "variables.read");
    assert_eq!(requests[0]["auth"], TOKEN);
    assert_eq!(
        requests[0]["params"],
        json!({ "paths": ["Main.Running", "Main.Count", "Alarm", "Main.Level", "Main.Wait",
                          "Main.Day", "Main.Shift", "Main.Note", "Main.Wide", "Main.State"] })
    );
}

/// §7.1.3: only the variables of the lines asked are read: line 20 names `Level` twice.
/// Catches a read of the whole source for a few visible lines.
#[test]
fn only_the_lines_asked_are_read() {
    let runtime = runtime_holding(&[]);
    let (state, uri) = connected_to(&runtime.endpoint);
    let answer = read(&state, ask(&uri, &runtime.endpoint, 20, 20)).expect("an answer");
    assert_eq!(
        shown(&answer),
        pairs(&[("Level", " = 1.5"), ("Level", " = 1.5")])
    );
    assert_eq!(
        runtime.requests()[0]["params"],
        json!({ "paths": ["Main.Level"] })
    );
}

/// §7.1.3: a path that the running program does not hold, as after an edit that was not
/// downloaded, refuses the whole read with its name; the language server reads again without it,
/// and the other variables keep their values. Catches every running value lost while one new
/// variable waits for its download, and a read that never ends when the runtime keeps refusing.
#[test]
fn a_path_the_running_program_does_not_hold_is_read_again_without_it() {
    let runtime = runtime_holding(&["main.count", "MAIN.NOTE"]);
    let (state, uri) = connected_to(&runtime.endpoint);
    let answer = read(&state, ask(&uri, &runtime.endpoint, 19, 19)).expect("an answer");
    assert_eq!(
        shown(&answer),
        pairs(&[("Running", " = TRUE"), ("Alarm", " = FALSE")])
    );
    let asked: Vec<Value> = runtime
        .requests()
        .iter()
        .map(|request| request["params"]["paths"].clone())
        .collect();
    assert_eq!(
        asked,
        vec![
            json!(["Main.Running", "Main.Count", "Alarm"]),
            json!(["Main.Running", "Alarm"])
        ]
    );

    let nothing_held = runtime_holding(&["Main.Running", "Main.Count", "Alarm"]);
    let (state, uri) = connected_to(&nothing_held.endpoint);
    let answer = read(&state, ask(&uri, &nothing_held.endpoint, 19, 19)).expect("an answer");
    assert_eq!(
        answer,
        json!({ "ok": true, "connected": true, "values": [] })
    );
    assert_eq!(
        nothing_held.requests().len(),
        3,
        "one read for each refused path"
    );
}

/// §7.1.3: running values are read only over the window's connection to the runtime that the
/// settings name online; another endpoint, simulate mode and a window without a connection read
/// nothing. Catches a source that shows another runtime's values, and values read outside Connect.
#[test]
fn only_the_selected_runtime_over_the_window_connection_is_read() {
    let runtime = runtime_holding(&[]);
    let (_held, other) = closed_endpoint();
    let (state, uri) = connected_to(&runtime.endpoint);
    let not_connected = json!({ "ok": true, "connected": false });
    assert_eq!(
        read(&state, ask(&uri, &other, 19, 26)).expect("an answer"),
        not_connected
    );
    let mut simulate = ask(&uri, &runtime.endpoint, 19, 26);
    simulate["runtimeMode"] = json!("simulate");
    assert_eq!(read(&state, simulate).expect("an answer"), not_connected);
    assert_eq!(runtime.connections(), 0);
}

/// §7.1.3: a read without an answer is `connection_lost`, and a refusal that names no path, such
/// as a runtime that has completed no scan yet, is `request_failed` with the runtime's words.
/// Catches a lost runtime shown as stale values, and a refusal taken for a missing path.
#[test]
fn a_failed_read_is_a_lost_connection_or_the_runtimes_refusal() {
    let (_held, gone) = closed_endpoint();
    let (state, uri) = connected_to(&gone);
    let answer = read(&state, ask(&uri, &gone, 19, 26)).expect("an answer");
    assert_eq!(answer["failure"]["kind"], "connection_lost", "{answer}");

    let starting = FakeRuntime::start(|request| {
        Some(json!({ "id": request["id"], "ok": false, "error": "no completed scan" }).to_string())
    });
    let (state, uri) = connected_to(&starting.endpoint);
    let answer = read(&state, ask(&uri, &starting.endpoint, 19, 26)).expect("an answer");
    assert_eq!(answer["failure"]["kind"], "request_failed", "{answer}");
    assert_eq!(
        answer["failure"]["message"],
        "Running values request failed: no completed scan"
    );
    assert_eq!(starting.requests().len(), 1);
}

/// §7.1.3: the long forms and the values that no JSON number holds are shown as IEC 61131-3 writes
/// them, and a value whose JSON form does not fit the type that the source declares is not shown.
/// Catches an `LTIME` shown as a `TIME`, a real number without its decimal point, and a number
/// shown for a variable that the source declares as a text.
#[test]
fn each_form_is_the_literal_of_the_declared_type() {
    let cases = [
        (
            Shown::Duration { long: true },
            json!(2_000_000_000),
            Some("LT#2s"),
        ),
        (
            Shown::Date { long: true },
            json!(1_797_379_200_000_000_000_i64),
            Some("LD#2026-12-16"),
        ),
        (
            Shown::TimeOfDay { long: true },
            json!(30_600_000_000_000_i64),
            Some("LTOD#08:30:00.000000000"),
        ),
        (
            Shown::DateAndTime { long: false },
            json!(1_797_409_800_000_i64),
            Some("DT#2026-12-16-08:30:00.000"),
        ),
        (Shown::Number, json!(2.0), Some("2.0")),
        (
            Shown::Number,
            json!(18_446_744_073_709_551_615_u64),
            Some("18446744073709551615"),
        ),
        (Shown::Number, json!("NaN"), Some("NaN")),
        (Shown::Text { wide: false }, json!(12), None),
        (Shown::Bool, json!(1), None),
        (Shown::Number, json!("fast"), None),
    ];
    for (shown, value, expected) in cases {
        assert_eq!(
            literal(shown, &value).as_deref(),
            expected,
            "{shown:?} of {value}"
        );
    }
}
