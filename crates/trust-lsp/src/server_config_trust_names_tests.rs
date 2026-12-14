//! Specification 25 §12.6, the names of `trust.toml`: each text of a service's `writes`, which
//! names a variable that the service may write (specification 48 RU-63). Each goes to the
//! declaration of what it names and shows its hover, is underlined as an error where the build
//! refuses the project with it, and is renamed with what it names. Each expected place, message
//! and line is worked out by hand from `PROGRAM` and `TRUST` below, and the build's own check of the
//! same project refuses exactly the texts that are underlined.

use std::collections::BTreeMap;
use std::path::Path;

use tower_lsp::lsp_types::*;
use trust_runtime::harness::SourceFile;
use trust_runtime::native::rust_pous::{layout, write_generated};
use trust_runtime::native::{check_project, NativeError, Options, Target};
use trust_runtime::stdlib::conversions::ConversionProfile;

use super::super::StLanguageServer;
use super::rename::{renamed, with_lines};
use super::underline::{pulled, underlines, Underline};
use super::{declared, definition, hover, open_example, open_project, position, range};
use crate::test_support::test_client;

/// A program that the configuration runs as `Main`, with a variable of each kind of value that a
/// service's write gives as one value or cannot, a union, whose member a write gives, an
/// instance, a constant, a namespace's global, and an instance of a block with a property whose GET
/// returns its variable and whose SET only assigns it, which the compiled program keeps as an alias
/// that a write may reach (specification 44 §5.8).
const PROGRAM: &str = "\
TYPE
    Point : STRUCT
        x : REAL;
        y : REAL;
    END_STRUCT;
    Place : Point;
    Packet : UNION
        raw : DWORD;
        low : WORD;
    END_UNION;
    Mode : (Idle, Running);
    Percent : INT(0..100);
END_TYPE

NAMESPACE Utility
VAR_GLOBAL
    gain : REAL;
END_VAR
END_NAMESPACE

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

PROGRAM Line
VAR
    target : REAL;
    speed : INT;
    point : Point;
    levels : ARRAY[1..3] OF REAL;
    handle : REF_TO INT;
    place : Place;
    payload : Packet;
    mode : Mode;
    percent : Percent;
    label : STRING;
    delay : TIME;
    timer : TON;
    v1 : Valve;
END_VAR
VAR CONSTANT
    limit : INT := 5;
END_VAR
speed := speed + 1;
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

