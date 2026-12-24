//! The crates of a project's libraries are read as specification 48 RU-90 and RU-93 give; every expected
//! order and refusal is theirs, worked out by hand.

use std::path::{Path, PathBuf};

use trust_plc_decl::family::Access;
use trust_plc_decl::{DataType, Elementary};

use super::{read, LibraryCrate, LibraryFamily};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const ROOT: &str = "#![cfg_attr(not(test), no_std)]\n#![forbid(unsafe_code)]\n";

/// A family `Sockets` with the kinds `Client` and `Server`, whose attribute has also `more`.
fn sockets(more: &str) -> String {
    format!(
        "#[trust_family(name = \"sockets\", version = 2{more})]\n\
         #[kinds(Client = \"Comm.TcpClient\", Server = \"Comm.TcpServer\")]\n\
         #[budget(exchange = \"20us\", operation = \"200us\", lifecycle = \"1ms\")]\n\
         #[stages(largest = 200)]\n\
         pub struct Sockets;\n"
    )
}

/// The members that the code of `Sockets` names of its kind `kind`, under the attribute `attribute`: the
/// port alone.
fn port(attribute: &str, kind: &str) -> String {
    format!(
        "#[{attribute}(kind = {kind})]\nimpl {kind} {{\n    \
         pub const PORT: In<Sockets, u16> = In::new(\"Port\");\n}}\n"
    )
}

/// A family `Pipes` with the one kind `Pipe`.
const PIPES: &str = "#[trust_family(name = \"pipes\", version = 1)]\n\
     #[kinds(Pipe = \"Comm.Pipe\")]\n\
     #[budget(exchange = \"20us\", operation = \"200us\", lifecycle = \"1ms\")]\n\
     #[stages(largest = 8)]\n\
     pub struct Pipes;\n\
     pub struct Pipe;\n\
     #[members(kind = Pipe)]\n\
     impl Pipe { pub const DATA: Buf<Pipes> = Buf::new(\"Data\"); }\n";

fn manifest(sdk: &str) -> String {
    format!(
        "[package]\nname = \"comm-native\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [dependencies]\n{sdk}\n"
    )
}

/// This release's version without its last number, as RU-90 gives a library's requirement.
fn series() -> &'static str {
    VERSION.rsplit_once('.').expect("three numbers").0
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(file, text).expect("the file");
    }
}

/// A project that selects the library Comm, whose crate in `native/` has the manifest `manifest` and
/// the root file [`ROOT`] with `code` behind it.
fn with_comm(manifest: &str, code: &str) -> PathBuf {
    let folder = trust_test_support::unique_temp_path("library-crates");
    let root = format!("{ROOT}{code}");
    write(
        &folder,
        &[
            (
                "line/trust-lsp.toml",
                "[dependencies]\nComm = \"../comm\"\n",
            ),
            ("comm/src/comm.st", ""),
            ("comm/trust-lsp.toml", "[native]\ncrate = \"native\"\n"),
            ("comm/native/Cargo.toml", manifest),
            ("comm/native/src/lib.rs", &root),
        ],
    );
    folder.join("line")
}

fn comm(code: &str) -> Result<Vec<LibraryCrate>, String> {
    let sdk = format!("trust-plc = \"{}\"", series());
    read(&with_comm(&manifest(&sdk), code)).map_err(|error| error.to_string())
}

