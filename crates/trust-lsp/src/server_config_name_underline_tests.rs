//! Specification 25 §12.6, the underline: a name of a variable of the program that names none as
//! its setting names one is underlined from truST with the code `config.variable`, an error where
//! the runtime refuses to start with it and a warning where it leaves it out, with the message
//! of the specification, and the underline follows the program's sources (specification 14
//! §6.6.12). Each expected message is worked out by hand from the sources of the parent module and
//! the specification's words.

use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tower_lsp::lsp_types::*;
use tower_lsp::LanguageServer;

use super::super::StLanguageServer;
use super::{declared, definition, open_example, open_project, position, range, MAIN, SOURCES};
use crate::handlers;
use crate::test_support::{initialize_test_client, test_client, test_client_with_socket};

const RUNTIME_TOML: &str = "\
[runtime.mesh]
publish = [\"Main.Tank.Level\", \"Speed\", \"Speedd\", \"Mode\", \"Main.Levels[4]\", \"Tank.Lvl\", \"Utility\", \"Main\"]

[runtime.mesh.subscribe]
\"Plant-1:TempA\" = \"TempA\"
\"Plant-1:Levels\" = \"Main.Levels[2]\"
\"Plant-1:Limit\" = \"Main.Limit\"
\"Plant-1:Bounds\" = \"Main.Bounds[1]\"
";

const IO_TOML: &str = "\
[io]
driver = \"mqtt\"

[[io.params.mappings]]
tag = \"Main.Speed\"

[[io.params.mappings]]
tag = \"Speed\"

[[io.params.mappings]]
tag = \"Mode\"

[[io.params.mappings]]
tag = \"TempA\"

[[io.params.mappings]]
tag = \"Mian.Speed\"

[[io.params.mappings]]
tag = \"Main.Sped\"

[[io.params.mappings]]
tag = \"Main.Tank.Level\"

[[io.params.mappings]]
tag = \"Main.P101\"

[[io.params.mappings]]
tag = \"Main.Scratch\"

[[io.params.mappings]]
tag = \"\"
";

const ADS_TOML: &str = "\
[[connections]]
name = \"line1\"

[[connections.points]]
var = \"TempA\"

[[connections.points]]
var = \"line1_tmp\"

[[connections.points]]
var = \"Utilty.Pressure\"

[[connections.points]]
var = \"Utility.Presure\"

[[connections.points]]
var = \"Main.Speed\"

[[connections.points]]
var = \"Pressure\"
";

const OPCUA_CLIENT_TOML: &str = "\
[[connections]]
name = \"plant\"

[[connections.points]]
var = \"global.TempA\"

[[connections.points]]
var = \"global.TempB\"
";

/// An `io.toml` whose one MQTT tag names a variable that `MAIN` does not declare.
const SPED_TAG: &str = "[io]\ndriver = \"mqtt\"\n\n[[io.params.mappings]]\ntag = \"Main.Sped\"\n";

/// The message, severity and range of an underline.
pub(super) type Underline = (String, DiagnosticSeverity, Range);

/// The underline of the name `name` of `text`, written there in quotes: an error.
fn error(text: &str, name: &str, message: &str) -> Underline {
    let quoted = format!("\"{name}\"");
    (
        message.to_owned(),
        DiagnosticSeverity::ERROR,
        range(text, &quoted, name),
    )
}

/// The underline of the name `name` of `text`, written there in quotes: a warning, whose message
/// ends with what the runtime does with the name.
fn warning(text: &str, name: &str, message: &str) -> Underline {
    let quoted = format!("\"{name}\"");
    (
        format!("{message} The runtime leaves it out."),
        DiagnosticSeverity::WARNING,
        range(text, &quoted, name),
    )
}

/// The underline of the `subscribe` value `name` of `text`, written there in quotes, for which the
/// runtime refuses each sample: a warning, whose message says so in place of the name left out.
fn sample_refused(text: &str, name: &str, message: &str) -> Underline {
    let quoted = format!("\"{name}\"");
    (
        message.to_owned(),
        DiagnosticSeverity::WARNING,
        range(text, &quoted, name),
    )
}

/// The underlines among `diagnostics`, each from truST.
pub(super) fn underlines(diagnostics: &[Diagnostic]) -> Vec<Underline> {
    diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.code == Some(NumberOrString::String("config.variable".into()))
        })
        .map(|diagnostic| {
            assert_eq!(
                diagnostic.source.as_deref(),
                Some("truST"),
                "{diagnostic:?}"
            );
            let severity = diagnostic.severity.expect("an underline's severity");
            (diagnostic.message.clone(), severity, diagnostic.range)
        })
        .collect()
}

