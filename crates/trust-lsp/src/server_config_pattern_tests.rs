//! Specification 25 §12.6: hovering a pattern of `runtime.toml` over the names of the program's
//! variables lists the names that it matches, and a pattern that matches none is underlined. The
//! names that each server can publish in the program of `SOURCES` are worked out by hand from
//! specification 11: the OPC UA server's are the globals `TempA` and `Utility.Pressure` and the
//! variables `Main.Speed`, `Main.Mode`, `Main.Limit` and `Backup.Mode`, but no structure, array,
//! instance or temporary; the ADS server's are the globals `TempA` and `Utility.Pressure`,
//! published under `symbol_namespace = "Plant"` as `Plant.global.TempA` and
//! `Plant.global.Utility.Pressure`.

use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use tower_lsp::lsp_types::*;
use tower_lsp::LanguageServer;

use super::super::StLanguageServer;
use super::underline::{gathered, pulled, source_changed};
use super::{hover, open_project, position, range, MAIN, SOURCES};
use crate::test_support::{initialize_test_client, test_client, test_client_with_socket};

/// A file that the runtime takes: each pattern of `writable` is one that a pattern of `expose`
/// covers (specification 11).
const RUNTIME_TOML: &str = "\
[runtime.opcua]
expose = [\"Main.*\", \"main.speed\", \"Main.Tank\", \"Main.P101\"]

[runtime.ads_server]
symbol_namespace = \"Plant\"
expose = [\"Plant.global.*\", \"Utility.Pressure\", \"global.TempA\"]
writable = [\"Plant.global.TempA\", \"Plant.global.Utility.Pressur\", \"Plant.global.utility.pressure\"]
";

/// A file whose patterns' matches are not told: a text that is no glob pattern, an empty text, a
/// text with a `%`, and a pattern of `writable` while a pattern of `expose` is no glob pattern.
const UNTOLD_TOML: &str = "\
[runtime.opcua]
expose = [\"Main.[\", \"\", \"%IX0.*\"]

[runtime.ads_server]
expose = [\"global.[\"]
writable = [\"global.Nothing\"]
";

/// A server whose project's sources and `runtime.toml` are open, with the URI of `runtime.toml`.
pub(super) async fn project(
    sources: &[(&str, &str)],
    runtime_toml: &str,
) -> (StLanguageServer, Url) {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(&server, sources, &[("runtime.toml", runtime_toml)]).await;
    (server, uri_of("runtime.toml"))
}

/// The underlines of patterns among `diagnostics`, each as its message and range: warnings from
/// truST.
pub(super) fn pattern_underlines(diagnostics: &[Diagnostic]) -> Vec<(String, Range)> {
    diagnostics
        .iter()
        .filter(|item| item.code == Some(NumberOrString::String("config.pattern".into())))
        .map(|item| {
            assert_eq!(item.severity, Some(DiagnosticSeverity::WARNING), "{item:?}");
            assert_eq!(item.source.as_deref(), Some("truST"), "{item:?}");
            (item.message.clone(), item.range)
        })
        .collect()
}

/// The text of the hover at the first byte of `pattern`, written in `text` within its quotes; a
/// hover that lists the pattern's matches must cover the pattern.
pub(super) async fn listed(
    server: &StLanguageServer,
    uri: &Url,
    text: &str,
    pattern: &str,
) -> Option<String> {
    let quoted = format!("\"{pattern}\"");
    let hover = hover(server, uri.clone(), position(text, &quoted, pattern)).await?;
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    if markup.value.starts_with("**Matches") {
        assert_eq!(
            hover.range,
            Some(range(text, &quoted, pattern)),
            "{pattern}"
        );
    }
    Some(markup.value)
}

/// Each pattern that matches none of the names that its server can publish is underlined as a
/// warning with the message of specification 25 §12.6, and the letter case hint where a name
/// matches it when case is ignored: `main.speed` for `Main.Speed`; `Main.Tank`, a structure, and
/// `Main.P101`, an instance, which the OPC UA server does not publish; `global.TempA`, which the
/// ADS server publishes as `Plant.global.TempA`; and of `writable`, `Plant.global.Utility.Pressur`
/// and `Plant.global.utility.pressure`, which no global that `expose` publishes is called. `Main.*`,
/// `Plant.global.*`, `Utility.Pressure`, which matches the global by its own name, and
/// `Plant.global.TempA` match. Catches a pattern left without its underline, a structure or an
/// instance counted as published, a namespace left out of the ADS server's names, and a hint
/// missing or given where case is not the difference.
#[tokio::test]
async fn a_pattern_that_matches_no_name_that_its_server_can_publish_is_underlined() {
    let (server, runtime) = project(&SOURCES, RUNTIME_TOML).await;
    let underlined = pattern_underlines(&pulled(&server, runtime).await);
    let at = |pattern: &str| range(RUNTIME_TOML, &format!("\"{pattern}\""), pattern);
    let opcua = |pattern: &str, hint: &str| {
        (
            format!(
                "No variable that the OPC UA server can publish matches `{pattern}`: the server \
                 publishes nothing for it.{hint}"
            ),
            at(pattern),
        )
    };
    let writable = |pattern: &str, hint: &str| {
        (
            format!(
                "No global that `expose` publishes matches `{pattern}`: it makes nothing \
                 writable.{hint}"
            ),
            at(pattern),
        )
    };
    assert_eq!(
        underlined,
        vec![
            opcua(
                "main.speed",
                " Letter case counts: `Main.Speed` differs from it only in case."
            ),
            opcua("Main.Tank", ""),
            opcua("Main.P101", ""),
            (
                "No global that the ADS server can publish matches `global.TempA`: the server \
                 publishes nothing for it."
                    .to_owned(),
                at("global.TempA"),
            ),
            writable("Plant.global.Utility.Pressur", ""),
            writable(
                "Plant.global.utility.pressure",
                " Letter case counts: `Plant.global.Utility.Pressure` differs from it only in case."
            ),
        ]
    );
}

/// Hovering a pattern says how many names it matches of how many its server can publish, then
/// those names in the order of their names, the ADS server's as it publishes them, and of
/// `writable` of the globals that `expose` publishes; a pattern that matches none says so. Catches
/// names listed unsorted or by their own names where the ADS server publishes them otherwise, and a
/// count of every variable rather than of those that the server can publish.
#[tokio::test]
async fn hovering_a_pattern_lists_the_names_that_it_matches() {
    let (server, runtime) = project(&SOURCES, RUNTIME_TOML).await;
    let shown = |pattern: &'static str| listed(&server, &runtime, RUNTIME_TOML, pattern);
    assert_eq!(
        shown("Main.*").await.as_deref(),
        Some(
            "**Matches 3 of the 6 variables that the OPC UA server can publish**\n\n\
             - `Main.Limit`\n- `Main.Mode`\n- `Main.Speed`"
        )
    );
    assert_eq!(
        shown("main.speed").await.as_deref(),
        Some("**Matches 0 of the 6 variables that the OPC UA server can publish**")
    );
    assert_eq!(
        shown("Plant.global.*").await.as_deref(),
        Some(
            "**Matches 2 of the 2 globals that the ADS server can publish**\n\n\
             - `Plant.global.TempA`\n- `Plant.global.Utility.Pressure`"
        )
    );
    assert_eq!(
        shown("Utility.Pressure").await.as_deref(),
        Some(
            "**Matches 1 of the 2 globals that the ADS server can publish**\n\n\
             - `Plant.global.Utility.Pressure`"
        )
    );
    assert_eq!(
        shown("Plant.global.TempA").await.as_deref(),
        Some(
            "**Matches 1 of the 2 globals that `expose` publishes**\n\n\
             - `Plant.global.TempA`"
        )
    );
}

/// A pattern whose matches are not told is neither listed nor underlined: `Main.[` and `global.[`,
/// which are no glob patterns and which the runtime refuses, the empty text, `%IX0.*`, which only
/// a directly represented variable's name holds, and `global.Nothing` of `writable`, while a
/// pattern of `expose` is no glob pattern. Catches an underline or a list for a text that the
/// runtime refuses, for a directly represented variable, which the editor does not list, and for a
/// `writable` pattern read against an `expose` that the runtime refuses.
#[tokio::test]
async fn a_pattern_whose_matches_are_not_told_is_neither_listed_nor_underlined() {
    let (server, runtime) = project(&SOURCES, UNTOLD_TOML).await;
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        Vec::new()
    );
    for pattern in ["Main.[", "%IX0.*", "global.[", "global.Nothing"] {
        let shown = listed(&server, &runtime, UNTOLD_TOML, pattern).await;
        assert!(
            shown
                .as_deref()
                .is_none_or(|text| !text.starts_with("**Matches")),
            "{pattern}: {shown:?}"
        );
    }
}

/// A pattern of `writable` matches only the globals that the patterns of `expose` publish: with
/// `expose` publishing `Plant.global.TempA` alone, `Utility.Pressure`, a global that the server
/// could publish, matches none of them, as the runtime's refusal of the file says too, since no
/// pattern of `expose` covers it (specification 11). Catches a `writable` pattern counted against
/// every global that the server can publish, and one global counted in the plural.
#[tokio::test]
async fn a_writable_pattern_matches_only_the_globals_that_expose_publishes() {
    let text = "[runtime.ads_server]\nsymbol_namespace = \"Plant\"\n\
                expose = [\"Plant.global.Temp*\"]\nwritable = [\"Utility.Pressure\"]\n";
    let (server, runtime) = project(&SOURCES, text).await;
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        vec![(
            "No global that `expose` publishes matches `Utility.Pressure`: it makes nothing \
             writable."
                .to_owned(),
            range(text, "\"Utility.Pressure\"", "Utility.Pressure"),
        )]
    );
    assert_eq!(
        listed(&server, &runtime, text, "Utility.Pressure")
            .await
            .as_deref(),
        Some("**Matches 0 of the 1 global that `expose` publishes**")
    );
}

/// The patterns of `expose` written with an escape and as a multi-line string, which the runtime
/// reads as `global.TempA` and `global.Utility.Pressure`, and a pattern of `writable`.
const ESCAPED_TOML: &str = "\
[runtime.ads_server]
expose = [\"global.\\u0054empA\", \"\"\"global.Utility.Pressure\"\"\"]
writable = [\"global.TempA\"]
";

/// A pattern of `expose` that the file writes with an escape or as a multi-line string publishes
/// its globals to `writable` as the runtime reads it: `"global.\u0054empA"` is `global.TempA`, so
/// `writable`'s `global.TempA` matches one of the 2 globals that `expose` publishes and is not
/// underlined. The patterns of `expose` are neither listed nor underlined themselves, since their
/// bytes are not their text. Catches `writable` read against only the patterns of `expose` written
/// plain, which underlined a pattern that the runtime takes, and a pattern placed at bytes that are
/// not its text.
#[tokio::test]
async fn a_pattern_of_expose_written_with_an_escape_publishes_to_writable() {
    let (server, runtime) = project(&SOURCES, ESCAPED_TOML).await;
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        Vec::new()
    );
    assert_eq!(
        listed(&server, &runtime, ESCAPED_TOML, "global.TempA")
            .await
            .as_deref(),
        Some("**Matches 1 of the 2 globals that `expose` publishes**\n\n- `global.TempA`")
    );
    for (quoted, pattern) in [
        ("\"global.\\u0054empA\"", "global.\\u0054empA"),
        (
            "\"\"\"global.Utility.Pressure\"\"\"",
            "global.Utility.Pressure",
        ),
    ] {
        let shown = hover(
            &server,
            runtime.clone(),
            position(ESCAPED_TOML, quoted, pattern),
        )
        .await
        .map(|hover| hover.contents);
        assert!(
            !matches!(&shown, Some(HoverContents::Markup(markup)) if markup.value.starts_with("**Matches")),
            "{pattern}: {shown:?}"
        );
    }
}

/// The underlines of patterns of the next diagnostics published for `uri`.
async fn next_published(
    published: &mut UnboundedReceiver<PublishDiagnosticsParams>,
    uri: &Url,
) -> Vec<(String, Range)> {
    loop {
        let params = tokio::time::timeout(Duration::from_secs(10), published.recv())
            .await
            .expect("the server publishes within 10 s")
            .expect("the client's socket stays open");
        if params.uri == *uri {
            return pattern_underlines(&params.diagnostics);
        }
    }
}

/// To a client that does not pull diagnostics, a pattern's underline goes when a source, as it is
/// typed, declares a variable that the pattern matches, and comes back when the declaration goes.
/// Catches an underline that rests on the saved files, and a document that holds patterns but names
/// no variable left out of the documents published again after a change of the program.
#[tokio::test(flavor = "current_thread")]
async fn the_underline_of_a_pattern_follows_the_programs_sources() {
    let (client, mut service, socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let mut published = gathered(socket);
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    let text = "[runtime.opcua]\nexpose = [\"Main.Flow\"]\n";
    let uri_of = open_project(&server, &SOURCES, &[("runtime.toml", text)]).await;
    let runtime = uri_of("runtime.toml");
    let flow = vec![(
        "No variable that the OPC UA server can publish matches `Main.Flow`: the server publishes \
         nothing for it."
            .to_owned(),
        range(text, "\"Main.Flow\"", "Main.Flow"),
    )];
    assert_eq!(next_published(&mut published, &runtime).await, flow);

    // `MAIN`'s line 2 is the first line after `VAR`.
    assert!(MAIN.starts_with("PROGRAM MainProgram\nVAR\n"));
    let start = Position::new(2, 0);
    let main = uri_of("src/Main.st");
    let declared = "    Flow : REAL;\n";
    server
        .did_change(source_changed(main.clone(), 2, start, start, declared))
        .await;
    assert_eq!(next_published(&mut published, &runtime).await, vec![]);
    let end = Position::new(3, 0);
    server
        .did_change(source_changed(main, 3, start, end, ""))
        .await;
    assert_eq!(next_published(&mut published, &runtime).await, flow);
}

/// The program of `MANY`: 23 globals, `G01` to `G23`.
const MANY: &str = "\
VAR_GLOBAL
    G01 : INT; G02 : INT; G03 : INT; G04 : INT; G05 : INT; G06 : INT; G07 : INT; G08 : INT;
    G09 : INT; G10 : INT; G11 : INT; G12 : INT; G13 : INT; G14 : INT; G15 : INT; G16 : INT;
    G17 : INT; G18 : INT; G19 : INT; G20 : INT; G21 : INT; G22 : INT; G23 : INT;
END_VAR
";

/// A hover lists at most 20 names and then says how many more the pattern matches: `G*` matches
/// the 23 globals, of which it lists `G01` to `G20`. Catches a hover that lists every name of a
/// large program, or that leaves the rest uncounted.
#[tokio::test]
async fn a_hover_lists_at_most_twenty_names() {
    let text = "[runtime.opcua]\nexpose = [\"G*\"]\n";
    let (server, runtime) = project(&[("src/Many.st", MANY)], text).await;
    let names: Vec<String> = (1..=20).map(|number| format!("- `G{number:02}`")).collect();
    assert_eq!(
        listed(&server, &runtime, text, "G*").await,
        Some(format!(
            "**Matches 23 of the 23 variables that the OPC UA server can publish**\n\n{}\n\n\
             And 3 more.",
            names.join("\n")
        ))
    );
}

/// A program being written whose types hold themselves: a structure with a member of its own type
/// and two aliases of each other.
const LOOPED: &str = "\
TYPE
    Node : STRUCT Next : Node; END_STRUCT;
    First : Second;
    Second : First;
END_TYPE

VAR_GLOBAL
    Head : Node;
    Odd : First;
    Level : INT;
END_VAR
";

/// Hovering a pattern answers in a program whose types hold themselves, and lists the variables
/// that a server can publish: `*` matches `Level`, the only one, as neither `Head` nor `Odd` holds a
/// value. Catches a hover that follows such a type without end, which overflows the language
/// server's stack and ends its process.
#[tokio::test]
async fn a_pattern_is_listed_in_a_program_whose_types_hold_themselves() {
    let text = "[runtime.opcua]\nexpose = [\"*\"]\n";
    let (server, runtime) = project(&[("src/Looped.st", LOOPED)], text).await;
    assert_eq!(
        listed(&server, &runtime, text, "*").await,
        Some(
            "**Matches 1 of the 1 variable that the OPC UA server can publish**\n\n- `Level`"
                .to_owned()
        )
    );
}

/// A program whose globals the ADS server publishes by their declared types, each worked out by
/// hand from specification 11: `Note`, a `STRING[255]`, and `Count`, an `INT`; not `Log`, a
/// `STRING[5000]` of more characters than the server's default limit of 4,096, nor `Rows`, an
/// array of arrays.
const DECLARED: &str = "\
VAR_GLOBAL
    Note : STRING[255];
    Log : STRING[5000];
    Rows : ARRAY[1..2] OF ARRAY[1..3] OF INT;
    Count : INT;
END_VAR
";

/// Hovering a pattern of the ADS server's `expose` lists the globals that the server publishes by
/// their declared types, as the runtime does (specification 11, "ADS server runtime publication
/// and lifecycle"): `global.*` matches `global.Count` and `global.Note` of 2. Catches the globals
/// listed by the values that they start with, by which every `STRING`, empty as it starts, and
/// the array of arrays were listed, 4 of 4.
#[tokio::test]
async fn the_ads_server_lists_the_globals_that_their_declared_types_publish() {
    let text = "[runtime.ads_server]\nexpose = [\"global.*\"]\n";
    let (server, runtime) = project(&[("src/Declared.st", DECLARED)], text).await;
    assert_eq!(
        listed(&server, &runtime, text, "global.*").await.as_deref(),
        Some(
            "**Matches 2 of the 2 globals that the ADS server can publish**\n\n\
             - `global.Count`\n- `global.Note`"
        )
    );
}

/// The ADS server publishes no `STRING` declared longer than the file's `max_string_bytes`
/// (specification 11, "ADS server runtime publication and lifecycle"), and a pattern's matches
/// follow that limit (specification 25 §12.6). In the program of [`DECLARED`], with
/// `max_string_bytes = 8192`, `Log`, a `STRING[5000]`, is published: `global.*` matches
/// `global.Count`, `global.Log` and `global.Note` of 3, and `global.Log` is not underlined. With
/// `max_string_bytes = 200`, `Note`, a `STRING[255]`, is not: `global.*` matches `global.Count` of
/// 1, and `global.Note` is underlined. With `max_string_bytes = 0`, which the runtime refuses, no
/// pattern is listed or underlined. Catches the server's default limit of 4,096 read whatever the
/// file sets, by which `global.Log` was underlined under 8,192 and `global.Note` listed under 200
/// (checklist G658, from the review of #1231).
#[tokio::test]
async fn the_ads_servers_matches_follow_the_files_string_limit() {
    let wider = "[runtime.ads_server]\nmax_string_bytes = 8192\n\
                 expose = [\"global.*\", \"global.Log\"]\n";
    let (server, runtime) = project(&[("src/Declared.st", DECLARED)], wider).await;
    assert_eq!(
        listed(&server, &runtime, wider, "global.*")
            .await
            .as_deref(),
        Some(
            "**Matches 3 of the 3 globals that the ADS server can publish**\n\n\
             - `global.Count`\n- `global.Log`\n- `global.Note`"
        )
    );
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        Vec::new()
    );

    let narrower = "[runtime.ads_server]\nmax_string_bytes = 200\n\
                    expose = [\"global.*\", \"global.Note\"]\n";
    let (server, runtime) = project(&[("src/Declared.st", DECLARED)], narrower).await;
    assert_eq!(
        listed(&server, &runtime, narrower, "global.*")
            .await
            .as_deref(),
        Some(
            "**Matches 1 of the 1 global that the ADS server can publish**\n\n\
             - `global.Count`"
        )
    );
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        vec![(
            "No global that the ADS server can publish matches `global.Note`: the server \
             publishes nothing for it."
                .to_owned(),
            range(narrower, "\"global.Note\"", "global.Note"),
        )]
    );

    let refused = "[runtime.ads_server]\nmax_string_bytes = 0\nexpose = [\"global.Nothing\"]\n";
    let (server, runtime) = project(&[("src/Declared.st", DECLARED)], refused).await;
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        Vec::new()
    );
    let shown = listed(&server, &runtime, refused, "global.Nothing").await;
    assert!(
        shown
            .as_deref()
            .is_none_or(|text| !text.starts_with("**Matches")),
        "{shown:?}"
    );
}
