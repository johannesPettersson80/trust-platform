//! The variables a project's services may write (specification 48 RU-63; specification 44 §5.14):
//! a Structured Text project without a crate whose `trust.toml` gives its services `writes` builds
//! an image whose service table lists each service's paths, and the build refuses a path that no
//! service's write can reach, naming the service and the path. The project check refuses the same
//! paths without the toolchain (specification 11 §6.8.1c).
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

mod rust_pous_support;

use std::path::{Path, PathBuf};

use rust_pous_support::sources;
use trust_runtime::native::rust_pous::write_generated;
use trust_runtime::native::{
    build_project, check_project, Build, NativeError, Options, Target, Toolchain,
};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime_core::native::image::{Image, ImageService, SectionId};

/// A program with a variable of each kind a path can name: two elementary values, a structure, a
/// timer, which is an instance, and a constant.
const PROGRAM: &str = "TYPE Point :
STRUCT
    x : REAL;
    y : REAL;
END_STRUCT;
END_TYPE

PROGRAM Line
VAR
    target : REAL;
    speed : INT;
    point : Point;
    timer : TON;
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

/// A project of [`PROGRAM`] and a `trust.toml` of `services`, with its generated heartbeats.
fn project(name: &str, services: &str) -> PathBuf {
    project_of(name, services, PROGRAM)
}

/// A project of `program` and a `trust.toml` of `services`, with its generated heartbeats.
fn project_of(name: &str, services: &str, program: &str) -> PathBuf {
    let root = trust_test_support::unique_temp_path(name);
    for (path, text) in [("trust.toml", services), ("src/main.st", program)] {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(file, text).expect("the file");
    }
    write_generated(&root).expect("the generated files write");
    root
}

/// The project built for this computer.
fn build(root: &Path) -> Result<Build, String> {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    build_project(
        root,
        &sources(root),
        &[],
        &Options {
            target: Target::this_cpu().expect("a computer target"),
            hooks: false,
        },
        ConversionProfile::Iec,
        &toolchain,
        &root.join("build/native"),
    )
    .map_err(|error| error.to_string())
}

#[test]
fn the_image_lists_each_services_writable_variables() {
    // RU-63 and §5.14: recipe may write the target and the speed, spelled as the project spells
    // them, dosing a member of the structure; monitor writes nothing and is not listed. Catches a
    // build that drops `writes`, respells a path, or lists a service that writes nothing.
    let root = project(
        "service-writes",
        "[services.recipe]\nwrites = [\"Main.target\", \"main.SPEED\"]\n\n\
         [services.monitor]\nheartbeat = \"1s\"\n\n\
         [services.dosing]\nwrites = [\"Main.point.x\"]\n",
    );
    let built = build(&root).unwrap_or_else(|error| panic!("the project builds: {error}"));
    let image = Image::parse(&built.image).expect("the image");
    assert_eq!(
        image.services().expect("the service table"),
        vec![
            ImageService {
                name: "recipe",
                paths: vec!["Main.target", "main.SPEED"],
            },
            ImageService {
                name: "dosing",
                paths: vec!["Main.point.x"],
            },
        ]
    );
}

#[test]
fn a_project_whose_services_write_nothing_has_no_service_table() {
    // §5.14: an image without the table lets no service write a variable. Catches an empty table
    // written for services that write nothing.
    let root = project(
        "service-writes-none",
        "[services.monitor]\nheartbeat = \"1s\"\n",
    );
    let built = build(&root).unwrap_or_else(|error| panic!("the project builds: {error}"));
    let image = Image::parse(&built.image).expect("the image");
    assert_eq!(image.section(SectionId::Services), None);
}