/// What a pull answers for the open document `uri`.
pub(super) async fn pulled(server: &StLanguageServer, uri: Url) -> Vec<Diagnostic> {
    let report = server
        .diagnostic(DocumentDiagnosticParams {
            text_document: TextDocumentIdentifier { uri },
            identifier: None,
            previous_result_id: None,
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a diagnostics answer");
    let DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(full)) = report
    else {
        panic!("a full diagnostics report");
    };
    full.full_document_diagnostic_report.items
}

/// Each name that names no variable as its setting names one is underlined with the message and
/// severity of specification 25 §12.6: errors for an MQTT tag and a point's `var`, warnings for
/// the mesh's names, among them a `subscribe` value that names a constant or an element of one,
/// for which the runtime refuses each sample, and the runtime's refusal of the file's text beside
/// them; a `subscribe` value that names an array element is not underlined (specification 11,
/// "Data sharing"). Catches a name left without its underline, a warning where the runtime refuses
/// to start or an error where it runs, a message that names the wrong part, a tag without its
/// program instance not told its full name, or told one that two instances declare, a namespace's
/// global named by its name alone, a temporary taken for a variable, an instance taken for a value,
/// a constant or a constant's element taken for a variable that a sample writes, an element of
/// `subscribe` underlined as before 12 December 2026, an empty text underlined, and an underline
/// in place of the runtime's refusal.
#[tokio::test]
async fn each_name_that_names_no_variable_as_its_setting_names_one_is_underlined() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    server.state.set_diagnostic_pull_supported(true);
    server.state.set_diagnostic_refresh_supported(true);
    let configs = [
        ("runtime.toml", RUNTIME_TOML),
        ("io.toml", IO_TOML),
        ("ads.toml", ADS_TOML),
        ("opcua_client.toml", OPCUA_CLIENT_TOML),
    ];
    let uri_of = open_project(&server, &SOURCES, &configs).await;
    let tag_takes = "an MQTT tag names a program instance's variable, as `Instance.Variable`.";

    assert_eq!(
        underlines(&pulled(&server, uri_of("io.toml")).await),
        vec![
            error(
                IO_TOML,
                "Speed",
                "`Speed` leaves out its program instance: write `Main.Speed`."
            ),
            error(
                IO_TOML,
                "Mode",
                "An MQTT tag names a program instance's variable, as `Instance.Variable`."
            ),
            error(
                IO_TOML,
                "TempA",
                &format!("`TempA` is a global variable; {tag_takes}")
            ),
            error(
                IO_TOML,
                "Mian.Speed",
                "The program has no program instance `Mian`."
            ),
            error(
                IO_TOML,
                "Main.Sped",
                "Program instance `Main` has no variable `Sped`."
            ),
            error(
                IO_TOML,
                "Main.Tank.Level",
                &format!("`Main.Tank.Level` is a member; {tag_takes}")
            ),
            error(
                IO_TOML,
                "Main.P101",
                "`Main.P101` is an instance of `Pump`, which holds no value of its own."
            ),
            error(
                IO_TOML,
                "Main.Scratch",
                "Program instance `Main` has no variable `Scratch`."
            ),
        ]
    );
    assert_eq!(
        underlines(&pulled(&server, uri_of("ads.toml")).await),
        vec![
            error(
                ADS_TOML,
                "line1_tmp",
                "The program declares no global variable `line1_tmp`."
            ),
            error(
                ADS_TOML,
                "Utilty.Pressure",
                "The program declares no namespace `Utilty`."
            ),
            error(
                ADS_TOML,
                "Utility.Presure",
                "Namespace `Utility` has no `Presure`."
            ),
            error(
                ADS_TOML,
                "Main.Speed",
                "`Main.Speed` is a variable of a program instance; a point's `var` names a global \
                 variable."
            ),
            error(
                ADS_TOML,
                "Pressure",
                "The program declares no global variable `Pressure`."
            ),
        ]
    );
    assert_eq!(
        underlines(&pulled(&server, uri_of("opcua_client.toml")).await),
        vec![error(
            OPCUA_CLIENT_TOML,
            "global.TempB",
            "The program declares no global variable `TempB`."
        )]
    );
    let runtime = pulled(&server, uri_of("runtime.toml")).await;
    assert_eq!(
        underlines(&runtime),
        vec![
            warning(
                RUNTIME_TOML,
                "Speedd",
                "The program declares no variable `Speedd`."
            ),
            warning(
                RUNTIME_TOML,
                "Mode",
                "More than one program instance declares `Mode`: `Backup.Mode`, `Main.Mode`."
            ),
            warning(
                RUNTIME_TOML,
                "Main.Levels[4]",
                "`Main.Levels` has no element `[4]`."
            ),
            warning(RUNTIME_TOML, "Tank.Lvl", "`Main.Tank` has no member `Lvl`."),
            warning(
                RUNTIME_TOML,
                "Utility",
                "`Utility` is a namespace; `publish` names a variable."
            ),
            warning(
                RUNTIME_TOML,
                "Main",
                "`Main` is an instance of `MainProgram`, which holds no value of its own."
            ),
            sample_refused(
                RUNTIME_TOML,
                "Main.Limit",
                "`Main.Limit` is a constant: the runtime refuses each sample for it."
            ),
            sample_refused(
                RUNTIME_TOML,
                "Main.Bounds[1]",
                "`Main.Bounds[1]` is a constant: the runtime refuses each sample for it."
            ),
        ]
    );
    assert!(
        runtime
            .iter()
            .any(|diagnostic| diagnostic.code
                == Some(NumberOrString::String("config.runtime".into()))),
        "the runtime's refusal of the file's text shows beside the underlines: {runtime:?}"
    );
}

