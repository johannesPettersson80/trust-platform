//! Specification 25 §12.6: a configuration file's name of a variable of the program shows the
//! hover of the variable's declaration and goes to it, as its setting names a variable, and is
//! underlined where it names none (`underline`). Each expected place is the declaration in the
//! sources below, found by hand.

use std::fs;
use std::path::PathBuf;

use tower_lsp::lsp_types::*;
use tower_lsp::LanguageServer;

use super::StLanguageServer;
use crate::test_support::test_client;

const MAIN: &str = "\
PROGRAM MainProgram
VAR
    Speed : REAL;
    Mode : INT;
    Tank : TankData;
    Tanks : ARRAY[1..2] OF TankData;
    Levels : ARRAY[1..3] OF REAL;
    P101 : Pump;
END_VAR
VAR_TEMP
    Scratch : INT;
END_VAR
VAR CONSTANT
    Limit : INT := 5;
    Bounds : ARRAY[1..2] OF INT := [1, 2];
END_VAR
END_PROGRAM
";

const STANDBY: &str = "\
PROGRAM StandbyProgram
VAR
    Mode : INT;
END_VAR
END_PROGRAM
";

const UTILITY: &str = "\
NAMESPACE Utility
VAR_GLOBAL
    Pressure : REAL;
END_VAR
END_NAMESPACE
";

const TYPES: &str = "\
TYPE
    TankData : STRUCT
        Level : REAL;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK Pump
VAR_OUTPUT
    Running : BOOL;
END_VAR
END_FUNCTION_BLOCK
";

const CONFIGURATION: &str = "\
CONFIGURATION Plant
VAR_GLOBAL
    TempA : REAL;
END_VAR
RESOURCE Cpu ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : MainProgram;
    PROGRAM Backup WITH Fast : StandbyProgram;
END_RESOURCE
END_CONFIGURATION
";

const RUNTIME_TOML: &str = "\
[runtime.mesh]
publish = [\"Main.Tank.Level\", \"Speed\", \"Main.Sped\", \"Main.Levels[2]\", \"Mode\", \"Utility\"]

[runtime.mesh.subscribe]
\"Plant-1:TempA\" = \"TempA\"
\"Plant-1:Levels\" = \"Main.Levels[2]\"
\"Plant-1:Limit\" = \"Main.Limit\"
";

const IO_TOML: &str = "\
[io]
driver = \"mqtt\"

[[io.params.mappings]]
tag = \"Main.Speed\"
topic = \"plant/speed\"
direction = \"write\"

[[io.params.mappings]]
tag = \"Speed\"
topic = \"plant/speed-again\"
direction = \"write\"

[[io.params.mappings]]
tag = \"TempA\"
topic = \"plant/temp\"
direction = \"write\"

[[io.params.mappings]]
tag = \"Main.Tank.Level\"
topic = \"plant/level\"
direction = \"write\"
";

const OPCUA_CLIENT_TOML: &str = "\
[[connections]]
name = \"plant\"

[[connections.points]]
var = \"global.TempA\"
node_id = \"ns=2;s=TempA\"
";

const ADS_TOML: &str = "\
[[connections]]
name = \"line1\"

[[connections.points]]
symbol = \"MAIN.Speed\"
var = \"Speed\"

[[connections.points]]
symbol = \"MAIN.Speed\"
var = \"Main.Speed\"

[[connections.points]]
symbol = \"GVL.Pressure\"
var = \"Utility.Pressure\"
";

/// The project's sources, each with its file's name.
const SOURCES: [(&str, &str); 5] = [
    ("src/Main.st", MAIN),
    ("src/Standby.st", STANDBY),
    ("src/Utility.st", UTILITY),
    ("src/Types.st", TYPES),
    ("src/Configuration.st", CONFIGURATION),
];

/// A server whose project's sources and configuration files are open, with the URI of each file
/// by its name.
async fn project() -> (StLanguageServer, impl Fn(&str) -> Url) {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let configs = [
        ("runtime.toml", RUNTIME_TOML),
        ("io.toml", IO_TOML),
        ("opcua_client.toml", OPCUA_CLIENT_TOML),
        ("ads.toml", ADS_TOML),
    ];
    let uri_of = open_project(&server, &SOURCES, &configs).await;
    (server, uri_of)
}

/// Writes the sources `sources` and configuration files `configs`, each with its file's name, into
/// a new project folder and opens them on `server`, the sources first, and gives the URI of each
/// file by its name.
async fn open_project(
    server: &StLanguageServer,
    sources: &[(&str, &str)],
    configs: &[(&str, &str)],
) -> impl Fn(&str) -> Url + use<> {
    let folder = trust_test_support::unique_temp_path("config-names");
    fs::create_dir_all(folder.join("src")).expect("the project folder");
    let files = sources
        .iter()
        .map(|(name, text)| (*name, "structured-text", *text))
        .chain(configs.iter().map(|(name, text)| (*name, "toml", *text)));
    let uri_of = {
        let folder = folder.clone();
        move |name: &str| Url::from_file_path(folder.join(name)).expect("a file URI")
    };
    for (name, language, text) in files {
        fs::write(folder.join(name), text).expect("a project file");
        server
            .did_open(DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri_of(name),
                    language_id: language.into(),
                    version: 1,
                    text: text.into(),
                },
            })
            .await;
    }
    uri_of
}

