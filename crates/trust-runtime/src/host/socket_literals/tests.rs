//! Specification 49 §8 item 5: the warning for a socket block's literal address that `runtime.toml`
//! does not allow. Every expected value is worked out by hand from the specification's rules and
//! §3's lists; each test names the wrong behaviour it catches.

use std::sync::Arc;

use text_size::TextSize;
use trust_hir::db::SemanticDatabase;
use trust_hir::project::{Project, SourceKey};
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry};
use trust_syntax::parser;

use super::*;

/// The inputs of `libraries/comm/src/comm.st` that the check reads, in the library's namespace.
const COMM: &str = "NAMESPACE Comm
FUNCTION_BLOCK TcpClient
VAR_INPUT
    Enable : BOOL;
    Host : STRING[80];
    Port : UINT;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK TcpServer
VAR_INPUT
    Enable : BOOL;
    LocalHost : STRING[80];
    Port : UINT;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// The same blocks with a value in the declaration of each input that the check reads.
const COMM_WITH_VALUES: &str = "NAMESPACE Comm
FUNCTION_BLOCK TcpClient
VAR_INPUT
    Enable : BOOL;
    Host : STRING[80] := '10.0.0.7';
    Port : UINT := 4001;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK TcpServer
VAR_INPUT
    Enable : BOOL;
    LocalHost : STRING[80] := '192.168.10.6';
    Port : UINT := 2010;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// The `runtime.toml` of a project whose resource runs a cycle every 10 ms, with the sections every
/// project must have at their defaults.
const RUNTIME_TOML: &str = "[bundle]
version = 1

[resource]
name = \"Probe\"
cycle_interval_ms = 10

[runtime.control]
endpoint = \"unix:///tmp/trust-socket-literals.sock\"
mode = \"production\"
debug_enabled = false

[runtime.log]
level = \"info\"

[runtime.retain]
mode = \"none\"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 1000
action = \"halt\"

[runtime.fault]
policy = \"halt\"
";

/// Two clients, the first the first statement after `THEN`, with a comment before its call. As a
/// node, that call begins with the line break, the indentation and the comment after `THEN`: the
/// parser gives a node the trivia before its first token when no node closes between them.
const MAIN: &str = "PROGRAM Main
VAR
    scale : Comm.TcpClient;
    spare : Comm.TcpClient;
    ready : BOOL := TRUE;
END_VAR
    IF ready THEN
        (* the scale *) scale(Enable := TRUE, Host := '10.0.0.7', Port := 4001);
    END_IF;
    spare(Enable := TRUE, Host := '10.0.0.5', Port := 4001);
END_PROGRAM
";

/// The lists with the entries of `connect` and `listen`, as `runtime.toml` writes them: a port
/// alone in `listen` allows it on every interface.
fn lists(connect: &[&str], listen: &[&str]) -> SocketAllowList {
    let connect: Vec<ConnectEntry> = connect
        .iter()
        .map(|entry| entry.parse().expect("a connect entry"))
        .collect();
    let listen: Vec<ListenEntry> = listen
        .iter()
        .map(|entry| match entry.parse::<i64>() {
            Ok(port) => ListenEntry::every_interface(port).expect("a port"),
            Err(_) => entry.parse().expect("a listen entry"),
        })
        .collect();
    SocketAllowList::new(connect, listen)
}

/// One file of a project, analyzed with the others.
struct Parsed {
    name: &'static str,
    id: FileId,
    root: SyntaxNode,
    analysis: Arc<FileAnalysis>,
}