/// The publications of diagnostics that a client receives, gathered as the server sends them, so
/// that the server never waits for the test to read them.
pub(super) fn gathered(
    mut socket: tower_lsp::ClientSocket,
) -> UnboundedReceiver<PublishDiagnosticsParams> {
    let (sender, published) = unbounded_channel();
    tokio::spawn(async move {
        while let Some(message) = socket.next().await {
            if message.method() != "textDocument/publishDiagnostics" {
                continue;
            }
            let params = message
                .params()
                .cloned()
                .expect("the notification's params");
            let params = serde_json::from_value(params).expect("publishDiagnostics params");
            if sender.send(params).is_err() {
                return;
            }
        }
    });
    published
}

/// The underlines of the next diagnostics published for `uri`.
async fn next_underlines(
    published: &mut UnboundedReceiver<PublishDiagnosticsParams>,
    uri: &Url,
) -> Vec<Underline> {
    loop {
        let params = tokio::time::timeout(Duration::from_secs(10), published.recv())
            .await
            .expect("the server publishes within 10 s")
            .expect("the client's socket stays open");
        if params.uri == *uri {
            return underlines(&params.diagnostics);
        }
    }
}

/// The client's change, to version `version`, of the text of `MAIN` between `from` and `to`.
pub(super) fn source_changed(
    uri: Url,
    version: i32,
    from: Position,
    to: Position,
    text: &str,
) -> DidChangeTextDocumentParams {
    DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier { uri, version },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(Range::new(from, to)),
            range_length: None,
            text: text.into(),
        }],
    }
}