#[test]
fn the_build_refuses_each_path_no_service_may_write() {
    // RU-63: a path that names no member, a constant, the timer, which is an instance, and the
    // structure, which holds no single value, are refused, and so are the target given twice by
    // recipe, in another case, and given again by dosing, as a variable has one service that writes
    // it; every refusal names its service and its path. The two acceptable paths, the target once
    // and the speed, are not named. Catches a build that stops at the first refusal, accepts a
    // constant or a structure, or lets two services write one variable.
    let root = project(
        "service-writes-refused",
        "[services.recipe]\nwrites = [\"Main.nothing\", \"Main.limit\", \"Main.timer\", \
         \"Main.point\", \"Main.target\", \"MAIN.TARGET\", \"Main.speed\"]\n\n\
         [services.dosing]\nwrites = [\"Main.target\"]\n",
    );
    let Err(error) = build(&root) else {
        panic!("the paths are refused");
    };
    let named: Vec<&str> = error
        .lines()
        .filter(|line| line.contains("trust.toml: [services."))
        .collect();
    let expected = [
        ("recipe", "Main.nothing", "names no member"),
        ("recipe", "Main.limit", "is a constant"),
        (
            "recipe",
            "Main.timer",
            "is an instance, which holds no value",
        ),
        ("recipe", "Main.point", "is not an elementary variable"),
        ("recipe", "MAIN.TARGET", "twice"),
        (
            "dosing",
            "Main.target",
            "a variable has one service that writes it",
        ),
    ];
    assert_eq!(named.len(), expected.len(), "{error}");
    for ((service, path, reason), line) in expected.iter().zip(&named) {
        assert!(
            line.contains(&format!("[services.{service}] writes \"{path}\""))
                && line.contains(reason)
                && line.contains("specification 48 RU-63"),
            "{service} {path} {reason}: {line}"
        );
    }
}

