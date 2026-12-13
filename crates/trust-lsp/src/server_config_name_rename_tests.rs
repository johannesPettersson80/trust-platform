//! Specification 25 §12.6, rename and Find All References: renaming in the program's sources what
//! a configuration file's name of a variable names renames it in the name as well, part by part,
//! and changes no other byte, where Go to Definition follows the name; Find All References lists
//! each such part. The files are those of the runtime project that holds the source and of each
//! workspace folder's runtime project, as the editor holds them where they are open. Each expected
//! line is the file's line with its parts renamed by hand, from the sources of the parent module.

use std::collections::BTreeMap;

use tower_lsp::lsp_types::*;
use tower_lsp::LanguageServer;

use super::super::StLanguageServer;
use super::{at, open_project, range, CONFIGURATION, MAIN, SOURCES, STANDBY, TYPES, UTILITY};
use crate::config::ProjectConfig;
use crate::test_support::test_client;

const PUBLISH: &str = "publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Speed\", \"Main.Levels[2]\", \"Main.P101.Running\", \"TempA\", \"Utility.Pressure\", \"Main.Sped\"]";

const RUNTIME_TOML: &str = "\
[runtime.mesh]
publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Speed\", \"Main.Levels[2]\", \"Main.P101.Running\", \"TempA\", \"Utility.Pressure\", \"Main.Sped\"]

[runtime.mesh.subscribe]
\"Plant-1:Speed\" = \"Main.Speed\"
\"Plant-1:Level\" = \"Main.Tank.Level\"
";

const IO_TOML: &str = "\
[io]
driver = \"mqtt\"

[[io.params.mappings]]
tag = \"Main.Speed\"
topic = \"plant/speed\"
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
var = \"Main.Speed\"

[[connections.points]]
symbol = \"GVL.Pressure\"
var = \"Utility.Pressure\"
";

/// The project's configuration files, each with its file's name.
const CONFIGS: [(&str, &str); 4] = [
    ("runtime.toml", RUNTIME_TOML),
    ("io.toml", IO_TOML),
    ("opcua_client.toml", OPCUA_CLIENT_TOML),
    ("ads.toml", ADS_TOML),
];

/// A server whose project's sources and configuration files are open, with the URI of each file
/// by its name.
async fn project() -> (StLanguageServer, impl Fn(&str) -> Url) {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(&server, &SOURCES, &CONFIGS).await;
    (server, uri_of)
}