/// To a client that does not pull diagnostics, the underline goes when a source, as it is typed,
/// declares the variable that the name names, and comes back when the declaration goes. Catches
/// an underline that rests on the saved files, and one published only when the configuration
/// file itself changes.
#[tokio::test(flavor = "current_thread")]
async fn the_underline_follows_the_programs_sources() {
    let (client, mut service, socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let mut published = gathered(socket);
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(&server, &SOURCES, &[("io.toml", SPED_TAG)]).await;
    let io = uri_of("io.toml");
    let sped = vec![error(
        SPED_TAG,
        "Main.Sped",
        "Program instance `Main` has no variable `Sped`.",
    )];
    assert_eq!(next_underlines(&mut published, &io).await, sped);

    // `MAIN`'s line 2 is the first line after `VAR`.
    assert!(MAIN.starts_with("PROGRAM MainProgram\nVAR\n"));
    let start = Position::new(2, 0);
    let declared = "    Sped : REAL;\n";
    server
        .did_change(source_changed(
            uri_of("src/Main.st"),
            2,
            start,
            start,
            declared,
        ))
        .await;
    assert_eq!(next_underlines(&mut published, &io).await, vec![]);
    server
        .did_change(source_changed(
            uri_of("src/Main.st"),
            3,
            start,
            Position::new(3, 0),
            "",
        ))
        .await;
    assert_eq!(next_underlines(&mut published, &io).await, sped);
}

/// The client's opening of the document `uri`, in the language `language`, with the text `text`.
async fn open(server: &StLanguageServer, uri: &Url, language: &str, text: &str) {
    server
        .did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.clone(),
                language_id: language.into(),
                version: 1,
                text: text.into(),
            },
        })
        .await;
}

/// The first pass of the workspace's indexing, of `folder` as the server's one workspace folder.
async fn index_folder(server: &StLanguageServer, folder: &std::path::Path) {
    let folder = Url::from_directory_path(folder).expect("a folder URI");
    server.state.set_workspace_folders(vec![folder]);
    handlers::index_workspace_background_with_refresh(
        server.client.clone(),
        std::sync::Arc::clone(&server.state),
    );
    server.state.wait_for_index_first_pass().await;
}

/// Writes the files of a project in `folder`: its sources in `src`, read by its `trust-lsp.toml`,
/// and `runtime.toml` with the text `runtime_toml`.
fn write_project(folder: &std::path::Path, runtime_toml: &str) {
    std::fs::create_dir_all(folder.join("src")).expect("the project's sources");
    let files = [
        ("trust-lsp.toml", PROJECT_SETTINGS),
        ("runtime.toml", runtime_toml),
    ];
    for (name, text) in SOURCES.iter().chain(&files) {
        std::fs::write(folder.join(name), text).expect("a project file");
    }
}

/// The settings of a project whose sources lie in `src`.
const PROJECT_SETTINGS: &str = "[project]\ninclude_paths = [\"src\"]\n";