/// Two services whose `writes` name each kind of thing: what a service writes, a name that names
/// nothing, a constant, an instance, values that are not one value, a union's member in capitals,
/// a property, a namespace, a text that is no path, and variables that a service gives again, as
/// `MAIN.TARGET`, or that the service before it gives, by another spelling, a variable's name
/// alone, or an element.
const TRUST: &str = "\
[services.recipe]
heartbeat = \"500ms\"
writes = [\"Main.target\", \"speed\", \"Main.nothing\", \"Main.limit\", \"Main.timer\", \"Main.point\", \"Main.levels\", \"Main.handle\", \"Main.place\", \"Main.payload\", \"Main.payload.RAW\", \"Main.point.x\", \"Main.levels[2]\", \"MAIN.TARGET\", \"Main. speed\", \"Main.mode\", \"Main.percent\", \"Main.label\", \"Main.delay\", \"Main.v1.Setpoint\", \"Utility\"]

[services.dosing]
writes = [\"main.Target\", \"Main.levels[3]\", \"Main.Levels[2]\", \"Main.speed\", \"Utility.gain\"]
";

/// A `runtime.toml` that makes the project's folder a runtime project, whose configuration files
/// a rename in the program changes (specification 25 §12.6).
const RUNTIME: &str = "[resource]\nname = \"Probe\"\n";

/// The ending of the message of a value that a service's write cannot give as one value.
const ONE_VALUE: &str =
    "a service writes a variable of an elementary type, an enumeration or a subrange.";

/// The underline of `name`, written in `TRUST` in quotes: an error.
fn error(name: &str, message: &str) -> Underline {
    (
        message.to_owned(),
        DiagnosticSeverity::ERROR,
        range(TRUST, &format!("\"{name}\""), name),
    )
}

/// A server whose project holds `PROGRAM`, `TRUST` and `RUNTIME`, with the URI of each file by its
/// name.
async fn project() -> (StLanguageServer, impl Fn(&str) -> Url) {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(
        &server,
        &[("src/main.st", PROGRAM)],
        &[("runtime.toml", RUNTIME), ("trust.toml", TRUST)],
    )
    .await;
    (server, uri_of)
}

/// A text of a service's `writes` goes to the declaration of its variable and shows the
/// variable's hover: a variable's name alone (`speed`) the variable of the one program instance
/// that declares it, as the build reads it; an element its array's; a union's member, in any case,
/// its declaration in the union; a namespace's global the global. Catches a name alone left
/// unread, an element's index read as a name, a union's member that goes nowhere, and a hover of
/// another declaration.
#[tokio::test]
async fn a_services_write_goes_to_its_declaration() {
    let (server, uri_of) = project().await;
    let trust = uri_of("trust.toml");
    for (name, (marker, declared_name)) in [
        ("Main.target", ("target : REAL", "target")),
        ("speed", ("speed : INT", "speed")),
        ("Main.levels[3]", ("levels : ARRAY", "levels")),
        ("Main.payload.RAW", ("raw : DWORD", "raw")),
        ("Utility.gain", ("gain : REAL", "gain")),
    ] {
        let at = position(TRUST, &format!("\"{name}\""), name);
        assert_eq!(
            definition(&server, trust.clone(), at).await,
            declared(&uri_of, "src/main.st", PROGRAM, marker, declared_name),
            "{name}"
        );
        let shown = hover(&server, trust.clone(), at)
            .await
            .unwrap_or_else(|| panic!("a hover over `{name}`"));
        assert_eq!(
            shown.range,
            Some(range(TRUST, &format!("\"{name}\""), name)),
            "{name}"
        );
    }
}

/// Each text with which the build refuses the project is underlined as an error, with the reason
/// of specification 25 §12.6: a name that names nothing; a constant; an instance, which holds no
/// value; a structure, an array, a reference, an alias of a structure and a union, which a write
/// cannot give as one value; a text that the build does not read as a path; a namespace; the
/// target that `recipe` gives again in capitals; and what `dosing` gives after `recipe` gives it:
/// the target in another case, the element `[2]` and `speed`, which `recipe` names alone. A
/// variable, a member, a union's member, an element, an enumeration, a subrange, a string, a time,
/// a namespace's global and a property that the program keeps as an alias (`Main.v1.Setpoint`),
/// each given once, are not underlined. Catches a refusal left untold, a value that a write gives
/// as one underlined, a union's member underlined as a name that names nothing, two spellings of
/// one variable taken for two, an alias underlined, and a warning where the build refuses the
/// project.
#[tokio::test]
async fn a_services_write_that_the_build_refuses_is_an_error() {
    let (server, uri_of) = project().await;
    let again = |earlier: &str| {
        format!(
            "`[services.recipe]` writes this variable already, as `{earlier}`: a variable has one \
             service that writes it."
        )
    };
    assert_eq!(
        underlines(&pulled(&server, uri_of("trust.toml")).await),
        vec![
            error(
                "Main.nothing",
                "Program instance `Main` has no variable `nothing`."
            ),
            error(
                "Main.limit",
                "`Main.limit` is a constant: the build refuses a service that writes it."
            ),
            error(
                "Main.timer",
                "`Main.timer` is an instance of `TON`, which holds no value of its own."
            ),
            error(
                "Main.point",
                &format!("`Main.point` is a structure; {ONE_VALUE}")
            ),
            error(
                "Main.levels",
                &format!("`Main.levels` is an array; {ONE_VALUE}")
            ),
            error(
                "Main.handle",
                &format!("`Main.handle` is a reference; {ONE_VALUE}")
            ),
            error(
                "Main.place",
                &format!("`Main.place` is a structure; {ONE_VALUE}")
            ),
            error(
                "Main.payload",
                &format!("`Main.payload` is a union; {ONE_VALUE}")
            ),
            error(
                "MAIN.TARGET",
                "`[services.recipe]` writes this variable already, as `Main.target`."
            ),
            error(
                "Main. speed",
                "The program declares no variable `Main. speed`."
            ),
            error("Utility", &format!("`Utility` is a namespace; {ONE_VALUE}")),
            error("main.Target", &again("Main.target")),
            error("Main.Levels[2]", &again("Main.levels[2]")),
            error("Main.speed", &again("speed")),
        ]
    );
}

/// The project's sources, as the build collects them: the program and the generated heartbeats.
fn sources(root: &Path) -> Vec<SourceFile> {
    let layout = layout(root).expect("the project's layout");
    ["src/main.st".to_owned(), layout.services]
        .into_iter()
        .map(|label| {
            let text = std::fs::read_to_string(root.join(&label)).expect("a source");
            SourceFile::with_path(&label, text)
        })
        .collect()
}

/// Specification 25 §12.6 against specification 48 RU-63: the texts underlined in `trust.toml` are
/// exactly those that the build's check of the same project refuses (`trust-runtime check`, which
/// refuses what the build refuses without the toolchain, specification 11 §6.8.1c), each by the
/// service and the text that its refusal names. Catches the editor and the build that disagree on
/// any text, whichever rule decides it.
#[tokio::test]
async fn the_writes_underlined_are_those_that_the_build_refuses() {
    let (server, uri_of) = project().await;
    let trust = uri_of("trust.toml");
    let told: Vec<String> = underlines(&pulled(&server, trust.clone()).await)
        .into_iter()
        .map(|(_, _, at)| quoted_at(TRUST, at))
        .collect();
    assert_eq!(told, refused_by_the_build(&trust));
}

/// Each text of a service's `writes` that the build's check of the project of `trust`, its
/// `trust.toml`, refuses, in the order of its refusals (`trust-runtime check`, which refuses what
/// the build refuses without the toolchain, specification 11 §6.8.1c).
fn refused_by_the_build(trust: &Url) -> Vec<String> {
    let root = trust
        .to_file_path()
        .expect("a file path")
        .parent()
        .expect("the project's folder")
        .to_path_buf();
    write_generated(&root).expect("the generated heartbeats");
    let Err(error) = check_project(
        &root,
        &sources(&root),
        &Options {
            target: Target::this_cpu().expect("a computer target"),
            hooks: false,
        },
        ConversionProfile::Iec,
        || {
            Err(NativeError::Toolchain(
                "the check of a project without a crate needs no toolchain".to_owned(),
            ))
        },
        &root.join("build/native"),
    ) else {
        panic!("the build refuses the project");
    };
    error
        .to_string()
        .lines()
        .filter_map(|line| {
            let after = line.split_once("trust.toml: [services.")?.1;
            let path = after.split_once("] writes \"")?.1;
            Some(path.split_once('"')?.0.to_owned())
        })
        .collect()
}

/// A program whose members share their storage: a `STRUCT OVERLAP` with members at the same
/// relative address, of one type and of others, one at another address, two structures of one
/// type at one address, `BOOL`s at two bits of one byte and again at the first, a `WORD` and a
/// member of `Code`, a type that names `WORD`, at one address, two arrays of them at one address,
/// and members of two subranges of `INT` with the same bounds and an `INT` at one address; members
/// whose bytes other paths reach through an array or a structure (specification 02 §3.6): an array
/// of `WORD`s at bytes 20 to 23 and a `WORD` at byte 22, its element 1; an array of `WORD`s at
/// bytes 0 to 3, over `word_a` and `word_c`; an `INT` at byte 4, the `x` of `pair_a`; a `Mixed`, a
/// `BYTE` and a `WORD` that natural alignment puts at byte 2 (4 bytes), at byte 24 and a `WORD` at
/// byte 26, its `w`; and an array of two `Mixed`s at byte 28, each 4 bytes, and a `WORD` at byte
/// 34, the `w` of element 1; `BOOL` members at bit 0 of byte 40 and of byte 41, at a bit address
/// and at a byte address, over an array of two `BOOL`s at byte 40, each of which fills its byte,
/// and a `BOOL` member at bit 0 of byte 42, over a structure of two `BOOL`s at byte 42, whose
/// first takes that bit; two members of `Cell`, a union of two `INT`s, at byte 44, whose variants
/// the program holds one after another, at bytes 44 and 46, and an `INT` at byte 46; a structure
/// of a `Cell` and a `WORD` at byte 48, whose `Cell` takes 4 bytes and puts its `WORD` at byte 52,
/// and a `WORD` at byte 52; and an array of two `Cell`s at byte 56, each 4 bytes, and an `INT` at
/// byte 60, the first variant of element 1 (specification 02 §3.7; specification 44 §5.8); and,
/// outside the overlap, a `Cell`, whose two variants do not share their storage (§3.7).
const SHARED_PROGRAM: &str = "\
TYPE
    Code : WORD;
    Small : INT(0..10);
    Tiny : INT(0..10);
    Pair : STRUCT
        x : INT;
        y : INT;
    END_STRUCT;
    Flags : STRUCT
        a : BOOL;
        b : BOOL;
    END_STRUCT;
    Mixed : STRUCT
        b : BYTE;
        w : WORD;
    END_STRUCT;
    Cell : UNION
        count : INT;
        level : INT;
    END_UNION;
    Held : STRUCT
        c : Cell;
        w : WORD;
    END_STRUCT;
    Frame : STRUCT OVERLAP
        word_a AT %B0 : WORD;
        word_b AT %B0 : WORD;
        low AT %B0 : BYTE;
        whole AT %B0 : REAL;
        word_c AT %B2 : WORD;
        pair_a AT %B4 : Pair;
        pair_b AT %B4 : Pair;
        flag_a AT %X8.1 : BOOL;
        flag_b AT %X8.2 : BOOL;
        flag_c AT %X8.1 : BOOL;
        code_a AT %B10 : Code;
        code_b AT %B10 : WORD;
        codes_a AT %B12 : ARRAY[0..1] OF Code;
        codes_b AT %B12 : ARRAY[0..1] OF WORD;
        small_a AT %B16 : Small;
        small_b AT %B16 : Tiny;
        level AT %B16 : INT;
        words AT %B20 : ARRAY[0..1] OF WORD;
        tail AT %B22 : WORD;
        cells AT %B0 : ARRAY[0..1] OF WORD;
        total AT %B4 : INT;
        mixed AT %B24 : Mixed;
        mixed_w AT %B26 : WORD;
        mixes AT %B28 : ARRAY[0..1] OF Mixed;
        mixes_w AT %B34 : WORD;
        bit_x AT %X40.0 : BOOL;
        bytes_x AT %B40 : ARRAY[0..1] OF BOOL;
        whole_bool AT %B41 : BOOL;
        bit_y AT %X41.0 : BOOL;
        flags_s AT %B42 : Flags;
        bit_z AT %X42.0 : BOOL;
        cell_a AT %B44 : Cell;
        cell_b AT %B44 : Cell;
        cell_w AT %B46 : INT;
        held_s AT %B48 : Held;
        held_w AT %B52 : WORD;
        cells_u AT %B56 : ARRAY[0..1] OF Cell;
        cells_w AT %B60 : INT;
    END_STRUCT;
END_TYPE

PROGRAM Line
VAR
    frame : Frame;
    cell : Cell;
    target : REAL;
END_VAR
target := target + 1.0;
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

/// Two services in dotted keys: `recipe`, named first by its heartbeat, writes after `dosing` in
/// the file, so the build reads `recipe`'s writes first. `dosing` writes again what `recipe`
/// writes: the same variable, an overlap's member at the same relative address and of the same
/// type, the same member of the overlap's other structure at that address, the `BOOL` at the
/// same bit, the `WORD` at the address of the member of `Code`, the element of the array of
/// `WORD`s that the array of `Code`s holds at the same index, and the member of the subrange `Tiny`
/// at the address of the member of `Small`, a subrange of the same bounds; and it writes the
/// union's other variant, a variable of its own, and `recipe` writes `level`, an `INT` there, as
/// another variable than `Small`'s member. `dosing` writes too what `recipe` reaches by other
/// paths: the `WORD` at byte 22 that `recipe` writes as element 1 of the array at byte 20; the two
/// elements of the array at byte 0, which are `word_a` and `word_c`; the `INT` at byte 4, which is
/// `pair_a.x`; and the `WORD`s at bytes 26 and 34, the `w` of `mixed` and of element 1 of
/// `mixes`; and it writes element 0 of the array at byte 20, which no other text names. `recipe`
/// writes the `BOOL` members at bit 0 of byte 40, at a bit address, and of byte 41, at a byte
/// address, and of byte 42; `dosing` writes the `BOOL` elements that fill bytes 40 and 41, other
/// variables, and the member at bit 0 of byte 41 at a bit address and the structure's `BOOL` at
/// bit 0 of byte 42, the same variables. `recipe` writes the first variant of `cell_a` and the
/// `INT` at byte 46, the `WORD` at byte 52 and the `INT` at byte 60; `dosing` writes the first
/// variant of `cell_b`, the same variable, its second variant, at byte 46, the `w` of `held_s`, at
/// byte 52, and the first variant of element 1 of `cells_u`, at byte 60, the same variables too,
/// and the first variant of element 0, at byte 56, which no other text names.
const SHARED_TRUST: &str = "\
services.recipe.heartbeat = \"500ms\"
services.dosing.writes = [\"Main.target\", \"Main.frame.word_b\", \"Main.frame.pair_b.x\", \"Main.frame.flag_c\", \"Main.cell.level\", \"Main.frame.code_b\", \"Main.frame.codes_b[1]\", \"Main.frame.small_b\", \"Main.frame.tail\", \"Main.frame.cells[0]\", \"Main.frame.cells[1]\", \"Main.frame.total\", \"Main.frame.mixed_w\", \"Main.frame.mixes_w\", \"Main.frame.words[0]\", \"Main.frame.bytes_x[0]\", \"Main.frame.bit_y\", \"Main.frame.bytes_x[1]\", \"Main.frame.flags_s.a\", \"Main.frame.cell_b.count\", \"Main.frame.cell_b.level\", \"Main.frame.held_s.w\", \"Main.frame.cells_u[1].count\", \"Main.frame.cells_u[0].count\"]
services.recipe.writes = [\"Main.target\", \"Main.frame.word_a\", \"Main.frame.low\", \"Main.frame.whole\", \"Main.frame.word_c\", \"Main.frame.pair_a.x\", \"Main.frame.pair_a.y\", \"Main.frame.flag_a\", \"Main.frame.flag_b\", \"Main.cell.count\", \"Main.frame.code_a\", \"Main.frame.codes_a[1]\", \"Main.frame.small_a\", \"Main.frame.level\", \"Main.frame.words[1]\", \"Main.frame.mixed.w\", \"Main.frame.mixes[1].w\", \"Main.frame.bit_x\", \"Main.frame.whole_bool\", \"Main.frame.bit_z\", \"Main.frame.cell_a.count\", \"Main.frame.cell_w\", \"Main.frame.held_w\", \"Main.frame.cells_w\"]
";

/// Specification 25 §12.6 with specification 48 RU-63: the services are read in the order in which
/// the file first names each, so `dosing`'s texts are the later ones, though the file writes them
/// first; and two members of a `STRUCT OVERLAP` at the same relative address that are of one type
/// are one variable, as is the same member below two structures of one type there; a type that
/// names another type is that type, as the build keeps it, within an array too, and two subranges
/// of one base with the same bounds are one type. A value that paths of other shapes reach, an
/// array's element and a member, a structure's field and a member, is one variable where both lie
/// at the same place of the backing with the same type: an element at its index times its type's
/// `SIZEOF`, and a structure's field where natural alignment puts it (specification 02 §3.6). A
/// `BOOL` member, at a bit address or a byte address, and a structure's `BOOL` field there take
/// their bit of their byte, a type of its own apart from an array's `BOOL` element, which fills
/// its byte (specification 44 §5.8). A union's variant in the backing lies where the program
/// holds it, its variants one after another, so a union there takes the bytes of all of them, in
/// a structure and as an array's element too, not its `SIZEOF` (specification 02 §3.7;
/// specification 44 §5.8). Members of other types, a subrange's and its base's among them, at
/// other addresses or at other bits are other variables, and so are a union's variants
/// (specification 02 §3.7). The underlines
/// are exactly what the build's check refuses. Catches `recipe`'s texts underlined, as the file's
/// text order would underline them, a member that shares another's storage taken for another
/// variable, a member of a type that names `WORD` taken for another variable than a `WORD` there,
/// in an array too, a subrange's member told apart from another's by its name or taken for its
/// base's, a union's variant taken for its other variant, paths of two shapes to one place told
/// apart by their shapes (Codex on #1211), a structure's field or an element placed without the
/// padding or the stride of `SIZEOF`, a `BOOL` member taken for the `BOOL` element that fills
/// its byte (Codex on #1211), a `BOOL` member at a byte address, or a structure's `BOOL` field,
/// told apart from a member at its bit, one variant of two members of a union at one address told
/// apart by the members (Codex on #1211), a union's variants laid over each other, and a field
/// after a union, or an array's element of a union, placed by the union's `SIZEOF`.
#[tokio::test]
async fn writes_are_read_in_the_order_of_the_services_and_shared_storage_is_one_variable() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let uri_of = open_project(
        &server,
        &[("src/main.st", SHARED_PROGRAM)],
        &[("runtime.toml", RUNTIME), ("trust.toml", SHARED_TRUST)],
    )
    .await;
    let trust = uri_of("trust.toml");
    let again = |name: &str, earlier: &str| {
        (
            format!(
                "`[services.recipe]` writes this variable already, as `{earlier}`: a variable \
                 has one service that writes it."
            ),
            DiagnosticSeverity::ERROR,
            range(SHARED_TRUST, &format!("\"{name}\""), name),
        )
    };
    let underlined = underlines(&pulled(&server, trust.clone()).await);
    assert_eq!(
        underlined,
        vec![
            again("Main.target", "Main.target"),
            again("Main.frame.word_b", "Main.frame.word_a"),
            again("Main.frame.pair_b.x", "Main.frame.pair_a.x"),
            again("Main.frame.flag_c", "Main.frame.flag_a"),
            again("Main.frame.code_b", "Main.frame.code_a"),
            again("Main.frame.codes_b[1]", "Main.frame.codes_a[1]"),
            again("Main.frame.small_b", "Main.frame.small_a"),
            again("Main.frame.tail", "Main.frame.words[1]"),
            again("Main.frame.cells[0]", "Main.frame.word_a"),
            again("Main.frame.cells[1]", "Main.frame.word_c"),
            again("Main.frame.total", "Main.frame.pair_a.x"),
            again("Main.frame.mixed_w", "Main.frame.mixed.w"),
            again("Main.frame.mixes_w", "Main.frame.mixes[1].w"),
            again("Main.frame.bit_y", "Main.frame.whole_bool"),
            again("Main.frame.flags_s.a", "Main.frame.bit_z"),
            again("Main.frame.cell_b.count", "Main.frame.cell_a.count"),
            again("Main.frame.cell_b.level", "Main.frame.cell_w"),
            again("Main.frame.held_s.w", "Main.frame.held_w"),
            again("Main.frame.cells_u[1].count", "Main.frame.cells_w"),
        ]
    );
    let told: Vec<String> = underlined
        .into_iter()
        .map(|(_, _, at)| quoted_at(SHARED_TRUST, at))
        .collect();
    assert_eq!(told, refused_by_the_build(&trust));
}

/// The text of `text` within the quotes around `at`, a range of one line.
fn quoted_at(text: &str, at: Range) -> String {
    let line = text
        .lines()
        .nth(at.start.line as usize)
        .expect("the underline's line");
    line[at.start.character as usize..at.end.character as usize].to_owned()
}

/// Renaming the variable `target` renames each text of `writes` that names it, whatever its case
/// (`Main.target`, `MAIN.TARGET`, `main.Target`), part by part, and leaves every other text.
/// Catches a service's `writes` left out of a rename, and a text renamed whole.
#[tokio::test]
async fn a_rename_in_the_program_renames_the_services_writes() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let configs = [("runtime.toml", RUNTIME), ("trust.toml", TRUST)];
    let uri_of = open_project(&server, &[("src/main.st", PROGRAM)], &configs).await;
    let recipe = TRUST
        .lines()
        .find(|line| line.contains("\"MAIN.TARGET\""))
        .expect("recipe's writes");
    let dosing = TRUST
        .lines()
        .find(|line| line.contains("\"main.Target\""))
        .expect("dosing's writes");
    let recipe_renamed = recipe
        .replace("\"Main.target\"", "\"Main.setpoint\"")
        .replace("\"MAIN.TARGET\"", "\"MAIN.setpoint\"");
    let dosing_renamed = dosing.replace("\"main.Target\"", "\"main.setpoint\"");
    assert_eq!(
        renamed(
            &server,
            &uri_of,
            &configs,
            ("src/main.st", PROGRAM),
            ("target : REAL", "target"),
            "setpoint"
        )
        .await,
        BTreeMap::from([(
            "trust.toml",
            with_lines(
                TRUST,
                &[
                    (recipe, recipe_renamed.as_str()),
                    (dosing, dosing_renamed.as_str())
                ]
            )
        )])
    );
}

/// The shipped example `rust_service` gives its service `price` the one variable that it writes,
/// `Heater.price_setpoint`, of the program that its configuration runs as `Heater`. It is not
/// underlined, and it goes to the variable's declaration. Catches the example's own service
/// underlined.
#[tokio::test]
async fn the_examples_service_writes_what_it_may() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let root = open_example(
        &server,
        "rust_service",
        &[
            "src/Main.st",
            "src/config.st",
            "src/generated/services.st",
            "trust.toml",
        ],
    )
    .await;
    let trust = Url::from_file_path(root.join("trust.toml")).expect("a file URI");
    let text = std::fs::read_to_string(root.join("trust.toml")).expect("the example's trust.toml");
    assert_eq!(underlines(&pulled(&server, trust.clone()).await), vec![]);
    let main = Url::from_file_path(root.join("src/Main.st")).expect("a file URI");
    let source = std::fs::read_to_string(root.join("src/Main.st")).expect("the example's source");
    assert_eq!(
        definition(
            &server,
            trust,
            position(&text, "\"Heater.price_setpoint\"", "Heater.price_setpoint")
        )
        .await,
        Some(GotoDefinitionResponse::Scalar(Location {
            uri: main,
            range: range(&source, "price_setpoint AT %MD0", "price_setpoint"),
        }))
    );
}
