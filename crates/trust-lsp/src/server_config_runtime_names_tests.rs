//! Specification 25 §12.6, the names of `runtime.toml` that the runtime reads besides the mesh's:
//! an HMI write rule's `path`, an alert's `variable` and the OpenOT producers. Each goes to the
//! declaration of what it names and shows its hover, is underlined where it names nothing as its
//! setting names something, and is renamed with what it names. An alert's `variable` is also
//! underlined where it names a value that the historian does not compare (specification 11,
//! "Runtime historian recording and export contract"). Each expected place, message and line is
//! worked out by hand from the sources of the parent module and `LINE` below.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use tower_lsp::lsp_types::*;

use super::super::StLanguageServer;
use super::rename::{renamed, with_lines};
use super::underline::{pulled, underlines, Underline};
use super::{
    declared, definition, hover, open_example, open_project, position, range, CONFIGURATION, MAIN,
    SOURCES, TYPES,
};
use crate::test_support::test_client;

/// A source beside those of the parent module: globals of a string, an enumeration, a time, a
/// reference and an instance of a block with a property.
const LINE: &str = "\
TYPE
    LineState : (Idle, Running);
END_TYPE

FUNCTION_BLOCK Valve
VAR
    Position : REAL;
END_VAR
PUBLIC PROPERTY Setpoint : REAL
GET
    Setpoint := Position;
END_GET
SET
    Position := Setpoint;
END_SET
END_PROPERTY
END_FUNCTION_BLOCK

VAR_GLOBAL
    Label : STRING;
    State : LineState;
    Started : TIME;
    Target : REF_TO INT;
    Valve1 : Valve;
END_VAR
";

/// The sources of the parent module and `LINE`.
const SOURCES_AND_LINE: [(&str, &str); 6] = [
    SOURCES[0],
    SOURCES[1],
    SOURCES[2],
    SOURCES[3],
    SOURCES[4],
    ("src/Line.st", LINE),
];

/// A server whose project's sources, `LINE` among them, and the `runtime.toml` `text` are open,
/// with the URI of each file by its name.
async fn project(text: &str) -> (StLanguageServer, impl Fn(&str) -> Url + use<>) {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(&server, &SOURCES_AND_LINE, &[("runtime.toml", text)]).await;
    (server, uri_of)
}

/// The underline of `name`, written in `text` within the quoted text `quoted`.
fn underline(
    text: &str,
    (quoted, name): (&str, &str),
    severity: DiagnosticSeverity,
    message: String,
) -> Underline {
    (
        message,
        severity,
        range(text, &format!("\"{quoted}\""), name),
    )
}

/// A write rule's `path` with spaces around it, one that ends with `.*`, an alert and a producer.
const NAMED: &str = "\
[[runtime.web.hmi.write]]
path = \" Main.Tank.Level \"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Main.Tanks.*\"
role = \"engineer\"

[[runtime.observability.alerts]]
name = \"Main.Mode\"
variable = \"Main.Speed\"
above = 80.0