/// To a client that does not pull diagnostics, the underline follows the pass of the workspace's
/// indexing that a change of the project's settings starts in the background (specification 14
/// §6.6.12): `trust-lsp.toml` gains the library `libs/extra`, whose source declares the namespace
/// `Extra` with its global `Flow`, and the underline of the mesh's `Extra.Flow` goes once the pass
/// has read the library. Catches underlines published again only as the change arrives, from the
/// program as it was before the pass.
#[tokio::test(flavor = "current_thread")]
async fn the_underline_follows_a_background_pass_of_the_index() {
    let (client, mut service, socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let mut published = gathered(socket);
    let server = StLanguageServer::new(client);
    let folder = trust_test_support::unique_temp_path("config-names-library");
    let runtime_toml = "[runtime.mesh]\npublish = [\"Extra.Flow\"]\n";
    write_project(&folder, runtime_toml);
    let library = folder.join("libs").join("extra");
    std::fs::create_dir_all(&library).expect("the library's folder");
    std::fs::write(
        library.join("Extra.st"),
        "NAMESPACE Extra\nVAR_GLOBAL\n    Flow : REAL;\nEND_VAR\nEND_NAMESPACE\n",
    )
    .expect("the library's source");
    index_folder(&server, &folder).await;
    let runtime = Url::from_file_path(folder.join("runtime.toml")).expect("a file URI");
    open(&server, &runtime, "toml", runtime_toml).await;
    assert_eq!(
        next_underlines(&mut published, &runtime).await,
        vec![warning(
            runtime_toml,
            "Extra.Flow",
            "The program declares no variable `Extra`."
        )]
    );

    let with_library =
        format!("{PROJECT_SETTINGS}\n[[libraries]]\nname = \"Extra\"\npath = \"libs/extra\"\n");
    std::fs::write(folder.join("trust-lsp.toml"), with_library).expect("the new settings");
    server
        .did_change_watched_files(DidChangeWatchedFilesParams {
            changes: vec![FileEvent {
                uri: Url::from_file_path(folder.join("trust-lsp.toml")).expect("a file URI"),
                typ: FileChangeType::CHANGED,
            }],
        })
        .await;
    // The publication as the change arrives is made before the pass, from the program without the
    // library; the one after the pass has no underline.
    while !next_underlines(&mut published, &runtime).await.is_empty() {}
}

/// To a client that does not pull diagnostics, the underline follows a source renamed on disk
/// (specification 14 §6.6.12): the mesh's `Extra.Flow` is not underlined while `src/Extra.st`
/// declares the namespace `Extra` with its global `Flow`, and is underlined once that file is
/// renamed `src/Extra.txt`, which is no source, by a rename that comes without a change of the
/// watched files. Catches a rename that publishes again only the sources' diagnostics, as until 14
/// December 2026 (checklist G661).
#[tokio::test(flavor = "current_thread")]
async fn the_underline_follows_a_source_renamed_on_disk() {
    let (client, mut service, socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let mut published = gathered(socket);
    let server = StLanguageServer::new(client);
    let folder = trust_test_support::unique_temp_path("config-names-renamed");
    let runtime_toml = "[runtime.mesh]\npublish = [\"Extra.Flow\"]\n";
    write_project(&folder, runtime_toml);
    let source = folder.join("src").join("Extra.st");
    std::fs::write(
        &source,
        "NAMESPACE Extra\nVAR_GLOBAL\n    Flow : REAL;\nEND_VAR\nEND_NAMESPACE\n",
    )
    .expect("the source of Extra");
    index_folder(&server, &folder).await;
    let runtime = Url::from_file_path(folder.join("runtime.toml")).expect("a file URI");
    open(&server, &runtime, "toml", runtime_toml).await;
    assert_eq!(
        next_underlines(&mut published, &runtime).await,
        vec![],
        "src/Extra.st declares Extra.Flow"
    );

    let renamed = folder.join("src").join("Extra.txt");
    std::fs::rename(&source, &renamed).expect("the rename on disk");
    server
        .did_rename_files(RenameFilesParams {
            files: vec![FileRename {
                old_uri: Url::from_file_path(&source)
                    .expect("a file URI")
                    .to_string(),
                new_uri: Url::from_file_path(&renamed)
                    .expect("a file URI")
                    .to_string(),
            }],
        })
        .await;
    assert_eq!(
        next_underlines(&mut published, &runtime).await,
        vec![warning(
            runtime_toml,
            "Extra.Flow",
            "The program declares no variable `Extra`."
        )],
        "the renamed file is no source"
    );
}

/// To a client that does not pull diagnostics, the underline follows the pass of the workspace's
/// indexing that forms a project the server has not formed yet, which the opening of one of its
/// sources starts in the background (specification 14 §6.6.12, §7.6): the project folder `plant`
/// comes into the workspace folder after its indexing; while the program is the one source the
/// client opens, `Main.st`, the mesh's `Utility.Pressure` is underlined, and the underline goes
/// once the pass has formed the project and read `Utility.st`. Catches a pass that forms a project
/// without publishing its configuration documents again.
#[tokio::test(flavor = "current_thread")]
async fn the_underline_follows_the_pass_that_forms_a_project() {
    let (client, mut service, socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let mut published = gathered(socket);
    let server = StLanguageServer::new(client);
    let workspace = trust_test_support::unique_temp_path("config-names-unseen");
    std::fs::create_dir_all(&workspace).expect("the workspace folder");
    index_folder(&server, &workspace).await;

    let plant = workspace.join("plant");
    let runtime_toml = "[runtime.mesh]\npublish = [\"Utility.Pressure\"]\n";
    write_project(&plant, runtime_toml);
    let runtime = Url::from_file_path(plant.join("runtime.toml")).expect("a file URI");
    open(&server, &runtime, "toml", runtime_toml).await;
    // The server reads no source of the folder yet, so there is no program to name.
    assert_eq!(next_underlines(&mut published, &runtime).await, vec![]);

    let main = Url::from_file_path(plant.join("src").join("Main.st")).expect("a file URI");
    open(&server, &main, "structured-text", MAIN).await;
    assert_eq!(
        next_underlines(&mut published, &runtime).await,
        vec![warning(
            runtime_toml,
            "Utility.Pressure",
            "The program declares no variable `Utility`."
        )]
    );
    assert_eq!(next_underlines(&mut published, &runtime).await, vec![]);
}

/// A name in a folder of which the server reads no source is not underlined, as there is no
/// program to name. Catches every name of a file outside a project underlined.
#[tokio::test(flavor = "current_thread")]
async fn a_name_without_a_program_is_not_underlined() {
    let (client, mut service, socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let mut published = gathered(socket);
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(&server, &[], &[("io.toml", SPED_TAG)]).await;
    assert_eq!(
        next_underlines(&mut published, &uri_of("io.toml")).await,
        vec![]
    );
}

/// A program's `VAR_GLOBAL` in a namespace is named by its namespace's name and its own, as the
/// runtime names it (specification 10): `Cell.Shared` in the mesh's `publish` and in an ADS
/// point's `var` is not underlined, and goes to the declaration. `Shared` alone names no variable
/// of the runtime, and `Cell.Shard` nothing in `Cell`, each with the message of specification 25
/// §12.6. Catches `Cell.Shared` underlined as a name of nothing (checklist G665) and going
/// nowhere, and `Shared` taken for it.
#[tokio::test]
async fn a_namespaced_programs_global_is_named_below_its_namespace() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    server.state.set_diagnostic_pull_supported(true);
    server.state.set_diagnostic_refresh_supported(true);
    let source = "NAMESPACE Cell\nPROGRAM Filler\nVAR_GLOBAL\n    Shared : INT := 3;\nEND_VAR\nEND_PROGRAM\nEND_NAMESPACE\n";
    let runtime_toml = "[runtime.mesh]\npublish = [\"Cell.Shared\", \"Shared\", \"Cell.Shard\"]\n";
    let ads_toml =
        "[[connections]]\nname = \"line1\"\n\n[[connections.points]]\nvar = \"Cell.Shared\"\n";
    let uri_of = open_project(
        &server,
        &[("src/Cell.st", source)],
        &[("runtime.toml", runtime_toml), ("ads.toml", ads_toml)],
    )
    .await;
    assert_eq!(
        underlines(&pulled(&server, uri_of("runtime.toml")).await),
        vec![
            warning(
                runtime_toml,
                "Shared",
                "The program declares no variable `Shared`."
            ),
            warning(
                runtime_toml,
                "Cell.Shard",
                "Namespace `Cell` has no `Shard`."
            ),
        ]
    );
    assert_eq!(
        underlines(&pulled(&server, uri_of("ads.toml")).await),
        vec![]
    );
    assert_eq!(
        definition(
            &server,
            uri_of("runtime.toml"),
            position(runtime_toml, "\"Cell.Shared\"", "Shared")
        )
        .await,
        declared(&uri_of, "src/Cell.st", source, "Shared : INT", "Shared")
    );
}

/// The names of the shipped examples' settings are not underlined: `mqtt_traffic_light`'s and
/// `multi_driver`'s MQTT tags and `ads_line1`'s ADS points. Catches an underline of a name that
/// names its variable, and an example whose names no longer name its program's variables.
#[tokio::test]
async fn the_examples_names_are_not_underlined() {
    let examples: [(&str, &[&str]); 3] = [
        (
            "communication/mqtt_traffic_light",
            &["src/main.st", "src/config.st", "io.toml"],
        ),
        (
            "communication/multi_driver",
            &["src/main.st", "src/config.st", "io.toml"],
        ),
        (
            "communication/ads_line1",
            &[
                "src/generated/ads_generated.st",
                "src/main.st",
                "src/config.st",
                "ads.toml",
            ],
        ),
    ];
    for (folder, files) in examples {
        let server = StLanguageServer::new(test_client());
        server.state.mark_index_first_pass_done();
        let root = open_example(&server, folder, files).await;
        let settings = files.last().expect("the settings file");
        let uri = Url::from_file_path(root.join(settings)).expect("a file URI");
        let (_, diagnostics) = handlers::checked_document_diagnostics(&server.state, &uri)
            .await
            .expect("the settings file is open");
        assert_eq!(underlines(&diagnostics), vec![], "{folder}: {settings}");
    }
}