/// RU-93: the families run in the order of `families!`, here the root's before the one of the module that
/// the file names first, each with the members of its kinds in the kinds' order, and the generated code
/// names each type by a path that is public from the crate's root. Catches a crate whose second module's
/// family is lost, families in the order of the files, members of a server that are read from a client, and
/// a path through a private module.
#[test]
fn a_library_s_families_are_read_from_every_module_of_its_crate() {
    let code = format!(
        "use trust_plc::family::prelude::*;\n\
         mod pipes;\n\
         pub use pipes::Pipes;\n\
         trust_plc::families!(Sockets, Pipes);\n\
         {}\
         pub struct Server;\n\
         {}\
         pub struct Client;\n\
         #[members(kind = Client)]\n\
         impl Client {{\n    pub const HOST: In<Sockets, Str<64>> = In::new(\"Host\");\n}}\n",
        sockets(""),
        port("members", "Server")
    );
    let project = with_comm(&manifest(&format!("trust-plc = \"{}\"", series())), &code);
    let library = project.parent().expect("a folder").join("comm");
    write(&library, &[("native/src/pipes.rs", PIPES)]);

    let crates = read(&project).expect("the crate is read");

    let [found] = crates.as_slice() else {
        panic!("one crate: {crates:?}");
    };
    assert_eq!(found.library, "Comm");
    let [sockets, pipes] = found.families.as_slice() else {
        panic!("two families: {crates:?}");
    };
    assert_eq!(
        (&*pipes.family.name, &pipes.path),
        ("pipes", &vec!["Pipes".into()])
    );
    assert_eq!(
        (&*sockets.family.name, &sockets.path),
        ("sockets", &vec!["Sockets".into()])
    );
    let named = |family: &LibraryFamily| -> Vec<Vec<(String, Access)>> {
        let kinds = family.members.iter().map(|members| {
            let members = members.iter();
            let members = members.map(|member| (member.name.clone(), member.access.clone()));
            members.collect()
        });
        kinds.collect()
    };
    assert_eq!(named(pipes), [[("Data".into(), Access::Buf)]]);
    let host = Access::In(DataType::Elementary(Elementary::Str(64)));
    let port = Access::In(DataType::Elementary(Elementary::Uint));
    assert_eq!(
        named(sockets),
        [[("Host".into(), host)], [("Port".into(), port)]]
    );
}

/// RU-90: the libraries that the project names and those that they depend on, each once, in the order of
/// their names in lower case: `alpha` < `beta` < `comm`, where the bytes of the names as written give
/// `Alpha`, `Comm`, `beta`. A library without `[native]` has no crate. Catches families that run in
/// another order after a dependency was added.
#[test]
fn the_crates_come_in_the_order_of_the_libraries_names_in_lower_case() {
    let folder = trust_test_support::unique_temp_path("library-crates");
    let sdk = manifest(&format!("trust-plc = \"{}\"", series()));
    let crate_of = |name: &str| sdk.replace("comm-native", name);
    write(
        &folder,
        &[
            (
                "line/trust-lsp.toml",
                "[dependencies]\nComm = \"../comm\"\nAlpha = { path = \"../alpha\" }\nPlain = \"../plain\"\n",
            ),
            ("comm/src/comm.st", ""),
            (
                "comm/trust-lsp.toml",
                "[native]\ncrate = \"native\"\n[dependencies]\nbeta = \"../beta\"\n",
            ),
            ("comm/native/Cargo.toml", &crate_of("comm-native")),
            ("comm/native/src/lib.rs", ROOT),
            ("alpha/src/alpha.st", ""),
            (
                "alpha/trust-lsp.toml",
                "[native]\ncrate = \".\"\n[dependencies]\nbeta = \"../beta\"\n",
            ),
            ("alpha/Cargo.toml", &crate_of("alpha")),
            ("alpha/src/lib.rs", ROOT),
            ("beta/src/beta.st", ""),
            ("beta/trust-lsp.toml", "[native]\ncrate = \"code/rust\"\n"),
            ("beta/code/rust/Cargo.toml", &crate_of("beta")),
            ("beta/code/rust/src/lib.rs", ROOT),
            ("plain/src/plain.st", ""),
        ],
    );

    let crates = read(&folder.join("line")).expect("the crates are read");

    let names: Vec<_> = crates.iter().map(|found| &*found.library).collect();
    assert_eq!(names, ["Alpha", "beta", "Comm"]);
}