/// The position of the first byte of `name` in the first place that `marker` starts in `text`.
fn position(text: &str, marker: &str, name: &str) -> Position {
    let offset = text.find(marker).unwrap_or_else(|| panic!("`{marker}`"))
        + marker.find(name).expect("the name in its marker");
    let before = &text[..offset];
    let line = before.matches('\n').count();
    let character = offset - before.rfind('\n').map_or(0, |at| at + 1);
    Position::new(line as u32, character as u32)
}

/// The range of `name` in the first place that `marker` starts in `text`.
fn range(text: &str, marker: &str, name: &str) -> Range {
    let start = position(text, marker, name);
    Range::new(
        start,
        Position::new(start.line, start.character + name.len() as u32),
    )
}

fn at(uri: Url, position: Position) -> TextDocumentPositionParams {
    TextDocumentPositionParams {
        text_document: TextDocumentIdentifier { uri },
        position,
    }
}

async fn definition(
    server: &StLanguageServer,
    uri: Url,
    position: Position,
) -> Option<GotoDefinitionResponse> {
    server
        .goto_definition(GotoDefinitionParams {
            text_document_position_params: at(uri, position),
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a definition answer")
}

async fn hover(server: &StLanguageServer, uri: Url, position: Position) -> Option<Hover> {
    server
        .hover(HoverParams {
            text_document_position_params: at(uri, position),
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("a hover answer")
}

/// The declaration of `name` in the first place that `marker` starts in the source `file`.
fn declared(
    uri_of: &impl Fn(&str) -> Url,
    file: &str,
    text: &str,
    marker: &str,
    name: &str,
) -> Option<GotoDefinitionResponse> {
    Some(GotoDefinitionResponse::Scalar(Location {
        uri: uri_of(file),
        range: range(text, marker, name),
    }))
}

/// Hovering a name of the mesh's `publish` shows the hover of the declaration of the structure's
/// field that it names, over the whole name, and the hover of the setting's key stays.
/// Catches a hover of the key's description in place of the variable's, a hover over the name's
/// first part only, and a hover of another declaration.
#[tokio::test]
async fn a_published_names_hover_is_its_declarations() {
    let (server, uri_of) = project().await;
    let declaration = hover(
        &server,
        uri_of("src/Types.st"),
        position(TYPES, "Level : REAL", "Level"),
    )
    .await
    .expect("the field's hover");
    let named = hover(
        &server,
        uri_of("runtime.toml"),
        position(RUNTIME_TOML, "\"Main.Tank.Level\"", "Tank"),
    )
    .await
    .expect("the name's hover");
    assert_eq!(named.contents, declaration.contents);
    assert_eq!(
        named.range,
        Some(range(
            RUNTIME_TOML,
            "\"Main.Tank.Level\"",
            "Main.Tank.Level"
        ))
    );
    let key = hover(
        &server,
        uri_of("runtime.toml"),
        position(RUNTIME_TOML, "publish =", "publish"),
    )
    .await
    .expect("the key's hover");
    assert_ne!(key.contents, declaration.contents);
}

/// Go to Definition goes from each setting's name to the declaration of what it names, as the
/// setting names it: a variable's name alone in the mesh, an array's element to its array, in
/// `publish` and in `subscribe` (specification 11, "Data sharing"), a constant in `subscribe`,
/// which is underlined but still names its declaration (specification 25 §12.6), the OPC UA
/// client's `global.`, a global in its namespace, and an MQTT tag by its instance's name. Catches
/// a name resolved by another setting's rule, a `subscribe` element refused as before 12 December
/// 2026, a constant's link dropped with its underline, the `global.` read as a namespace, a
/// namespace's global left out, and a path that names nothing going to its first part.
#[tokio::test]
async fn each_settings_name_goes_to_its_declaration() {
    let (server, uri_of) = project().await;
    let speed = declared(&uri_of, "src/Main.st", MAIN, "Speed : REAL", "Speed");
    let temp_a = declared(
        &uri_of,
        "src/Configuration.st",
        CONFIGURATION,
        "TempA : REAL",
        "TempA",
    );
    let go = |file: &'static str, text: &'static str, marker: &'static str, name: &'static str| {
        definition(&server, uri_of(file), position(text, marker, name))
    };
    assert_eq!(
        go("runtime.toml", RUNTIME_TOML, "\"Speed\"", "Speed").await,
        speed
    );
    assert_eq!(
        go("runtime.toml", RUNTIME_TOML, "= \"TempA\"", "TempA").await,
        temp_a
    );
    assert_eq!(
        go("runtime.toml", RUNTIME_TOML, "\"Main.Sped\"", "Sped").await,
        None
    );
    let levels = declared(&uri_of, "src/Main.st", MAIN, "Levels : ARRAY", "Levels");
    assert_eq!(
        go(
            "runtime.toml",
            RUNTIME_TOML,
            ", \"Main.Levels[2]\"",
            "Levels"
        )
        .await,
        levels
    );
    assert_eq!(
        go(
            "runtime.toml",
            RUNTIME_TOML,
            "= \"Main.Levels[2]\"",
            "Levels"
        )
        .await,
        levels
    );
    assert_eq!(
        go("runtime.toml", RUNTIME_TOML, "= \"Main.Limit\"", "Limit").await,
        declared(&uri_of, "src/Main.st", MAIN, "Limit : INT", "Limit")
    );
    assert_eq!(
        go("ads.toml", ADS_TOML, "\"Utility.Pressure\"", "Pressure").await,
        declared(
            &uri_of,
            "src/Utility.st",
            UTILITY,
            "Pressure : REAL",
            "Pressure"
        )
    );
    assert_eq!(
        go(
            "opcua_client.toml",
            OPCUA_CLIENT_TOML,
            "global.TempA",
            "TempA"
        )
        .await,
        temp_a
    );
    assert_eq!(
        go("io.toml", IO_TOML, "\"Main.Speed\"", "Speed").await,
        speed
    );
}

/// A name that names a variable, but not as its setting names one, goes nowhere: an MQTT tag
/// without its instance's name (specification 32 §5), or naming a global or a member; an ADS
/// point's `var` that names a program's variable, alone or by its instance, and not a global; a
/// `publish` text that names a namespace; a variable's name alone that two program instances
/// declare; and the other runtime's name before a `subscribe` value. Catches every setting read as
/// a path, as the mesh reads it, a setting's rule left unchecked once its name resolves, and a
/// name alone given to the first of two instances.
#[tokio::test]
async fn a_name_that_its_setting_does_not_take_goes_nowhere() {
    let (server, uri_of) = project().await;
    let bare_tag = position(IO_TOML, "tag = \"Speed\"", "Speed");
    assert_eq!(definition(&server, uri_of("io.toml"), bare_tag).await, None);
    let ads_var = position(ADS_TOML, "var = \"Speed\"", "Speed");
    assert_eq!(definition(&server, uri_of("ads.toml"), ads_var).await, None);
    let remote = position(RUNTIME_TOML, "Plant-1:TempA", "TempA");
    assert_eq!(
        definition(&server, uri_of("runtime.toml"), remote).await,
        None
    );
    for (file, text, marker, name) in [
        ("io.toml", IO_TOML, "tag = \"TempA\"", "TempA"),
        ("io.toml", IO_TOML, "tag = \"Main.Tank.Level\"", "Level"),
        ("ads.toml", ADS_TOML, "var = \"Main.Speed\"", "Speed"),
        ("runtime.toml", RUNTIME_TOML, "\"Utility\"", "Utility"),
        ("runtime.toml", RUNTIME_TOML, "\"Mode\"", "Mode"),
    ] {
        let at = position(text, marker, name);
        assert_eq!(
            definition(&server, uri_of(file), at).await,
            None,
            "{file}: {marker}"
        );
    }
}

/// A shipped example whose settings name its program's variables.
struct Example {
    /// Its folder, below the repository's `examples`.
    folder: &'static str,
    /// The settings file whose names the test follows.
    settings: &'static str,
    /// The source that declares the variables that the names name.
    declaring: &'static str,
    /// The example's other sources.
    others: &'static [&'static str],
    /// The names, as the settings file writes them.
    names: &'static [&'static str],
}

/// Opens the files `files` of the shipped example `folder`, below the repository's `examples`, as
/// VS Code opens them, and gives the example's folder.
async fn open_example(server: &StLanguageServer, folder: &str, files: &[&str]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(folder)
        .canonicalize()
        .expect("the example's folder");
    for file in files {
        let path = root.join(file);
        let language = if file.ends_with(".st") {
            "structured-text"
        } else {
            "toml"
        };
        server
            .did_open(DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: Url::from_file_path(&path).expect("a file URI"),
                    language_id: language.into(),
                    version: 1,
                    text: fs::read_to_string(&path).expect("an example's file"),
                },
            })
            .await;
    }
    root
}