[runtime.openot]
producer_instances = [\"Main.P101\"]
";

/// Go to Definition goes from a write rule's `path`, an alert's `variable` and a producer to the
/// declaration of what each names, and the hover of a name is its declaration's, over the name
/// without the spaces around it and without a closing `.*`; an alert's `name` names nothing.
/// Catches a setting left unread, a name read with its spaces or its `.*`, which then names
/// nothing or is hovered over bytes that are no name, and an alert's `name` read as its
/// `variable`.
#[tokio::test]
async fn each_runtime_settings_name_goes_to_its_declaration() {
    let (server, uri_of) = project(NAMED).await;
    let runtime = uri_of("runtime.toml");
    let go = |marker: &'static str, name: &'static str| {
        definition(&server, runtime.clone(), position(NAMED, marker, name))
    };
    assert_eq!(
        go("\" Main.Tank.Level", "Level").await,
        declared(&uri_of, "src/Types.st", TYPES, "Level : REAL", "Level")
    );
    assert_eq!(
        go("\"Main.Tanks.*", "Tanks").await,
        declared(&uri_of, "src/Main.st", MAIN, "Tanks : ARRAY", "Tanks")
    );
    assert_eq!(
        go("variable = \"Main.Speed", "Speed").await,
        declared(&uri_of, "src/Main.st", MAIN, "Speed : REAL", "Speed")
    );
    assert_eq!(
        go("\"Main.P101\"", "P101").await,
        declared(&uri_of, "src/Main.st", MAIN, "P101 : Pump", "P101")
    );
    assert_eq!(go("name = \"Main.Mode", "Mode").await, None);

    let field = hover(
        &server,
        uri_of("src/Types.st"),
        position(TYPES, "Level : REAL", "Level"),
    )
    .await
    .expect("the field's hover");
    for (marker, name) in [
        ("\" Main.Tank.Level", "Main.Tank.Level"),
        ("\"Main.Tanks.*", "Main.Tanks"),
    ] {
        let named = hover(&server, runtime.clone(), position(NAMED, marker, name))
            .await
            .expect("the name's hover");
        assert_eq!(named.range, Some(range(NAMED, marker, name)), "{name}");
        if name == "Main.Tank.Level" {
            assert_eq!(named.contents, field.contents);
        }
    }
}

/// Write rules and producers that name nothing as their settings name something, among write
/// rules that name an instance, a namespace's points and a property of an instance, and another
/// runtime's value.
const UNNAMED: &str = "\
[[runtime.web.hmi.write]]
path = \"Main.Sped\"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Lop.*\"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Utility\"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Main.Levels[4]\"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Speed\"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Main.P101\"
role = \"engineer\"

[[runtime.web.hmi.write]]
path = \"Utility.*\"
role = \"engineer\"

[[runtime.web.hmi.write]]
path = \"Valve1.Setpoint\"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Plant-1:Main.Sped\"
role = \"operator\"

[runtime.openot]
source = \"st-fb\"
producer_instances = [\"Main.P101\", \"Main.Speed\", \"Main\", \"Mian.P101\", \"P101\", \
\"Main.P101.Running\"]
";

/// A write rule's `path` that names nothing is underlined as a warning that ends `The rule covers
/// no point.`, with the message of specification 25 §12.6; one that names an instance, the points
/// below a namespace or a property of an instance, or another runtime's value, is not. A producer
/// that names no function block instance of a program instance is an error. Catches a write rule
/// held to a variable's name alone as the mesh reads it, an instance or a namespace's `.*`
/// underlined, a property taken for a name that names nothing, a peer's path read, a producer
/// taken for any variable or for an instance of a program, and a producer's underline as a
/// warning.
#[tokio::test]
async fn a_write_rule_or_a_producer_that_names_nothing_is_underlined() {
    let (server, uri_of) = project(UNNAMED).await;
    let rule = |quoted: &'static str, name: &'static str, message: &str| {
        underline(
            UNNAMED,
            (quoted, name),
            DiagnosticSeverity::WARNING,
            format!("{message} The rule covers no point."),
        )
    };
    let producer = |name: &'static str, message: String| {
        underline(UNNAMED, (name, name), DiagnosticSeverity::ERROR, message)
    };
    let takes =
        "a producer names a function block instance of a program instance, as `Program.Instance`.";
    assert_eq!(
        underlines(&pulled(&server, uri_of("runtime.toml")).await),
        vec![
            rule(
                "Main.Sped",
                "Main.Sped",
                "Program instance `Main` has no variable `Sped`."
            ),
            rule(
                "Lop.*",
                "Lop",
                "The program declares no global variable, program instance or namespace `Lop`."
            ),
            rule(
                "Utility",
                "Utility",
                "`Utility` is a namespace; a write rule's `path` names a point, or with `.*` the \
                 points below one."
            ),
            rule(
                "Main.Levels[4]",
                "Main.Levels[4]",
                "`Main.Levels` has no element `[4]`."
            ),
            rule(
                "Speed",
                "Speed",
                "The program declares no global variable, program instance or namespace `Speed`."
            ),
            producer(
                "Main.Speed",
                format!("`Main.Speed` is no function block instance; {takes}")
            ),
            producer("Main", format!("`Main` is a program instance; {takes}")),
            producer(
                "Mian.P101",
                "The program has no program instance `Mian`.".to_owned()
            ),
            producer(
                "P101",
                "A producer names a function block instance of a program instance, as \
                 `Program.Instance`."
                    .to_owned()
            ),
            producer(
                "Main.P101.Running",
                format!("`Main.P101.Running` is a member; {takes}")
            ),
        ]
    );
}

/// Alerts whose `variable` names a value of the program or names nothing.
const ALERTS: &str = "\
[runtime.observability]
enabled = true

[[runtime.observability.alerts]]
name = \"speed\"
variable = \"Main.Speed\"
above = 80.0

[[runtime.observability.alerts]]
name = \"started\"
variable = \" Started\"
above = 1000.0

[[runtime.observability.alerts]]
name = \"valve\"
variable = \"Valve1.Position\"
above = 1.0

[[runtime.observability.alerts]]
name = \"label\"
variable = \"Label\"
above = 1.0

[[runtime.observability.alerts]]
name = \"state\"
variable = \"State\"
above = 1.0

[[runtime.observability.alerts]]
name = \"case\"
variable = \"main.speed\"
above = 1.0

[[runtime.observability.alerts]]
name = \"tank\"
variable = \"Main.Tank\"
above = 1.0

[[runtime.observability.alerts]]
name = \"levels\"
variable = \"Main.Levels\"
above = 1.0

[[runtime.observability.alerts]]
name = \"target\"
variable = \"Target\"
above = 1.0

[[runtime.observability.alerts]]
name = \"pump\"
variable = \"Main.P101\"
above = 1.0

[[runtime.observability.alerts]]
name = \"main\"
variable = \"Main\"
above = 1.0

[[runtime.observability.alerts]]
name = \"nothing\"
variable = \"Lop\"
above = 1.0
";

/// The underline of the alert's `variable` `name` of `text`: a warning that ends `The alert never
/// fires.`
fn never_fires(text: &str, name: &str, message: &str) -> Underline {
    underline(
        text,
        (name, name),
        DiagnosticSeverity::WARNING,
        format!("{message} The alert never fires."),
    )
}

/// In `all` mode, an alert's `variable` that names a value that the historian records as a number
/// is not underlined: a REAL, a TIME, read without the spaces around it, and an instance's member.
/// One that names text, a value that the historian names otherwise, or nothing is underlined with
/// the message of specification 25 §12.6: a STRING and an enumeration's value, which the historian
/// records as text; `main.speed`, which differs from the recorded `Main.Speed` only in letter
/// case; a structure and an array, whose values the historian names below them; a reference,
/// which the historian does not record; an instance; a program instance; and a name that names
/// nothing. Catches an alert left unchecked, text taken for a number or a time for text, letter
/// case ignored as the historian does not ignore it, a structure taken for a recorded value, and
/// an instance or a reference told as text.
#[tokio::test]
async fn an_alerts_variable_that_the_historian_does_not_compare_is_underlined() {
    let (server, uri_of) = project(ALERTS).await;
    assert_eq!(
        underlines(&pulled(&server, uri_of("runtime.toml")).await),
        vec![
            never_fires(
                ALERTS,
                "Label",
                "The historian records `Label` as text, which an alert does not compare."
            ),
            never_fires(
                ALERTS,
                "State",
                "The historian records `State` as text, which an alert does not compare."
            ),
            never_fires(
                ALERTS,
                "main.speed",
                "Letter case counts: the historian names it `Main.Speed`."
            ),
            never_fires(
                ALERTS,
                "Main.Tank",
                "The historian names the values below `Main.Tank` by their own names, such as \
                 `Main.Tank.Level`."
            ),
            never_fires(
                ALERTS,
                "Main.Levels",
                "The historian names the values below `Main.Levels` by their own names, such as \
                 `Main.Levels[1]`."
            ),
            never_fires(ALERTS, "Target", "The historian does not record `Target`."),
            never_fires(
                ALERTS,
                "Main.P101",
                "`Main.P101` is an instance of `Pump`, which holds no value of its own."
            ),
            never_fires(
                ALERTS,
                "Main",
                "`Main` is a program instance; an alert names a value that the historian \
                 records."
            ),
            never_fires(
                ALERTS,
                "Lop",
                "The program declares no global variable, program instance or namespace `Lop`."
            ),
        ]
    );
}

/// The historian in `allowlist` mode, with an `include` entry written with an escape,
/// `"Main.\u0053peed"`, which the runtime reads as `Main.Speed`, and alerts on values that an
/// `include` entry records and on one that none records.
const ALLOWLIST: &str = "\
[runtime.observability]
enabled = true
mode = \"allowlist\"
include = [\"Main.\\u0053peed\", \"Main.Tank.*\"]

[[runtime.observability.alerts]]
name = \"speed\"
variable = \"Main.Speed\"
above = 80.0

[[runtime.observability.alerts]]
name = \"level\"
variable = \"Main.Tank.Level\"
above = 1.0

[[runtime.observability.alerts]]
name = \"mode\"
variable = \"Main.Mode\"
above = 1.0
";

/// In `allowlist` mode an alert's `variable` needs an `include` entry that records it, by its
/// name or as a glob pattern, each entry read as the runtime decodes it: `Main.Speed` has one
/// written with an escape and `Main.Tank.Level` one as a pattern, and `Main.Mode`, which no entry
/// records, is underlined. Catches an alert checked as in `all` mode, an entry that records a name
/// as a pattern not taken as recording it, and an entry written with an escape left out because
/// the editor does not place it.
#[tokio::test]
async fn in_allowlist_mode_an_alerts_variable_needs_an_include_entry() {
    let (server, uri_of) = project(ALLOWLIST).await;
    assert_eq!(
        underlines(&pulled(&server, uri_of("runtime.toml")).await),
        vec![never_fires(
            ALLOWLIST,
            "Main.Mode",
            "No `include` entry records `Main.Mode`."
        )]
    );
}

/// Where the editor does not list what the historian records, it tells nothing of an alert's
/// `variable` that names a value: while `mode` names no mode, which the runtime refuses, and in a
/// program that holds more than 100,000 values, here 100,001: `Label` and an array of 100,000
/// elements. `Label`, a STRING, is underlined in each case where the editor lists the names
/// (`an_alerts_variable_that_the_historian_does_not_compare_is_underlined`). Catches a text that
/// names no mode read as a mode, and the names listed past the limit.
#[tokio::test]
async fn an_alerts_variable_is_told_only_where_the_editor_lists_the_historians_names() {
    let unknown = "[runtime.observability]\nmode = \"every\"\n\n\
                   [[runtime.observability.alerts]]\nname = \"label\"\nvariable = \"Label\"\n\
                   above = 1.0\n";
    let (server, uri_of) = project(unknown).await;
    assert_eq!(
        underlines(&pulled(&server, uri_of("runtime.toml")).await),
        Vec::new()
    );

    let source =
        "VAR_GLOBAL\n    Label : STRING;\n    Samples : ARRAY[1..100000] OF BOOL;\nEND_VAR\n";
    let alert = "[[runtime.observability.alerts]]\nname = \"label\"\nvariable = \"Label\"\n\
                 above = 1.0\n";
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(
        &server,
        &[("src/Samples.st", source)],
        &[("runtime.toml", alert)],
    )
    .await;
    assert_eq!(
        underlines(&pulled(&server, uri_of("runtime.toml")).await),
        Vec::new()
    );
}

/// The write rules, the alert and the producer whose names `a_rename_renames_the_runtime_settings_names`
/// renames.
const RENAMED: &str = "\
[[runtime.web.hmi.write]]
path = \" Main.Tank.Level \"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Main.Tanks.*\"
role = \"operator\"

[[runtime.web.hmi.write]]
path = \"Valve1.Setpoint\"
role = \"operator\"

[[runtime.observability.alerts]]
name = \"Main.Speed\"
variable = \"Main.Speed\"
above = 80.0

[runtime.openot]
producer_instance = \"Main.P101\"
";

/// Renaming a program's variable, a structure's field, an array, an instance whose property a
/// write rule names, a function block instance and a program instance renames each part of a
/// write rule's `path`, an alert's `variable` and a producer that names it, and keeps the spaces
/// around a `path` and its closing `.*`; an alert's `name` stays. Catches a setting's names left
/// as they are, a part off by the spaces before it, a closing `.*` dropped, a `path` that goes on
/// to a property left out, and an alert's `name` renamed.
#[tokio::test]
async fn a_rename_renames_the_runtime_settings_names() {
    let (server, uri_of) = project(RENAMED).await;
    let configs = [("runtime.toml", RENAMED)];
    let rename = |file, at, new_name| renamed(&server, &uri_of, &configs, file, at, new_name);
    let lines =
        |lines: &[(&str, &str)]| BTreeMap::from([("runtime.toml", with_lines(RENAMED, lines))]);
    let main = ("src/Main.st", MAIN);
    assert_eq!(
        rename(main, ("    Speed : REAL;", "Speed"), "Velocity").await,
        lines(&[("variable = \"Main.Speed\"", "variable = \"Main.Velocity\"")]),
        "the program's variable `Speed`"
    );
    assert_eq!(
        rename(
            ("src/Types.st", TYPES),
            ("        Level : REAL;", "Level"),
            "Height"
        )
        .await,
        lines(&[(
            "path = \" Main.Tank.Level \"",
            "path = \" Main.Tank.Height \""
        )]),
        "the structure's field `Level`"
    );
    assert_eq!(
        rename(main, ("    Tanks : ARRAY", "Tanks"), "Vessels").await,
        lines(&[("path = \"Main.Tanks.*\"", "path = \"Main.Vessels.*\"")]),
        "the array `Tanks`"
    );
    assert_eq!(
        rename(
            ("src/Line.st", LINE),
            ("    Valve1 : Valve;", "Valve1"),
            "Valve2"
        )
        .await,
        lines(&[("path = \"Valve1.Setpoint\"", "path = \"Valve2.Setpoint\"")]),
        "the instance `Valve1`, whose property a write rule names"
    );
    assert_eq!(
        rename(main, ("    P101 : Pump;", "P101"), "P102").await,
        lines(&[(
            "producer_instance = \"Main.P101\"",
            "producer_instance = \"Main.P102\""
        )]),
        "the function block instance `P101`"
    );
    assert_eq!(
        rename(
            ("src/Configuration.st", CONFIGURATION),
            ("PROGRAM Main WITH", "Main"),
            "Line1"
        )
        .await,
        lines(&[
            (
                "path = \" Main.Tank.Level \"",
                "path = \" Line1.Tank.Level \""
            ),
            ("path = \"Main.Tanks.*\"", "path = \"Line1.Tanks.*\""),
            ("variable = \"Main.Speed\"", "variable = \"Line1.Speed\""),
            (
                "producer_instance = \"Main.P101\"",
                "producer_instance = \"Line1.P101\""
            ),
        ]),
        "the program instance `Main`"
    );
}

/// The sources of the shipped example `folder`, below the repository's `examples`: each `.st` file
/// below its `src` and its `libraries`, by its path in the example, in order of path.
fn example_sources(folder: &str) -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(folder);
    let mut found = Vec::new();
    let mut pending = vec![root.join("src"), root.join("libraries")];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("a folder's entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "st") {
                let named = path.strip_prefix(&root).expect("a file of the example");
                found.push(named.to_string_lossy().into_owned());
            }
        }
    }
    found.sort();
    found
}