/// `sources`, each a file's name and text, analyzed together as one project.
fn analyze(sources: &[(&'static str, &str)]) -> Vec<Parsed> {
    let mut project = Project::new();
    let ids: Vec<FileId> = sources
        .iter()
        .map(|(name, text)| {
            project.set_source_text(SourceKey::from_virtual(*name), (*text).to_string())
        })
        .collect();
    sources
        .iter()
        .copied()
        .zip(ids)
        .map(|((name, text), id)| Parsed {
            name,
            id,
            root: parser::parse(text).syntax(),
            analysis: project.database().analyze(id),
        })
        .collect()
}

/// The warnings that `allow` gives for the files of `sources`, `read_only` among them being only
/// read for their declarations.
fn warnings_reading(
    allow: &SocketAllowList,
    sources: &[(&'static str, &str)],
    read_only: &[&str],
) -> Vec<SocketWarning> {
    let parsed = analyze(sources);
    let files: Vec<SocketFile<'_>> = parsed
        .iter()
        .map(|file| SocketFile {
            name: file.name,
            id: file.id,
            root: &file.root,
            analysis: (!read_only.contains(&file.name)).then_some(file.analysis.as_ref()),
        })
        .collect();
    warnings(allow, &files)
}

/// The warnings that `allow` gives for the files of `sources`.
fn warnings_of(allow: &SocketAllowList, sources: &[(&'static str, &str)]) -> Vec<SocketWarning> {
    warnings_reading(allow, sources, &[])
}

/// The file of each warning and its message, which the tests that do not look at the ranges
/// compare.
fn sentences(found: &[SocketWarning]) -> Vec<(&str, &str)> {
    found
        .iter()
        .map(|warning| (warning.file.as_str(), warning.message.as_str()))
        .collect()
}

/// The range of `part` in `text`.
fn range_of(text: &str, part: &str) -> TextRange {
    let start = text.find(part).expect("the part is in the text");
    TextRange::at(
        TextSize::try_from(start).expect("a small text"),
        TextSize::of(part),
    )
}

/// The expression `text`, as the right side of an assignment in a program.
fn expression(text: &str) -> SyntaxNode {
    let source = format!("PROGRAM P\nVAR\n    x : INT;\nEND_VAR\n    x := {text};\nEND_PROGRAM\n");
    parser::parse(&source)
        .syntax()
        .descendants()
        .find(|node| node.kind() == K::AssignStmt)
        .expect("an assignment")
        .children()
        .nth(1)
        .expect("its value")
}

/// A new folder for a project, which the test removes.
fn project_folder(name: &str) -> std::path::PathBuf {
    let folder = trust_test_support::unique_temp_path(name);
    std::fs::create_dir_all(&folder).expect("create the project folder");
    folder
}

/// §8 item 5: a project without `runtime.toml` gets no lists to check against, and one whose
/// `runtime.toml` has no `[runtime.sockets]` gets the empty lists, which allow nothing (§3 item 4),
/// so that its calls are warned of. A file the runtime refuses gives no lists either: it has its
/// own error. Catches a project without the file checked against empty lists, a missing section
/// read as no restriction, and a refused file read as an empty one.
#[test]
fn a_project_without_runtime_toml_gets_no_warning_and_one_without_the_section_allows_nothing() {
    let folder = project_folder("socket-literals-allow-list");
    let toml = folder.join("runtime.toml");
    assert_eq!(allow_list(&folder), None);

    std::fs::write(&toml, RUNTIME_TOML).expect("write runtime.toml");
    let empty = allow_list(&folder).expect("a runtime.toml without the section");
    assert_eq!(empty, SocketAllowList::default());
    // Both clients of `MAIN` are refused: the lists allow nothing.
    let found = warnings_of(&empty, &[("comm.st", COMM), ("main.st", MAIN)]);
    assert_eq!(found.len(), 2, "{found:?}");

    let section = "\n[runtime.sockets]\nconnect = [\"10.0.0.5:4001\"]\nlisten = [2000]\n";
    std::fs::write(&toml, format!("{RUNTIME_TOML}{section}")).expect("write runtime.toml");
    assert_eq!(
        allow_list(&folder),
        Some(lists(&["10.0.0.5:4001"], &["2000"]))
    );

    // `10.0.0.7` has no port: no entry of `connect` can be that.
    let refused = "\n[runtime.sockets]\nconnect = [\"10.0.0.7\"]\n";
    std::fs::write(&toml, format!("{RUNTIME_TOML}{refused}")).expect("write runtime.toml");
    assert_eq!(allow_list(&folder), None);
    std::fs::remove_dir_all(&folder).expect("remove the project folder");
}

/// §8 item 5: a call of a client whose `Host` and `Port` are literals that no entry of `connect`
/// allows is warned of at the call, with the cause that `ctl diagnose` gives (item 4); the call
/// that the list allows is not. The range is the call from its first token to its last, without the
/// line break and the comment after `THEN` that the call's node begins with. Catches a warning for
/// an allowed address, one that is not at its call, a range that starts in the trivia before the
/// call, on the line of `THEN`, and another sentence than the diagnosis's.
#[test]
fn a_client_whose_literal_address_the_list_does_not_allow_is_warned_at_its_call() {
    let allow = lists(&["10.0.0.5:4001"], &[]);
    let found = warnings_of(&allow, &[("comm.st", COMM), ("main.st", MAIN)]);
    assert_eq!(
        found,
        vec![SocketWarning {
            file: "main.st".to_string(),
            range: range_of(
                MAIN,
                "scale(Enable := TRUE, Host := '10.0.0.7', Port := 4001)"
            ),
            message: "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \
                      \"10.0.0.7:4001\" to it."
                .to_string(),
        }]
    );
}

/// §8 item 5: a block that extends `Comm.TcpClient` or `Comm.TcpServer`, at any depth, is checked
/// as the block it extends; a block with the same inputs that extends neither is not. Catches a
/// check that finds only the two blocks themselves, and one that takes any block with a `Host` and
/// a `Port` for a socket.
#[test]
fn a_block_that_extends_tcp_client_is_checked_as_one() {
    const LINKS: &str = "FUNCTION_BLOCK ScaleLink EXTENDS Comm.TcpClient
END_FUNCTION_BLOCK

FUNCTION_BLOCK DeepLink EXTENDS ScaleLink
END_FUNCTION_BLOCK

FUNCTION_BLOCK Listener EXTENDS Comm.TcpServer
END_FUNCTION_BLOCK

FUNCTION_BLOCK Lookalike
VAR_INPUT
    Host : STRING[80];
    Port : UINT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    link : ScaleLink;
    deep : DeepLink;
    listener : Listener;
    other : Lookalike;
END_VAR
    link(Enable := TRUE, Host := '10.0.0.7', Port := 4001);
    deep(Enable := TRUE, Host := '10.0.0.8', Port := 4002);
    listener(Enable := TRUE, Port := 2010);
    other(Host := '10.0.0.9', Port := 4003);
END_PROGRAM
";
    // The lists allow nothing, so each socket block's call is refused.
    let found = warnings_of(
        &SocketAllowList::default(),
        &[("comm.st", COMM), ("links.st", LINKS)],
    );
    assert_eq!(
        sentences(&found),
        vec![
            (
                "links.st",
                "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" \
                 to it."
            ),
            (
                "links.st",
                "[runtime.sockets] connect does not allow 10.0.0.8:4002; add \"10.0.0.8:4002\" \
                 to it."
            ),
            (
                "links.st",
                "[runtime.sockets] listen does not allow port 2010; add 2010 to it."
            ),
        ]
    );
}

/// §8 item 5: for an input the call does not give, the instance's initial value counts: in the
/// declaration of the program's own variable, and in a global list of another file. A call that
/// gives only `Port` takes the instance's `Host`. Catches an input left out read as the declared
/// `''` or `0`, an instance read only in the file of the call, and an initial value that is looked
/// for in the wrong variable.
#[test]
fn an_input_the_call_does_not_give_comes_from_the_instances_initial_value() {
    const MAIN: &str = "PROGRAM Main
VAR
    near : Comm.TcpClient := (Host := '10.0.0.7', Port := 4001);
    half : Comm.TcpClient := (Host := '10.0.0.8');
END_VAR
    near(Enable := TRUE);
    half(Enable := TRUE, Port := 4002);
    far(Enable := TRUE);
END_PROGRAM
";
    const GLOBALS: &str = "VAR_GLOBAL
    far : Comm.TcpClient := (Host := '10.0.0.9', Port := 4003);
END_VAR
";
    let found = warnings_of(
        &SocketAllowList::default(),
        &[
            ("comm.st", COMM),
            ("globals.st", GLOBALS),
            ("main.st", MAIN),
        ],
    );
    assert_eq!(
        sentences(&found),
        vec![
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" \
                 to it."
            ),
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.8:4002; add \"10.0.0.8:4002\" \
                 to it."
            ),
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.9:4003; add \"10.0.0.9:4003\" \
                 to it."
            ),
        ]
    );
}

/// §8 item 5: an input that the block's declaration gives a value is read there, when neither the
/// call nor the instance gives it. Catches an input left out read as `''` or `0` whatever its
/// declaration says.
#[test]
fn a_block_whose_declaration_gives_an_input_a_value_is_read_there() {
    const MAIN: &str = "PROGRAM Main
VAR
    client : Comm.TcpClient;
    server : Comm.TcpServer;
END_VAR
    client(Enable := TRUE);
    server(Enable := TRUE);
END_PROGRAM
";
    let found = warnings_of(
        &SocketAllowList::default(),
        &[("comm.st", COMM_WITH_VALUES), ("main.st", MAIN)],
    );
    assert_eq!(
        sentences(&found),
        vec![
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" \
                 to it."
            ),
            (
                "main.st",
                "[runtime.sockets] listen does not allow 192.168.10.6:2010; add \
                 \"192.168.10.6:2010\" to it."
            ),
        ]
    );
}

/// §8 item 5: an input that the call gives counts over the instance's initial value. The first
/// client's initial `Host` is not allowed but its call gives an allowed one, so it is not warned
/// of; the second client's initial `Host` is allowed but its call gives one that is not, so it is.
/// Catches the initial value taking the place of the call's input, in either direction.
#[test]
fn a_call_input_counts_over_the_initial_value() {
    const MAIN: &str = "PROGRAM Main
VAR
    moved : Comm.TcpClient := (Host := '10.0.0.7', Port := 4001);
    kept : Comm.TcpClient := (Host := '10.0.0.5', Port := 4001);
END_VAR
    moved(Enable := TRUE, Host := '10.0.0.5');
    kept(Enable := TRUE, Host := '10.0.0.6');
END_PROGRAM
";
    let allow = lists(&["10.0.0.5:4001"], &[]);
    let found = warnings_of(&allow, &[("comm.st", COMM), ("main.st", MAIN)]);
    assert_eq!(
        sentences(&found),
        vec![(
            "main.st",
            "[runtime.sockets] connect does not allow 10.0.0.6:4001; add \"10.0.0.6:4001\" to it."
        )]
    );
    assert_eq!(
        found[0].range,
        range_of(MAIN, "kept(Enable := TRUE, Host := '10.0.0.6')")
    );
}

/// §8 item 5 and IEC 61131-3 Ed.3 §6.3.3 (Tables 6 and 7): a STRING literal is read with its `$`
/// escapes decoded and its type's name (`STRING#`) taken off; an integer literal is read decimal,
/// based (`2#`, `8#`, `16#`) and with its underscores, typed (`UINT#`) or not. Any other
/// expression, a name, a sum, a wide string, a real, a negative or a parenthesized number is
/// computed there and is read as none. Catches an escape left in the text, a based number read as
/// decimal, and a computed expression read as a literal.
#[test]
fn string_and_integer_literals_are_read_as_written() {
    let text = |literal: &str| string_literal(&expression(literal));
    assert_eq!(text("'10.0.0.5'").as_deref(), Some("10.0.0.5"));
    assert_eq!(text("''").as_deref(), Some(""));
    assert_eq!(text("'a$$b'").as_deref(), Some("a$b"));
    assert_eq!(text("'it$'s'").as_deref(), Some("it's"));
    // The trailing spelling `$'''` denotes one apostrophe, as the compiled program reads it.
    assert_eq!(text("'$'''").as_deref(), Some("'"));
    assert_eq!(text("'$L$l$N$n'").as_deref(), Some("\n\n\n\n"));
    assert_eq!(text("'$P$p'").as_deref(), Some("\u{c}\u{c}"));
    assert_eq!(text("'$R$r$T$t'").as_deref(), Some("\r\r\t\t"));
    // 41 hexadecimal is 65, which is `A`; 6a is 106, `j`.
    assert_eq!(text("'$41$6a'").as_deref(), Some("Aj"));
    assert_eq!(text("STRING#'OK'").as_deref(), Some("OK"));
    for computed in ["host", "'a' + 'b'", "\"wide\"", "('a')", "4001"] {
        assert_eq!(text(computed), None, "{computed}");
    }

    let number = |literal: &str| integer_literal(&expression(literal));
    assert_eq!(number("0"), Some(0));
    assert_eq!(number("4001"), Some(4001));
    assert_eq!(number("1_000"), Some(1000));
    // 1111 1010 is 128 + 64 + 32 + 16 + 8 + 2.
    assert_eq!(number("2#1111_1010"), Some(250));
    assert_eq!(number("8#17"), Some(15));
    // 0FA1 is 15 * 256 + 10 * 16 + 1.
    assert_eq!(number("16#0F_A1"), Some(4001));
    assert_eq!(number("UINT#4001"), Some(4001));
    assert_eq!(number("UINT#16#FFFF"), Some(65535));
    assert_eq!(number("16#10000"), Some(65536));
    for computed in ["port", "4001.0", "-1", "(4001)", "'4001'", "T#5s"] {
        assert_eq!(number(computed), None, "{computed}");
    }
}

/// §8 item 5: an address that the list allows, a name that only resolving could judge (an address
/// entry names its port) or that a name entry allows in any case of its letters, and an address the
/// program computes, are not warned of; the host is trimmed as the runtime trims it. The variables
/// hold addresses that the list does not allow, so that a check that read their values would warn.
/// The last call is refused: the others are silent because of the rules, not because nothing is
/// checked. Catches a warning for an allowed address, for a name that resolving could allow, for a
/// name entry in another case, and for a variable, a constant or a call that computes the address.
#[test]
fn an_allowed_address_a_name_an_address_entry_might_allow_and_a_computed_address_get_no_warning() {
    const MAIN: &str = "PROGRAM Main
VAR CONSTANT
    SCALE : STRING[80] := '10.0.0.7';
END_VAR
VAR
    allowed : Comm.TcpClient;
    typed : Comm.TcpClient;
    named : Comm.TcpClient;
    by_name : Comm.TcpClient;
    computed : Comm.TcpClient;
    refused : Comm.TcpClient;
    host : STRING[80] := '10.0.0.7';
    port : UINT := 4001;
END_VAR
    allowed(Enable := TRUE, Host := '10.0.0.5', Port := 4001);
    typed(Enable := TRUE, Host := STRING#' 10.0.0.5 ', Port := UINT#16#FA1);
    named(Enable := TRUE, Host := 'scale.plant.local', Port := 4001);
    by_name(Enable := TRUE, Host := 'PLC7.Plant.Local', Port := 48898);
    computed(Enable := TRUE, Host := host, Port := port);
    computed(Enable := TRUE, Host := SCALE, Port := 4001);
    computed(Enable := TRUE, Host := CONCAT('10.0.0.', '7'), Port := 4001);
    computed(Enable := TRUE, Host := '10.0.0.5', Port := port);
    refused(Enable := TRUE, Host := '10.0.0.7', Port := 4001);
END_PROGRAM
";
    let allow = lists(&["10.0.0.5:4001", "plc7.plant.local:48898"], &[]);
    let found = warnings_of(&allow, &[("comm.st", COMM), ("main.st", MAIN)]);
    assert_eq!(
        sentences(&found),
        vec![(
            "main.st",
            "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" to it."
        )]
    );
    assert_eq!(
        found[0].range,
        range_of(
            MAIN,
            "refused(Enable := TRUE, Host := '10.0.0.7', Port := 4001)"
        )
    );
}

/// §8 item 5: a client is checked when its `Host` and `Port` are both written, since the declared
/// `''` and `0` are no address; an empty or blank `Host` is none either, and a `Port` outside 1 to
/// 65,535 is none. The lists allow nothing, so each call that is checked is warned of: only the
/// last. Catches a client checked with a host or a port that it does not write, an empty host or a
/// port 0 or 65,536 taken for an address.
#[test]
fn a_client_without_both_host_and_port_written_is_not_checked() {
    const MAIN: &str = "PROGRAM Main
VAR
    no_port : Comm.TcpClient;
    no_host : Comm.TcpClient;
    neither : Comm.TcpClient;
    empty_host : Comm.TcpClient;
    blank_host : Comm.TcpClient;
    port_zero : Comm.TcpClient;
    port_high : Comm.TcpClient;
    both : Comm.TcpClient;
END_VAR
    no_port(Enable := TRUE, Host := '10.0.0.7');
    no_host(Enable := TRUE, Port := 4001);
    neither(Enable := TRUE);
    empty_host(Enable := TRUE, Host := '', Port := 4001);
    blank_host(Enable := TRUE, Host := '   ', Port := 4001);
    port_zero(Enable := TRUE, Host := '10.0.0.7', Port := 0);
    port_high(Enable := TRUE, Host := '10.0.0.7', Port := 65536);
    both(Enable := TRUE, Host := '10.0.0.7', Port := 4001);
END_PROGRAM
";
    let found = warnings_of(
        &SocketAllowList::default(),
        &[("comm.st", COMM), ("main.st", MAIN)],
    );
    assert_eq!(
        sentences(&found),
        vec![(
            "main.st",
            "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" to it."
        )]
    );
}

/// §8 item 5 and §5: a server is checked when its `Port` is written; its `LocalHost` may be left
/// empty, which is every interface, and `listen = [2000]` allows port 2000 on every interface. The
/// refused port without `LocalHost` is warned of as a port, a refused address as an address. A
/// server without a `Port` is not checked. Catches a server skipped for its empty `LocalHost`, an
/// empty `LocalHost` taken for an address, and a server checked without a port.
#[test]
fn a_server_with_its_port_alone_is_checked_on_every_interface() {
    const MAIN: &str = "PROGRAM Main
VAR
    open : Comm.TcpServer;
    refused : Comm.TcpServer;
    bound : Comm.TcpServer;
    other : Comm.TcpServer;
    no_port : Comm.TcpServer;
END_VAR
    open(Enable := TRUE, Port := 2000);
    refused(Enable := TRUE, Port := 2010);
    bound(Enable := TRUE, LocalHost := '192.168.10.5', Port := 2000);
    other(Enable := TRUE, LocalHost := '192.168.10.6', Port := 2010);
    no_port(Enable := TRUE);
END_PROGRAM
";
    let allow = lists(&[], &["2000"]);
    let found = warnings_of(&allow, &[("comm.st", COMM), ("main.st", MAIN)]);
    assert_eq!(
        sentences(&found),
        vec![
            (
                "main.st",
                "[runtime.sockets] listen does not allow port 2010; add 2010 to it."
            ),
            (
                "main.st",
                "[runtime.sockets] listen does not allow 192.168.10.6:2010; add \
                 \"192.168.10.6:2010\" to it."
            ),
        ]
    );
}

/// §8 item 5: only a variable that holds its instance itself gives the inputs a call leaves out. An
/// instance that is a member of another block, a parameter or an array element may be given its
/// initial value by an enclosing instance, so such a call is not checked for an input it leaves
/// out; the call that gives both inputs is checked whatever its instance. Catches an initial value
/// of a member read as the instance's, which an enclosing instance may override, and an unreadable
/// instance that hides a call's own literals.
#[test]
fn an_instance_the_check_cannot_read_gets_no_warning_for_inputs_the_call_leaves_out() {
    const MAIN: &str = "FUNCTION_BLOCK Station
VAR
    link : Comm.TcpClient := (Host := '10.0.0.7', Port := 4001);
END_VAR
    link(Enable := TRUE);
END_FUNCTION_BLOCK

FUNCTION_BLOCK Relay
VAR_IN_OUT
    client : Comm.TcpClient;
END_VAR
    client(Enable := TRUE);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    row : ARRAY[0..1] OF Comm.TcpClient;
    own : Comm.TcpClient := (Host := '10.0.0.7', Port := 4001);
END_VAR
    row[0](Enable := TRUE, Host := '10.0.0.7');
    own(Enable := TRUE);
    row[1](Enable := TRUE, Host := '10.0.0.8', Port := 4002);
END_PROGRAM
";
    let found = warnings_of(
        &SocketAllowList::default(),
        &[("comm.st", COMM), ("main.st", MAIN)],
    );
    assert_eq!(
        sentences(&found),
        vec![
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" \
                 to it."
            ),
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.8:4002; add \"10.0.0.8:4002\" \
                 to it."
            ),
        ]
    );
}

/// §8 item 5 and specification 02 §3.5: a `VAR_CONFIG` entry gives the variable or the component
/// at its path its own initial value, over the declaration's, so an instance whose name an entry's
/// path holds, in any case of its letters, is checked only with the inputs its call gives. The
/// configuration gives `scale` the host `10.0.0.5`, which the program's declaration does not say;
/// `spare`, which no entry names, is read from its declaration. The lists allow nothing. Catches a
/// declaration read over the configuration's value, a name compared in its case, and an instance
/// that an entry names left unchecked where its call gives both inputs.
#[test]
fn an_instance_that_a_var_config_entry_names_is_checked_with_its_call_alone() {
    const MAIN: &str = "PROGRAM Main
VAR
    scale : Comm.TcpClient := (Host := '10.0.0.7', Port := 4001);
    spare : Comm.TcpClient := (Host := '10.0.0.7', Port := 4001);
END_VAR
    scale(Enable := TRUE);
    spare(Enable := TRUE);
    scale(Enable := TRUE, Host := '10.0.0.8', Port := 4002);
END_PROGRAM
";
    const PLANT: &str = "CONFIGURATION Plant
RESOURCE Cell ON PLC
    TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Station WITH Fast : Main;
END_RESOURCE
VAR_CONFIG
    Cell.Station.Scale.Host : STRING[80] := '10.0.0.5';
END_VAR
END_CONFIGURATION
";
    let found = warnings_of(
        &SocketAllowList::default(),
        &[("comm.st", COMM), ("main.st", MAIN), ("plant.st", PLANT)],
    );
    assert_eq!(
        sentences(&found),
        vec![
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" \
                 to it."
            ),
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.8:4002; add \"10.0.0.8:4002\" \
                 to it."
            ),
        ]
    );
    assert_eq!(found[0].range, range_of(MAIN, "spare(Enable := TRUE)"));
}