/// The names that the shipped examples' settings hold go to their declarations: each `tag` of
/// `mqtt_traffic_light`'s io.toml to the variable of the program that its configuration runs as
/// `MainInstance`, and each `var` of `ads_line1`'s ads.toml to the global that `trust-runtime ads
/// import-symbols` generated at the top of a source, which the program reads as `VAR_EXTERNAL`.
/// Catches a global declared outside a configuration left out of the globals, the program's
/// `VAR_EXTERNAL` taken for the global, and an example whose names no longer name its program's
/// variables.
#[tokio::test]
async fn the_examples_names_go_to_their_declarations() {
    let examples = [
        Example {
            folder: "communication/mqtt_traffic_light",
            settings: "io.toml",
            declaring: "src/main.st",
            others: &["src/config.st"],
            names: &[
                "MainInstance.Green",
                "MainInstance.Yellow",
                "MainInstance.Red",
            ],
        },
        Example {
            folder: "communication/ads_line1",
            settings: "ads.toml",
            declaring: "src/generated/ads_generated.st",
            others: &["src/main.st", "src/config.st"],
            names: &[
                "line1_temp",
                "line1_ready",
                "line1_setpoint",
                "line1_status",
            ],
        },
    ];
    for Example {
        folder,
        settings,
        declaring,
        others,
        names,
    } in examples
    {
        let server = StLanguageServer::new(test_client());
        server.state.mark_index_first_pass_done();
        let mut files = vec![declaring];
        files.extend_from_slice(others);
        files.push(settings);
        let root = open_example(&server, folder, &files).await;
        let uri_of = |file: &str| Url::from_file_path(root.join(file)).expect("a file URI");
        let settings_text = fs::read_to_string(root.join(settings)).expect("the settings");
        let declaring_text = fs::read_to_string(root.join(declaring)).expect("the declarations");
        for name in names {
            let variable = name.rsplit('.').next().expect("the variable's name");
            let marker = format!("{variable} :");
            assert_eq!(
                definition(
                    &server,
                    uri_of(settings),
                    position(&settings_text, &format!("\"{name}\""), name)
                )
                .await,
                declared(&uri_of, declaring, &declaring_text, &marker, variable),
                "{folder}: {name}"
            );
        }
    }
}

#[path = "server_config_include_tests.rs"]
mod include;
#[path = "server_config_pattern_tests.rs"]
mod patterns;
#[path = "server_config_name_rename_tests.rs"]
mod rename;
#[path = "server_config_runtime_names_tests.rs"]
mod runtime_names;
#[path = "server_config_simulation_names_tests.rs"]
mod simulation_names;
#[path = "server_config_trust_names_tests.rs"]
mod trust_names;
#[path = "server_config_name_underline_tests.rs"]
mod underline;