/// The shipped examples' write rules and OpenOT producers name their programs' points and
/// instances: no name of their `runtime.toml` is underlined, and in the HMI examples the name
/// given goes to a declaration, so that the program was read. `openot_multi_program`'s producers
/// each name the hidden `OotProducer` of an attributed program, which no source declares. Catches
/// a shipped example whose names no longer name its program, and an underline of a name that the
/// runtime takes, as the generated producer was before it was told apart.
#[tokio::test]
async fn the_examples_runtime_settings_name_their_programs() {
    for (folder, name) in [
        ("hmi_tank_level", Some("Tank.Setpoint")),
        ("hmi_equipment", Some("Main.LIC101_Setpoint")),
        ("room_heating", Some("Simulation.WindowOpening")),
        ("openot_multi_program", None),
    ] {
        let server = StLanguageServer::new(test_client());
        server.state.mark_index_first_pass_done();
        let mut files = example_sources(folder);
        files.push("runtime.toml".to_owned());
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let root = open_example(&server, folder, &files).await;
        let runtime = Url::from_file_path(root.join("runtime.toml")).expect("a file URI");
        let text = fs::read_to_string(root.join("runtime.toml")).expect("the settings");
        assert_eq!(
            underlines(&pulled(&server, runtime.clone()).await),
            Vec::new(),
            "{folder}"
        );
        if let Some(name) = name {
            let at = position(&text, &format!("\"{name}\""), name);
            assert!(
                definition(&server, runtime, at).await.is_some(),
                "{folder}: {name}"
            );
        }
    }
}