/// §8 item 5: a call with an argument that has no name binds its inputs by the block's order, which
/// the check does not follow, so it is not checked, although its instance's initial address is
/// refused too; the same instance called by name is. The lists allow nothing. Catches an argument
/// without a name taken for a literal of the input of its name, and one skipped while the inputs are
/// read from the instance, which would warn of `10.0.0.9:4003`, an address the call does not use.
#[test]
fn a_call_with_an_argument_without_a_name_is_not_checked() {
    const MAIN: &str = "PROGRAM Main
VAR
    scale : Comm.TcpClient := (Host := '10.0.0.9', Port := 4003);
END_VAR
    scale(TRUE, '10.0.0.7', 4001);
    scale(Enable := TRUE, Host := '10.0.0.7', Port := 4001);
END_PROGRAM
";
    let found = warnings_of(
        &SocketAllowList::default(),
        &[("comm.st", COMM), ("main.st", MAIN)],
    );
    assert_eq!(
        sentences(&found),
        vec![(
            "main.st",
            "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" to it."
        )]
    );
    assert_eq!(
        found[0].range,
        range_of(
            MAIN,
            "scale(Enable := TRUE, Host := '10.0.0.7', Port := 4001)"
        )
    );
}

/// The warnings are one per call, file by file in the order given, each file's in source order, and
/// a file given without its analysis is only read for the declarations the others' calls use: its
/// own calls are not checked, and the global instance it declares still gives the other file's
/// call its initial value. Catches a read-only file's calls warned of, and a declaration that is
/// not read from a file whose calls are not checked.
#[test]
fn a_file_that_is_only_read_is_not_checked_but_gives_its_declarations() {
    const MAIN: &str = "PROGRAM Main
    far(Enable := TRUE);
END_PROGRAM
";
    const GLOBALS: &str = "VAR_GLOBAL
    far : Comm.TcpClient := (Host := '10.0.0.9', Port := 4003);
END_VAR

PROGRAM Other
VAR
    near : Comm.TcpClient;
END_VAR
    near(Enable := TRUE, Host := '10.0.0.6', Port := 4004);
END_PROGRAM
";
    let sources = [
        ("comm.st", COMM),
        ("main.st", MAIN),
        ("globals.st", GLOBALS),
    ];
    let allow = SocketAllowList::default();
    assert_eq!(
        sentences(&warnings_of(&allow, &sources)),
        vec![
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.0.9:4003; add \"10.0.0.9:4003\" \
                 to it."
            ),
            (
                "globals.st",
                "[runtime.sockets] connect does not allow 10.0.0.6:4004; add \"10.0.0.6:4004\" \
                 to it."
            ),
        ]
    );
    assert_eq!(
        sentences(&warnings_reading(&allow, &sources, &["globals.st"])),
        vec![(
            "main.st",
            "[runtime.sockets] connect does not allow 10.0.0.9:4003; add \"10.0.0.9:4003\" to it."
        )]
    );
}

#[path = "udp_tests.rs"]
mod udp;