/// The project checked for this computer as `trust-runtime check` checks it, with no toolchain: a
/// project without a crate needs none.
fn check(root: &Path) -> Result<(), String> {
    check_project(
        root,
        &sources(root),
        &Options {
            target: Target::this_cpu().expect("a computer target"),
            hooks: false,
        },
        ConversionProfile::Iec,
        || {
            Err(NativeError::Toolchain(
                "the check of a project without a crate needs no toolchain".to_string(),
            ))
        },
        &root.join("build/native"),
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[test]
fn the_check_refuses_each_path_no_service_may_write_as_the_build_does() {
    // Specification 11 §6.8.1c with RU-63: Compile refuses the paths the build refuses, each naming
    // its service, its path and why, from the program's tables written without a module and without
    // the toolchain; a project whose services write only what they may passes the check. Catches a
    // project with a bad path that passes Compile and fails only when it starts (checklist G218).
    let root = project(
        "service-writes-checked",
        "[services.recipe]\nwrites = [\"Main.nothing\", \"Main.limit\", \"Main.timer\", \
         \"Main.point\", \"Main.target\", \"MAIN.TARGET\", \"Main.speed\"]\n\n\
         [services.dosing]\nwrites = [\"Main.target\"]\n",
    );
    let Err(error) = check(&root) else {
        panic!("the paths are refused");
    };
    let named: Vec<&str> = error
        .lines()
        .filter(|line| line.contains("trust.toml: [services."))
        .collect();
    let expected = [
        ("recipe", "Main.nothing", "names no member"),
        ("recipe", "Main.limit", "is a constant"),
        (
            "recipe",
            "Main.timer",
            "is an instance, which holds no value",
        ),
        ("recipe", "Main.point", "is not an elementary variable"),
        ("recipe", "MAIN.TARGET", "twice"),
        (
            "dosing",
            "Main.target",
            "a variable has one service that writes it",
        ),
    ];
    assert_eq!(named.len(), expected.len(), "{error}");
    for ((service, path, reason), line) in expected.iter().zip(&named) {
        assert!(
            line.contains(&format!("[services.{service}] writes \"{path}\""))
                && line.contains(reason)
                && line.contains("specification 48 RU-63"),
            "{service} {path} {reason}: {line}"
        );
    }
    let fine = project(
        "service-writes-check-passes",
        "[services.recipe]\nwrites = [\"Main.target\", \"Main.speed\"]\n",
    );
    check(&fine).expect("a project whose services write only what they may passes the check");
}

/// A program whose members share their storage: a `STRUCT OVERLAP` with members at the same
/// relative address, of one type and of others, one at another address, two structures of one
/// type at one address, `BOOL`s at two bits of one byte and again at the first, a `WORD` and a
/// member of `Code`, a type that names `WORD`, at one address, two arrays of them at one address,
/// and members of two subranges of `INT` with the same bounds and an `INT` at one address; and a
/// union with two variants of one type, which do not share their storage (specification 02 §3.7).
const SHARED: &str = "TYPE
    Code : WORD;
    Small : INT(0..10);
    Tiny : INT(0..10);
    Pair : STRUCT
        x : INT;
        y : INT;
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
    END_STRUCT;
    Cell : UNION
        count : INT;
        level : INT;
    END_UNION;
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

#[test]
fn the_check_reads_the_services_in_their_order_and_shared_storage_as_one_variable() {
    // Specification 48 RU-63: the services are read in the order in which trust.toml first names
    // each, so `recipe`, named first by its heartbeat, writes first though the file writes
    // `dosing`'s writes before its own; and two paths give one variable where they reach the same
    // place with the same type: two members of a STRUCT OVERLAP at one relative address, of one
    // type, also where one is of a type that names the other's, in an array too, or where both are
    // subranges of one base with the same bounds, and the same member below two structures of one
    // type there. Members of other types, a subrange's and its base's among them, at another
    // address or another bit, are other variables, and so are a union's variants (specification
    // 02 §3.7). Catches `recipe`'s writes refused, as the file's text order would refuse them,
    // storage that two services share, and a union's variants taken for one.
    let root = project_of(
        "service-writes-shared",
        "services.recipe.heartbeat = \"500ms\"\n\
         services.dosing.writes = [\"Main.target\", \"Main.frame.word_b\", \
         \"Main.frame.pair_b.x\", \"Main.frame.flag_c\", \"Main.cell.level\", \
         \"Main.frame.code_b\", \"Main.frame.codes_b[1]\", \"Main.frame.small_b\"]\n\
         services.recipe.writes = [\"Main.target\", \"Main.frame.word_a\", \"Main.frame.low\", \
         \"Main.frame.whole\", \"Main.frame.word_c\", \"Main.frame.pair_a.x\", \
         \"Main.frame.pair_a.y\", \"Main.frame.flag_a\", \"Main.frame.flag_b\", \
         \"Main.cell.count\", \"Main.frame.code_a\", \"Main.frame.codes_a[1]\", \
         \"Main.frame.small_a\", \"Main.frame.level\"]\n",
        SHARED,
    );
    let Err(error) = check(&root) else {
        panic!("the writes that two services give are refused");
    };
    let named: Vec<&str> = error
        .lines()
        .filter(|line| line.contains("trust.toml: [services."))
        .collect();
    let expected = [
        ("Main.target", "Main.target"),
        ("Main.frame.word_b", "Main.frame.word_a"),
        ("Main.frame.pair_b.x", "Main.frame.pair_a.x"),
        ("Main.frame.flag_c", "Main.frame.flag_a"),
        ("Main.frame.code_b", "Main.frame.code_a"),
        ("Main.frame.codes_b[1]", "Main.frame.codes_a[1]"),
        ("Main.frame.small_b", "Main.frame.small_a"),
    ];
    assert_eq!(named.len(), expected.len(), "{error}");
    for ((path, earlier), line) in expected.iter().zip(&named) {
        assert!(
            line.contains(&format!(
                "[services.dosing] writes \"{path}\", which [services.recipe] writes as \
                 \"{earlier}\": a variable has one service that writes it"
            )),
            "{path} {earlier}: {line}"
        );
    }
}