/// RU-90, specification 14: the libraries come in the order of their names in lower case, so two whose names
/// differ in case alone have none, and the build refuses them as two sources of one dependency. Catches a
/// program whose families run in an order that depends on which dependency was read first.
#[test]
fn two_libraries_whose_names_differ_in_case_alone_are_refused() {
    let sdk = manifest(&format!("trust-plc = \"{}\"", series()));
    let folder = trust_test_support::unique_temp_path("library-crates");
    write(
        &folder,
        &[
            (
                "line/trust-lsp.toml",
                "[dependencies]\nComm = \"../comm\"\nCOMM = \"../other\"\n",
            ),
            ("comm/src/comm.st", ""),
            ("comm/trust-lsp.toml", "[native]\ncrate = \"native\"\n"),
            ("comm/native/Cargo.toml", &sdk),
            ("comm/native/src/lib.rs", ROOT),
            ("other/src/comm.st", ""),
            ("other/trust-lsp.toml", "[native]\ncrate = \"native\"\n"),
            ("other/native/Cargo.toml", &sdk),
            ("other/native/src/lib.rs", ROOT),
        ],
    );
    let message = read(&folder.join("line"))
        .expect_err("two libraries of one name")
        .to_string();
    let [comm, other] = ["comm", "other"].map(|name| folder.join(name).canonicalize().unwrap());
    let refused = format!(
        "dependency 'Comm' resolves to conflicting sources: {} and {}",
        other.display(),
        comm.display()
    );
    assert_eq!(message, refused);
}

/// RU-90: a library's crate asks for a version of the SDK that this release meets, so that a patch
/// release breaks no library, and keeps RU-08's other rules. Catches a library that is compiled against
/// an SDK it was not written for, and a refusal that does not say whose crate it is.
#[test]
fn a_library_s_crate_that_breaks_a_rule_is_refused_by_name() {
    let refused = |sdk: &str| read(&with_comm(&manifest(sdk), "")).err();
    for met in [
        format!("trust-plc = \"{}\"", series()),
        format!("trust-plc = {{ version = \"{}.0\" }}", series()),
        format!("trust-plc = \"={VERSION}\""),
    ] {
        assert!(refused(&met).is_none(), "{met}");
    }
    for (other, asked) in [
        ("trust-plc = \"=0.1.0\"", "it asks for \"=0.1.0\""),
        ("trust-plc = \"99\"", "it asks for \"99\""),
        ("trust-plc = { path = \"sdk\" }", "it names no version"),
        ("", "it names no version"),
    ] {
        let message = refused(other).expect(other).to_string();
        assert!(message.contains(asked), "{message}");
        assert!(message.contains("RU-90"), "{message}");
        assert!(message.ends_with("(the library Comm)"), "{message}");
    }

    let sdk = format!("trust-plc = \"{}\"", series());
    let old = manifest(&sdk).replace("2024", "2021");
    let message = read(&with_comm(&old, ""))
        .expect_err("the edition")
        .to_string();
    assert!(message.contains("the crate's edition is 2024"), "{message}");
    assert!(message.contains("comm/native/Cargo.toml"), "{message}");
}

