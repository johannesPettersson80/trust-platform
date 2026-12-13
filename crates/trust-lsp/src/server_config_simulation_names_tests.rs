//! Specification 25 §12.6, the names of `simulation.toml`: each text of a plant's
//! `command_sources` and `feedback_targets` that names a variable of the program, and the path
//! after a feedback target's `pid:`, which names a controller (specification 46 §13.1, §13.2).
//! Each goes to the declaration of what it names and shows its hover, is underlined as an error
//! where the plant would fault at its first publish, and is renamed with what it names. Each
//! expected place, message and line is worked out by hand from `PLANTS` below.

use std::collections::BTreeMap;

use tower_lsp::lsp_types::*;
use tower_lsp::LanguageServer;

use super::super::StLanguageServer;
use super::rename::{renamed, with_lines};
use super::underline::{pulled, underlines, Underline};
use super::{declared, definition, hover, open_example, open_project, position, range};
use crate::test_support::test_client;

/// A project without a configuration, whose program `Main` runs under its own name: the Control
/// library's `PID` with its simulation members, a block `PID` outside any namespace without them,
/// as an older library's, a namespace's global, a block with a property that only returns its
/// variable, which the compiled program keeps as an alias, and a variable of each kind of
/// value.
const PLANTS: &str = "\
NAMESPACE Control
FUNCTION_BLOCK PID
VAR
    ParametersValue : REAL;
    StateValue : REAL;
    HeldMeasurement : LREAL;
    MeasurementHeld : BOOL;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE

NAMESPACE GVL_IO
VAR_GLOBAL
    lrLevel : LREAL;
END_VAR
END_NAMESPACE

FUNCTION_BLOCK PID
VAR
    ParametersValue : REAL;
    StateValue : REAL;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK Valve
VAR
    Position : REAL;
END_VAR
PUBLIC PROPERTY Setpoint : REAL
GET
    Setpoint := Position;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

TYPE
    Phase : (Idle, Running);
END_TYPE

PROGRAM Main
VAR
    Command : LREAL;
    Count : DINT;
    Label : STRING;
    Running : BOOL;
    Delay : TIME;
    State : Phase;
    Levels : ARRAY[1..3] OF REAL;
    TIC101 : Control.PID;
    Old : PID;
    V1 : Valve;
END_VAR
END_PROGRAM
";

/// Plants whose signals name each kind of thing: what a plant converts, what it does not, a
/// controller and what is none, a namespace, and a name that names nothing.
const SIMULATION: &str = "\
[simulation]
enabled = true