/// Each configuration file of `configs` that renaming `name`, where `marker` starts in the source
/// `file` with the text `text`, to `new_name` changes, by its name, with its text as the rename's
/// edit leaves it.
pub(super) async fn renamed(
    server: &StLanguageServer,
    uri_of: &impl Fn(&str) -> Url,
    configs: &[(&'static str, &str)],
    (file, text): (&str, &str),
    (marker, name): (&str, &str),
    new_name: &str,
) -> BTreeMap<&'static str, String> {
    let edit = server
        .rename(RenameParams {
            text_document_position: at(uri_of(file), super::position(text, marker, name)),
            new_name: new_name.into(),
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("a rename answer")
        .unwrap_or_else(|| panic!("an edit renaming `{name}`"));
    let edits = edits_by_file(edit);
    configs
        .iter()
        .filter_map(|(config, config_text)| {
            let edits = edits.get(&uri_of(config))?;
            Some((*config, applied(config_text, edits)))
        })
        .collect()
}

/// The text edits of `edit`, by file, whichever form the edit takes.
fn edits_by_file(edit: WorkspaceEdit) -> BTreeMap<Url, Vec<TextEdit>> {
    let mut edits: BTreeMap<Url, Vec<TextEdit>> = BTreeMap::new();
    for (uri, changes) in edit.changes.unwrap_or_default() {
        edits.entry(uri).or_default().extend(changes);
    }
    let documents = match edit.document_changes {
        Some(DocumentChanges::Edits(documents)) => documents,
        Some(DocumentChanges::Operations(operations)) => operations
            .into_iter()
            .filter_map(|operation| match operation {
                DocumentChangeOperation::Edit(document) => Some(document),
                DocumentChangeOperation::Op(_) => None,
            })
            .collect(),
        None => Vec::new(),
    };
    for document in documents {
        edits.entry(document.text_document.uri).or_default().extend(
            document.edits.into_iter().map(|edit| match edit {
                OneOf::Left(edit) => edit,
                OneOf::Right(annotated) => annotated.text_edit,
            }),
        );
    }
    edits
}

/// `text` with `edits` applied. Its lines are ASCII, so a position's character is its byte.
fn applied(text: &str, edits: &[TextEdit]) -> String {
    let offset = |position: Position| {
        text.split_inclusive('\n')
            .take(position.line as usize)
            .map(str::len)
            .sum::<usize>()
            + position.character as usize
    };
    let mut spans: Vec<_> = edits
        .iter()
        .map(|edit| {
            (
                offset(edit.range.start),
                offset(edit.range.end),
                &edit.new_text,
            )
        })
        .collect();
    spans.sort_by_key(|span| std::cmp::Reverse(span.0));
    let mut text = text.to_owned();
    for (start, end, new_text) in spans {
        text.replace_range(start..end, new_text);
    }
    text
}

/// Each configuration file of `CONFIGS` named in `changed`, with its text where each of its lines
/// written first in a pair reads as the second.
fn changed(changed: &[(&'static str, &[(&str, &str)])]) -> BTreeMap<&'static str, String> {
    changed
        .iter()
        .map(|(config, lines)| {
            let (_, text) = CONFIGS
                .iter()
                .find(|(name, _)| name == config)
                .expect("a configuration file of the project");
            (*config, with_lines(text, lines))
        })
        .collect()
}

/// `text` with each of its lines written first in a pair of `lines` reading as the second.
pub(super) fn with_lines(text: &str, lines: &[(&str, &str)]) -> String {
    for (from, _) in lines {
        assert!(
            text.lines().any(|line| line == *from),
            "`{from}` is a line of the file"
        );
    }
    text.split_inclusive('\n')
        .map(|line| {
            let bare = line.trim_end_matches('\n');
            match lines.iter().find(|(from, _)| *from == bare) {
                Some((_, to)) => format!("{to}\n"),
                None => line.to_owned(),
            }
        })
        .collect()
}

/// Specification 25 §12.6: renaming a program's variable, a structure's field, a program
/// instance, a global, a function block's output, a namespace's global, an array and a namespace
/// renames each part of a name that names it, and only that part: the field `Level` also below an
/// array's element, `Main.Tanks[2].Level`. A variable's name alone,
/// `Speed`, follows its variable but not its instance; the key of a `subscribe` entry, the other
/// runtime's name, stays; so do a name that names nothing (`Main.Sped`), names that their
/// settings do not take (an MQTT `tag` of a member, `Main.Tank.Level`; a point's `var` of a
/// program's variable, `Main.Speed`) and every other text that holds the same letters (a topic, a
/// node id, a PLC's symbol). Renaming the program `MainProgram`, which the configuration runs as
/// `Main`, changes no name.
///
/// Catches a rename that leaves the configuration files as they are, one that replaces the text
/// wherever it occurs, one that matches a part by its name instead of its declaration, one that
/// writes an instance into a name alone, a part off by the instance's place or the `global.`
/// prefix, an element's indices taken as a name, and a name that Go to Definition does not
/// follow renamed.
#[tokio::test]
async fn a_rename_renames_each_part_of_a_name_that_names_what_it_renames() {
    let (server, uri_of) = project().await;
    let rename = |file, at, new_name| renamed(&server, &uri_of, &CONFIGS, file, at, new_name);
    let main = ("src/Main.st", MAIN);
    let types = ("src/Types.st", TYPES);
    let configuration = ("src/Configuration.st", CONFIGURATION);
    let utility = ("src/Utility.st", UTILITY);

    assert_eq!(
        rename(main, ("    Speed : REAL;", "Speed"), "Velocity").await,
        changed(&[
            (
                "runtime.toml",
                &[
                    (PUBLISH, "publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Velocity\", \"Main.Levels[2]\", \"Main.P101.Running\", \"TempA\", \"Utility.Pressure\", \"Main.Sped\"]"),
                    (
                        "\"Plant-1:Speed\" = \"Main.Speed\"",
                        "\"Plant-1:Speed\" = \"Main.Velocity\""
                    ),
                ]
            ),
            ("io.toml", &[("tag = \"Main.Speed\"", "tag = \"Main.Velocity\"")]),
        ]),
        "the program's variable `Speed`"
    );
    assert_eq!(
        rename(types, ("        Level : REAL;", "Level"), "Height").await,
        changed(&[(
            "runtime.toml",
            &[
                (PUBLISH, "publish = [\"Main.Tank.Height\", \"Main.Tanks[2].Height\", \"Speed\", \"Main.Levels[2]\", \"Main.P101.Running\", \"TempA\", \"Utility.Pressure\", \"Main.Sped\"]"),
                (
                    "\"Plant-1:Level\" = \"Main.Tank.Level\"",
                    "\"Plant-1:Level\" = \"Main.Tank.Height\""
                ),
            ]
        )]),
        "the structure's field `Level`"
    );
    assert_eq!(
        rename(configuration, ("PROGRAM Main WITH", "Main"), "Line1").await,
        changed(&[
            (
                "runtime.toml",
                &[
                    (PUBLISH, "publish = [\"Line1.Tank.Level\", \"Line1.Tanks[2].Level\", \"Speed\", \"Line1.Levels[2]\", \"Line1.P101.Running\", \"TempA\", \"Utility.Pressure\", \"Main.Sped\"]"),
                    (
                        "\"Plant-1:Speed\" = \"Main.Speed\"",
                        "\"Plant-1:Speed\" = \"Line1.Speed\""
                    ),
                    (
                        "\"Plant-1:Level\" = \"Main.Tank.Level\"",
                        "\"Plant-1:Level\" = \"Line1.Tank.Level\""
                    ),
                ]
            ),
            ("io.toml", &[("tag = \"Main.Speed\"", "tag = \"Line1.Speed\"")]),
        ]),
        "the program instance `Main`"
    );
    assert_eq!(
        rename(configuration, ("    TempA : REAL;", "TempA"), "TempB").await,
        changed(&[
            (
                "runtime.toml",
                &[(PUBLISH, "publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Speed\", \"Main.Levels[2]\", \"Main.P101.Running\", \"TempB\", \"Utility.Pressure\", \"Main.Sped\"]")]
            ),
            (
                "opcua_client.toml",
                &[("var = \"global.TempA\"", "var = \"global.TempB\"")]
            ),
        ]),
        "the global `TempA`"
    );
    assert_eq!(
        rename(types, ("    Running : BOOL;", "Running"), "Active").await,
        changed(&[(
            "runtime.toml",
            &[(PUBLISH, "publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Speed\", \"Main.Levels[2]\", \"Main.P101.Active\", \"TempA\", \"Utility.Pressure\", \"Main.Sped\"]")]
        )]),
        "the function block's output `Running`"
    );
    assert_eq!(
        rename(utility, ("    Pressure : REAL;", "Pressure"), "Force").await,
        changed(&[
            (
                "runtime.toml",
                &[(PUBLISH, "publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Speed\", \"Main.Levels[2]\", \"Main.P101.Running\", \"TempA\", \"Utility.Force\", \"Main.Sped\"]")]
            ),
            (
                "ads.toml",
                &[("var = \"Utility.Pressure\"", "var = \"Utility.Force\"")]
            ),
        ]),
        "the namespace's global `Pressure`"
    );
    assert_eq!(
        rename(main, ("    Levels : ARRAY", "Levels"), "Heights").await,
        changed(&[(
            "runtime.toml",
            &[(PUBLISH, "publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Speed\", \"Main.Heights[2]\", \"Main.P101.Running\", \"TempA\", \"Utility.Pressure\", \"Main.Sped\"]")]
        )]),
        "the array `Levels`"
    );
    assert_eq!(
        rename(utility, ("NAMESPACE Utility", "Utility"), "Site").await,
        changed(&[
            (
                "runtime.toml",
                &[(PUBLISH, "publish = [\"Main.Tank.Level\", \"Main.Tanks[2].Level\", \"Speed\", \"Main.Levels[2]\", \"Main.P101.Running\", \"TempA\", \"Site.Pressure\", \"Main.Sped\"]")]
            ),
            (
                "ads.toml",
                &[("var = \"Utility.Pressure\"", "var = \"Site.Pressure\"")]
            ),
        ]),
        "the namespace `Utility`"
    );
    assert_eq!(
        rename(main, ("PROGRAM MainProgram", "MainProgram"), "FillProgram").await,
        BTreeMap::new(),
        "the program `MainProgram`, which the configuration runs as `Main`"
    );
}

/// Specification 25 §12.6: in a project without a configuration, each program runs under its own
/// name, so renaming the program `MainProgram` to `FillProgram` changes `MainProgram.Speed` to
/// `FillProgram.Speed`.
///
/// Catches a rename that takes a program's name for a program instance's only where a
/// configuration names the instance.
#[tokio::test]
async fn a_programs_rename_renames_it_where_it_runs_under_its_own_name() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let runtime_toml = "[runtime.mesh]\npublish = [\"MainProgram.Speed\"]\n";
    let configs = [("runtime.toml", runtime_toml)];
    let uri_of = open_project(
        &server,
        &[("src/Main.st", MAIN), ("src/Types.st", TYPES)],
        &configs,
    )
    .await;

    assert_eq!(
        renamed(
            &server,
            &uri_of,
            &configs,
            ("src/Main.st", MAIN),
            ("PROGRAM MainProgram", "MainProgram"),
            "FillProgram"
        )
        .await,
        BTreeMap::from([(
            "runtime.toml",
            "[runtime.mesh]\npublish = [\"FillProgram.Speed\"]\n".to_owned()
        )])
    );
}

async fn references(server: &StLanguageServer, uri: Url, position: Position) -> Vec<Location> {
    let mut found = server
        .references(ReferenceParams {
            text_document_position: at(uri, position),
            context: ReferenceContext {
                include_declaration: false,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a references answer")
        .unwrap_or_default();
    found.sort_by_key(|location| {
        (
            location.uri.to_string(),
            location.range.start.line,
            location.range.start.character,
        )
    });
    found
}

/// Specification 25 §12.6: Find All References on the program's variable `Speed`, which the
/// program's code does not use, lists the part `Speed` of each name that names it: `Speed` in
/// `publish`, `Main.Speed` in `subscribe` and the MQTT `tag` `Main.Speed`, and neither the key
/// `"Plant-1:Speed"` nor the point's `var` `Main.Speed`, which names no global. It reads a file
/// that is open as the editor holds it, here with a line more above the names, and one that is
/// not open from its folder.
///
/// Catches references that leave the configuration files out, that read an open file from disk,
/// that read only the open files, and that list a part that names something else.
#[tokio::test]
async fn find_all_references_lists_each_part_as_the_editor_holds_its_file() {
    let (server, uri_of) = project().await;
    let speed = || super::position(MAIN, "    Speed : REAL;", "Speed");
    let expected = |runtime_toml: &str| {
        vec![
            Location {
                uri: uri_of("io.toml"),
                range: range(IO_TOML, "tag = \"Main.Speed\"", "Speed"),
            },
            Location {
                uri: uri_of("runtime.toml"),
                range: range(runtime_toml, "\"Speed\"", "Speed"),
            },
            Location {
                uri: uri_of("runtime.toml"),
                range: range(runtime_toml, "= \"Main.Speed\"", "Speed"),
            },
        ]
    };
    assert_eq!(
        references(&server, uri_of("src/Main.st"), speed()).await,
        expected(RUNTIME_TOML)
    );

    let edited = format!("# Shared with Plant-1.\n{RUNTIME_TOML}");
    server
        .did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: uri_of("runtime.toml"),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: edited.clone(),
            }],
        })
        .await;
    server
        .did_close(DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier {
                uri: uri_of("io.toml"),
            },
        })
        .await;
    assert_eq!(
        references(&server, uri_of("src/Main.st"), speed()).await,
        expected(&edited),
        "the open runtime.toml as the editor holds it, io.toml from its folder"
    );
}

/// Specification 25 §12.6: a source outside the runtime project, a library's, renames the names
/// of the configuration files of each workspace folder's runtime project: renaming the function
/// block's output `Running` in the library changes `Main.P101.Running` in the workspace folder's
/// `runtime.toml` to `Main.P101.Active`. No folder above the library holds `runtime.toml`.
///
/// Catches a rename that looks only above its source.
#[tokio::test]
async fn a_rename_in_a_library_renames_the_names_of_the_workspace_folders_project() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let runtime_toml = "[runtime.mesh]\npublish = [\"Main.P101.Running\"]\n";
    let configs = [("runtime.toml", runtime_toml)];
    let uri_of = open_project(
        &server,
        &[
            ("src/Main.st", MAIN),
            ("src/Standby.st", STANDBY),
            ("src/Configuration.st", CONFIGURATION),
        ],
        &configs,
    )
    .await;
    let library_of = open_project(&server, &[("src/Types.st", TYPES)], &[]).await;
    let root = uri_of("runtime.toml")
        .to_file_path()
        .expect("a path")
        .parent()
        .expect("the project's folder")
        .to_path_buf();
    assert!(
        library_of("src/Types.st")
            .to_file_path()
            .expect("a path")
            .ancestors()
            .all(|folder| !folder.join("runtime.toml").is_file()),
        "no folder above the library holds runtime.toml"
    );
    server.state.set_workspace_config(
        Url::from_directory_path(&root).expect("a folder URI"),
        ProjectConfig::load(&root),
    );

    let edit = server
        .rename(RenameParams {
            text_document_position: at(
                library_of("src/Types.st"),
                super::position(TYPES, "    Running : BOOL;", "Running"),
            ),
            new_name: "Active".into(),
            work_done_progress_params: WorkDoneProgressParams::default(),
        })
        .await
        .expect("a rename answer")
        .expect("an edit");
    let edits = edits_by_file(edit);
    assert_eq!(
        edits
            .get(&uri_of("runtime.toml"))
            .map(|edits| applied(runtime_toml, edits)),
        Some("[runtime.mesh]\npublish = [\"Main.P101.Active\"]\n".to_owned())
    );
}