/// An unconfigured project: `Filler`, whose variable has an OpenOT attribute, so that the compile
/// session gives it the hidden `OotProducer` (specification 27 §10.3), and `Plain`, whose variable
/// has none.
const PRODUCING: &str = "\
PROGRAM Filler
VAR
    Level : REAL {attribute 'oot' := 'value', 'unit' := 'L'};
END_VAR
END_PROGRAM

PROGRAM Plain
VAR
    Speed : REAL;
END_VAR
END_PROGRAM
";

/// Producers of the generated `OotProducer`s and of a variable.
const PRODUCERS: &str = "\
[runtime.openot]
source = \"st-fb\"
producer_instances = [\"Filler.OotProducer\", \"Plain.OotProducer\", \"Filler.Level\"]
";

/// A producer may name the hidden `OotProducer` of a program with a variable that has an OpenOT
/// attribute, which no source declares (specification 25 §12.6): `Filler.OotProducer` is not
/// underlined, and renaming `Filler` renames it there. `Plain.OotProducer`, of a program without
/// such a variable, is underlined, and so is `Filler.Level`, which is no function block instance.
/// Catches the generated producer underlined, as the shipped OpenOT examples name it,
/// `OotProducer` taken for every program's, and its program instance left out of a rename.
#[tokio::test]
async fn a_producer_may_name_the_generated_producer_of_an_attributed_program() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(
        &server,
        &[("src/Main.st", PRODUCING)],
        &[("runtime.toml", PRODUCERS)],
    )
    .await;
    let producer = |name: &'static str, message: String| {
        underline(PRODUCERS, (name, name), DiagnosticSeverity::ERROR, message)
    };
    assert_eq!(
        underlines(&pulled(&server, uri_of("runtime.toml")).await),
        vec![
            producer(
                "Plain.OotProducer",
                "Program instance `Plain` has no variable `OotProducer`.".to_owned()
            ),
            producer(
                "Filler.Level",
                "`Filler.Level` is no function block instance; a producer names a function block \
                 instance of a program instance, as `Program.Instance`."
                    .to_owned()
            ),
        ]
    );
    let configs = [("runtime.toml", PRODUCERS)];
    assert_eq!(
        renamed(
            &server,
            &uri_of,
            &configs,
            ("src/Main.st", PRODUCING),
            ("PROGRAM Filler", "Filler"),
            "Bottler"
        )
        .await,
        BTreeMap::from([(
            "runtime.toml",
            with_lines(
                PRODUCERS,
                &[(
                    "producer_instances = [\"Filler.OotProducer\", \"Plain.OotProducer\", \
                     \"Filler.Level\"]",
                    "producer_instances = [\"Bottler.OotProducer\", \"Plain.OotProducer\", \
                     \"Bottler.Level\"]"
                )]
            )
        )])
    );
}