/// RU-90: the crate is part of the library, which is copied with its folder. Catches a library that
/// builds on its author's computer alone, and one whose missing code nobody notices.
#[test]
fn a_library_s_crate_lies_in_the_library() {
    for (folder, why) in [
        ("../elsewhere", "in the library's own folder"),
        ("/opt/comm", "in the library's own folder"),
        ("missing", "missing/Cargo.toml"),
    ] {
        let project = with_comm(&manifest(""), "");
        let library = project.parent().expect("a folder").join("comm");
        let settings = format!("[native]\ncrate = \"{folder}\"\n");
        write(&library, &[("trust-lsp.toml", &settings)]);

        let message = read(&project).expect_err(folder).to_string();

        assert!(message.contains(why), "{message}");
        assert!(message.ends_with("(the library Comm)"), "{message}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_cannot_put_a_librarys_crate_outside_its_folder() {
    // RU-90 keeps the crate inside the library. Catches a build or search that checks only
    // the spelling of the folder and follows a link to another project's code.
    let project = with_comm(&manifest(&format!("trust-plc = '{}'", series())), "");
    let root = project.parent().expect("the folder");
    let native = root.join("comm/native");
    let outside = root.join("elsewhere");
    std::fs::rename(&native, &outside).expect("move the crate");
    std::os::unix::fs::symlink(outside, native).expect("the link");
    let message = read(&project).expect_err("outside the library").to_string();
    assert!(message.contains("in the library's own folder"), "{message}");
    assert!(message.ends_with("(the library Comm)"), "{message}");
    assert!(super::folders(&project).is_err());
}

/// RU-93's rules for a crate's families, each broken once. Catches a family that the program never runs
/// though its author wrote it, members that the build would look for in no block, and members that it does
/// not see, since another crate's attribute or a macro names them, and whose constants would read others.
#[test]
fn a_crate_whose_families_do_not_belong_together_is_refused() {
    let list = "trust_plc::families!(Sockets);\n";
    let family = sockets("");
    let client = port("members", "Client");
    let server = port("members", "Server");
    let whole = format!("{list}{family}{client}{server}");
    assert!(comm(&whole).is_ok());
    let unread = "no `impl` with `#[members(kind = Client)]` names the members";
    for (crate_root, why) in [
        (family.clone(), "`Sockets` is not listed"),
        (format!("{whole}{PIPES}"), "`Pipes` is not listed"),
        (
            format!(
                "use trust_plc::families;\n{}",
                whole.replace("trust_plc::families!", "families!")
            ),
            "`Sockets` is not listed",
        ),
        (whole.replace(&client, ""), unread),
        (
            format!(
                "use trust_plc::family::members as fields;\n{}",
                whole.replace(&client, &port("fields", "Client"))
            ),
            unread,
        ),
        (
            whole.replace(
                &client,
                &format!("macro_rules! client {{ () => {{ {client} }} }}\nclient!();\n"),
            ),
            unread,
        ),
        (list.to_string(), "`Sockets` is no block family"),
        (
            format!("trust_plc::families!(Sockets, Sockets);\n{family}"),
            "`Sockets` is listed twice",
        ),
        (
            format!("{list}{family}mod two {{ {family} }}\n"),
            "the type `Sockets` is another block family's",
        ),
        (
            format!(
                "trust_plc::families!(Sockets, Others);\n{family}{}",
                family.replace("pub struct Sockets", "pub struct Others")
            ),
            "the name \"sockets\" is another block family's",
        ),
        (
            format!("{list}use tcp::Sockets;\nmod tcp {{ {family} }}\n"),
            "lies in the module `tcp`, which is not public",
        ),
        (
            format!("{whole}{}", port("members", "Udp")),
            "`Udp` is no kind of `Sockets`, which has the kinds Client, Server",
        ),
        (
            whole.replace(&client, &client.replace("Sockets", "Pipes")),
            "`Pipes` is no block family",
        ),
        (
            format!("{whole}{client}"),
            "another `impl` names the members of `Client`",
        ),
    ] {
        let message = comm(&crate_root).expect_err(why);
        assert!(message.contains(why), "{why}: {message}");
        assert_eq!(message.lines().count(), 1, "{why}: {message}");
        assert!(message.contains("RU-93"), "{message}");
    }
}

/// RU-90: a library's crate holds block families alone, and a project's crate none: the build reads
/// neither from the other's. Catches a block of either whose code is left out without a word.
#[test]
fn a_crate_declares_what_its_place_allows() {
    let message = comm("#[trust_function(name = \"HALF\")]\n#[budget(\"2us\")]\npub fn half(_cx: &mut Cx, a: i32) -> Result<i32, Fault> { Ok(a / 2) }\n")
        .expect_err("a Rust POU");
    assert!(
        message.contains("HALF is declared for Structured Text"),
        "{message}"
    );

    let project = trust_test_support::unique_temp_path("library-crates");
    let root = format!("{ROOT}trust_plc::families!(Sockets);\n{}", sockets(""));
    let sdk = format!("trust-plc = \"={VERSION}\"");
    write(
        &project,
        &[
            ("rust/Cargo.toml", &manifest(&sdk)),
            ("rust/src/lib.rs", &root),
        ],
    );
    let refused = super::rust_pous::read(&project).expect_err("a family");
    let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
    // The type stands on the eighth line: two lines of the root, the list and four attributes before it.
    assert_eq!(
        refused,
        ["rust/src/lib.rs:8:1: `Sockets` is a block family, which only a library's crate declares \
          (specification 48 RU-90)"]
    );
}

/// RU-06: `families!` is the SDK's by its path, and a crate may have a macro of its own by that name.
/// Catches a project that no longer builds because the SDK got a macro which it does not use.
#[test]
fn a_macro_of_the_project_s_own_is_no_list_of_families() {
    let project = trust_test_support::unique_temp_path("library-crates");
    let root = format!(
        "{ROOT}macro_rules! families {{ ($name:ident) => {{ pub const $name: u8 = 1; }}; }}\n\
         families!(PUMPS);\n"
    );
    let sdk = format!("trust-plc = \"={VERSION}\"");
    write(
        &project,
        &[
            ("rust/Cargo.toml", &manifest(&sdk)),
            ("rust/src/lib.rs", &root),
        ],
    );
    let read = super::rust_pous::read(&project).expect("the crate is read");
    assert!(read.is_some());
}

/// RU-44: a message names a library's file by its place in the project, or by its whole path with `/` when
/// the library lies elsewhere, on Windows too, whose canonical paths begin with `\\?\`. Catches a place
/// that no editor opens, and a library inside the project named by a path of this computer because the
/// project's folder was given as a relative one. RU-93: `trust-runtime run` names a source by its whole
/// path. Catches a run that refuses a library's own block for another's.
#[test]
fn a_library_s_files_are_named_as_the_project_finds_them() {
    let label = |file: &str| super::rust_pous::label(Path::new("/work/line"), Path::new(file));
    assert_eq!(
        label("/work/line/libraries/comm/native"),
        "libraries/comm/native"
    );
    assert_eq!(label("/work/comm/native"), "/work/comm/native");
    assert_eq!(label(r"\\?\C:\work\comm\native"), "C:/work/comm/native");
    assert_eq!(label(r"\\?\UNC\server\share\comm"), "//server/share/comm");

    let folder = trust_test_support::unique_temp_path("library-crates");
    let sdk = manifest(&format!("trust-plc = \"{}\"", series()));
    write(
        &folder,
        &[
            (
                "line/trust-lsp.toml",
                "[dependencies]\nComm = \"libraries/comm\"\n",
            ),
            ("line/src/main.st", ""),
            ("line/libraries/comm/src/comm.st", ""),
            (
                "line/libraries/comm/trust-lsp.toml",
                "[native]\ncrate = \"native\"\n",
            ),
            ("line/libraries/comm/native/Cargo.toml", &sdk),
            ("line/libraries/comm/native/src/lib.rs", ROOT),
        ],
    );
    let crates = read(&folder.join("line/src/..")).expect("the crate is read");
    let [comm] = crates.as_slice() else {
        panic!("one crate: {crates:?}");
    };
    assert_eq!(comm.label, "libraries/comm/native");
    assert_eq!(comm.sources_label(), "libraries/comm/src");

    // Its own files, by the names that a build of the project and a development run give them.
    let whole = |file: &str| folder.join("line").join(file).display().to_string();
    let own = "libraries/comm/src/comm.st";
    assert!(comm.holds(own));
    assert!(comm.holds(&whole(own)));
    for other in ["src/main.st", "libraries/comm/src2/comm.st"] {
        assert!(!comm.holds(other), "{other}");
        assert!(!comm.holds(&whole(other)), "{other}");
    }
}