[[plants]]
id = \"tank\"
model = \"first_order\"
command_sources = [\"Main.Command\", \"Count\", \"%QL0\", \"Main.Comand\", \"Main.Label\", \"Main.Levels\", \"Main.TIC101\", \"GVL_IO\", \"Main.V1.Setpoint\"]
feedback_targets = [\"GVL_IO.lrLevel\", \"pid:Main.TIC101\", \"pid:Main.Old\", \"pid:Main.Command\", \"pid:Main.Missing\", \"pid:GVL_IO\", \"Main.Running\", \"Main.Delay\", \"Main.State\"]
";

/// A `runtime.toml` that makes the project's folder a runtime project, whose configuration files
/// a rename in the program changes (specification 25 §12.6).
const RUNTIME: &str = "[resource]\nname = \"Main\"\n";

/// The underline of `name`, written in `text` as `quoted` in quotes: an error.
fn error(text: &str, (quoted, name): (&str, &str), message: &str) -> Underline {
    (
        message.to_owned(),
        DiagnosticSeverity::ERROR,
        range(text, &format!("\"{quoted}\""), name),
    )
}

/// A server whose project holds `PLANTS` and `SIMULATION`, with the URI of each file by its name.
async fn project() -> (StLanguageServer, impl Fn(&str) -> Url) {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(
        &server,
        &[("src/Main.st", PLANTS)],
        &[("simulation.toml", SIMULATION)],
    )
    .await;
    (server, uri_of)
}

/// A command source goes to the declaration of its variable and shows the variable's hover, a
/// variable's name alone (`Count`) to the variable of the one program instance that declares it,
/// as the runtime reads it, a namespace's global to the global, and the path after `pid:` to the
/// controller's declaration, without the prefix. Catches the prefix read as part of the name, a
/// name alone left unread, and a hover of another declaration.
#[tokio::test]
async fn a_plants_signal_goes_to_its_declaration() {
    let (server, uri_of) = project().await;
    let simulation = uri_of("simulation.toml");
    for ((quoted, name), (marker, declared_name)) in [
        (
            ("Main.Command", "Main.Command"),
            ("Command : LREAL", "Command"),
        ),
        (("Count", "Count"), ("Count : DINT", "Count")),
        (
            ("GVL_IO.lrLevel", "GVL_IO.lrLevel"),
            ("lrLevel : LREAL", "lrLevel"),
        ),
        (
            ("pid:Main.TIC101", "Main.TIC101"),
            ("TIC101 : Control.PID", "TIC101"),
        ),
    ] {
        let at = position(SIMULATION, &format!("\"{quoted}\""), name);
        assert_eq!(
            definition(&server, simulation.clone(), at).await,
            declared(&uri_of, "src/Main.st", PLANTS, marker, declared_name),
            "{quoted}"
        );
        let shown = hover(&server, simulation.clone(), at)
            .await
            .unwrap_or_else(|| panic!("a hover over `{quoted}`"));
        assert_eq!(
            shown.range,
            Some(range(SIMULATION, &format!("\"{quoted}\""), name)),
            "{quoted}"
        );
    }
    let prefix = position(SIMULATION, "\"pid:Main.TIC101\"", "pid:");
    assert_eq!(definition(&server, simulation, prefix).await, None);
}

/// Each signal with which the plant would fault at its first publish is underlined as an error,
/// with the reason of specification 25 §12.6: a name that names nothing, also after `pid:`; a
/// value that the plant does not convert, a `STRING`, an array, a `BOOL`, a `TIME` and an
/// enumeration's value; an instance, which holds no value; a namespace; after `pid:` a variable
/// that is no `PID` and a `PID` without the simulation members. An address, a value that the
/// plant converts (`LREAL`, a `DINT` named alone, a namespace's global), a property that the
/// program keeps as an alias (`Main.V1.Setpoint`), which the plant reads as the runtime's name
/// lookup finds it, and the Control library's `PID` are not underlined. Catches a fault left
/// untold, a converted value, an alias or a controller underlined, and a warning where the plant
/// faults.
#[tokio::test]
async fn a_plants_signal_with_which_it_would_fault_is_an_error() {
    let (server, uri_of) = project().await;
    let none = |name: &str| {
        format!(
            "A plant converts only an integer, a bit string, `REAL` or `LREAL`, and `{name}` is \
             none."
        )
    };
    assert_eq!(
        underlines(&pulled(&server, uri_of("simulation.toml")).await),
        vec![
            error(
                SIMULATION,
                ("Main.Comand", "Main.Comand"),
                "Program instance `Main` has no variable `Comand`."
            ),
            error(
                SIMULATION,
                ("Main.Label", "Main.Label"),
                &none("Main.Label")
            ),
            error(
                SIMULATION,
                ("Main.Levels", "Main.Levels"),
                &none("Main.Levels")
            ),
            error(
                SIMULATION,
                ("Main.TIC101", "Main.TIC101"),
                "`Main.TIC101` is an instance of `PID`, which holds no value of its own."
            ),
            error(
                SIMULATION,
                ("GVL_IO", "GVL_IO"),
                "`GVL_IO` is a namespace; a plant takes a variable."
            ),
            error(
                SIMULATION,
                ("pid:Main.Old", "Main.Old"),
                "`Main.Old` is a `PID` without the simulation members `HeldMeasurement` and \
                 `MeasurementHeld`."
            ),
            error(
                SIMULATION,
                ("pid:Main.Command", "Main.Command"),
                "`Main.Command` is no instance of the Control library's `PID`."
            ),
            error(
                SIMULATION,
                ("pid:Main.Missing", "Main.Missing"),
                "Program instance `Main` has no variable `Missing`."
            ),
            error(
                SIMULATION,
                ("pid:GVL_IO", "GVL_IO"),
                "`GVL_IO` is a namespace; `pid:` names an instance of the Control library's \
                 `PID`."
            ),
            error(
                SIMULATION,
                ("Main.Running", "Main.Running"),
                &none("Main.Running")
            ),
            error(
                SIMULATION,
                ("Main.Delay", "Main.Delay"),
                &none("Main.Delay")
            ),
            error(
                SIMULATION,
                ("Main.State", "Main.State"),
                &none("Main.State")
            ),
        ]
    );
}

/// Renaming the program `Main` to `Line1` renames each signal's part that names it, after `pid:`
/// too (`pid:Main.TIC101` to `pid:Line1.TIC101`), and before a property alias
/// (`Line1.V1.Setpoint`), and leaves `Count`, a variable's name alone, the address, and a name
/// that names nothing (`Main.Comand`, `pid:Main.Missing`), whose parts Go to Definition does not
/// follow; renaming the controller `TIC101` renames it after `pid:` and in the command source
/// that names it. Catches a `pid:` target or an alias's steps left out of a rename, and the
/// prefix renamed.
#[tokio::test]
async fn a_rename_in_the_program_renames_the_plants_signals() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let configs = [("simulation.toml", SIMULATION)];
    let uri_of = open_project(
        &server,
        &[("src/Main.st", PLANTS)],
        &[("runtime.toml", RUNTIME), ("simulation.toml", SIMULATION)],
    )
    .await;
    let commands = "command_sources = [\"Main.Command\", \"Count\", \"%QL0\", \"Main.Comand\", \
                    \"Main.Label\", \"Main.Levels\", \"Main.TIC101\", \"GVL_IO\", \
                    \"Main.V1.Setpoint\"]";
    let feedback =
        "feedback_targets = [\"GVL_IO.lrLevel\", \"pid:Main.TIC101\", \"pid:Main.Old\", \
                    \"pid:Main.Command\", \"pid:Main.Missing\", \"pid:GVL_IO\", \"Main.Running\", \
                    \"Main.Delay\", \"Main.State\"]";
    assert_eq!(
        renamed(
            &server,
            &uri_of,
            &configs,
            ("src/Main.st", PLANTS),
            ("PROGRAM Main", "Main"),
            "Line1"
        )
        .await,
        BTreeMap::from([(
            "simulation.toml",
            with_lines(
                SIMULATION,
                &[
                    (
                        commands,
                        "command_sources = [\"Line1.Command\", \"Count\", \"%QL0\", \
                         \"Main.Comand\", \"Line1.Label\", \"Line1.Levels\", \"Line1.TIC101\", \
                         \"GVL_IO\", \"Line1.V1.Setpoint\"]"
                    ),
                    (
                        feedback,
                        "feedback_targets = [\"GVL_IO.lrLevel\", \"pid:Line1.TIC101\", \
                         \"pid:Line1.Old\", \"pid:Line1.Command\", \"pid:Main.Missing\", \
                         \"pid:GVL_IO\", \"Line1.Running\", \"Line1.Delay\", \"Line1.State\"]"
                    ),
                ]
            )
        )])
    );
    assert_eq!(
        renamed(
            &server,
            &uri_of,
            &configs,
            ("src/Main.st", PLANTS),
            ("TIC101 : Control.PID", "TIC101"),
            "TIC201"
        )
        .await,
        BTreeMap::from([(
            "simulation.toml",
            with_lines(
                SIMULATION,
                &[
                    (
                        commands,
                        "command_sources = [\"Main.Command\", \"Count\", \"%QL0\", \
                         \"Main.Comand\", \"Main.Label\", \"Main.Levels\", \"Main.TIC201\", \
                         \"GVL_IO\", \"Main.V1.Setpoint\"]"
                    ),
                    (
                        feedback,
                        "feedback_targets = [\"GVL_IO.lrLevel\", \"pid:Main.TIC201\", \
                         \"pid:Main.Old\", \"pid:Main.Command\", \"pid:Main.Missing\", \
                         \"pid:GVL_IO\", \"Main.Running\", \"Main.Delay\", \"Main.State\"]"
                    ),
                ]
            )
        )])
    );
}

/// The shipped example `control-pid-commissioning` runs its program as `P1` with a `Control.PID`
/// from its own copy of the Control library. Plants that name its program's values and, after
/// `pid:`, its controller, as Control Studio's model checks name them, are not underlined, and
/// `pid:P1.Controller` goes to the controller's declaration. Catches the library's `PID`, in its
/// namespace, taken for none, or its simulation members missed.
#[tokio::test]
async fn the_examples_controller_and_values_are_what_a_plant_takes() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let root = open_example(
        &server,
        "control-pid-commissioning",
        &[
            "src/Main.st",
            "src/control-library/control.st",
            "src/control-library/advanced_control.st",
        ],
    )
    .await;
    let text = "\
[simulation]
enabled = true

[[plants]]
id = \"temperature-process\"
model = \"first_order_dead_time\"
command_sources = [\"P1.ManipulatedValue\"]
feedback_targets = [\"P1.ProcessValue\"]

[[plants]]
id = \"controller-view\"
model = \"first_order_dead_time\"
command_sources = [\"P1.ManipulatedValue\"]
feedback_targets = [\"pid:P1.Controller\"]
";
    let simulation = Url::from_file_path(root.join("simulation.toml")).expect("a file URI");
    server
        .did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: simulation.clone(),
                language_id: "toml".into(),
                version: 1,
                text: text.into(),
            },
        })
        .await;
    assert_eq!(
        underlines(&pulled(&server, simulation.clone()).await),
        vec![]
    );
    let main = Url::from_file_path(root.join("src/Main.st")).expect("a file URI");
    let source = std::fs::read_to_string(root.join("src/Main.st")).expect("the example's source");
    assert_eq!(
        definition(
            &server,
            simulation,
            position(text, "\"pid:P1.Controller\"", "P1.Controller")
        )
        .await,
        Some(GotoDefinitionResponse::Scalar(Location {
            uri: main,
            range: range(&source, "Controller : Control.PID", "Controller"),
        }))
    );
}
