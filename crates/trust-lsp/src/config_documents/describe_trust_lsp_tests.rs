//! The hover of a key in `trust-lsp.toml` (specification 14 §6.6.12, specification 25 §12.2): its
//! full name, the kind of value it takes, whether the file must give it, and its description. Each
//! expected text is the language server's description of the setting, written out by hand from the
//! code that reads the setting; each kind and requirement follows from the type that the setting
//! is read into.

use std::sync::LazyLock;

use serde_json::Value;

use super::describe;

static SCHEMA: LazyLock<Value> =
    LazyLock::new(crate::config_documents::settings_file::settings_file_schema);

/// The hover of `path` as its reader sees it: its paragraphs, each with its line breaks read as
/// spaces, as Markdown shows them.
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| {
        hover
            .split("\n\n")
            .map(|paragraph| paragraph.split('\n').collect::<Vec<_>>().join(" "))
            .collect()
    })
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// A package's settings in `[dependencies]` are named below the name that the user gives the
/// package, which has no hover itself, and `[dependencies]` says that a package is a folder's text
/// or a table. Wrong behaviour caught: a package's `path` or `tag` without a hover, a hover on the
/// user's own package name as if it were a setting, or one for a key that a package does not take.
#[test]
fn a_packages_settings_are_named_below_the_name_that_the_user_gives_it() {
    assert_eq!(
        hover(&["dependencies"]),
        shows(&[
            "**`dependencies`** · table of names and texts or sections · optional",
            "The truST packages that this project uses, each under a name that you choose: a \
             folder, such as `MyLib = \"../my_lib\"`, or a table, such as \
             `MyLib = { path = \"../my_lib\", version = \"1.0.0\" }` or \
             `MyLib = { git = \"https://example.com/my_lib.git\", tag = \"v1.0.0\" }`. The editor \
             indexes each package, and the packages that it uses, as a library, and \
             `trust-runtime build` compiles the sources of a package given by `path` with the \
             project's.",
        ])
    );
    assert_eq!(
        hover(&["dependencies", "MyLib", "path"]),
        shows(&[
            "**`dependencies.MyLib.path`** · text · optional",
            "The package's folder, relative to this file's folder. A dependency gives `path` or \
             `git`, not both (`L005`).",
        ])
    );
    assert_eq!(
        hover(&["dependencies", "Pumps", "tag"]),
        shows(&[
            "**`dependencies.Pumps.tag`** · text · optional",
            "The git tag to use."
        ])
    );
    assert_eq!(hover(&["dependencies", "MyLib"]), None);
    assert_eq!(hover(&["dependencies", "MyLib", "folder"]), None);
}

/// `[project] stdlib` takes a profile's name or a list of names, and its hover says that it
/// changes only what the editor offers and what a vendor's profile chooses when it is absent.
/// Wrong behaviour caught: `stdlib` shown as text only, though the language server reads a list of
/// names too, or a hover that lets the user think that the setting forbids calls.
#[test]
fn the_standard_functions_offered_are_a_profile_or_a_list_of_names() {
    assert_eq!(
        hover(&["project", "stdlib"]),
        shows(&[
            "**`project.stdlib`** · text or list of texts · optional",
            "The standard functions and function blocks that the editor offers in completion and \
             hover: `\"full\"`, all of them; `\"iec\"`, those of IEC 61131-3; `\"none\"`, none; \
             or a list of names, such as `[\"TON\", \"CTU\"]`. It changes no check: the program \
             may call every standard function.",
            "Absent, or `\"full\"`, while `vendor_profile` names a vendor, such as `codesys` or \
             `siemens`: the IEC ones. An unknown name warns (`C002`) and counts as `\"full\"`.",
        ])
    );
}

/// A `[[targets]]` entry must give its `name`, a `[[libraries]]` entry its `path` but not its
/// `name`, and a library's dependency in table form its `name`, each named below its list. Wrong
/// behaviour caught: a library's `name` called required, though the language server names the
/// library after its folder without one, or a target's settings described as changing truST's
/// build, which reads none of them.
#[test]
fn the_entries_of_the_lists_say_which_keys_they_must_give() {
    assert_eq!(
        hover(&["targets", "name"]),
        shows(&[
            "**`targets[].name`** · text · required",
            "The target's name. An entry whose name is blank, or one that an earlier entry has, \
             in any case, is ignored.",
        ])
    );
    assert_eq!(
        hover(&["targets"]),
        shows(&[
            "**`targets`** · list of sections · optional",
            "Named target profiles, which the `trust-lsp.projectInfo` command reports with the \
             `[build]` settings, for a tool to choose a toolchain. truST's own build does not use \
             them.",
        ])
    );
    assert_eq!(
        hover(&["libraries", "name"]),
        shows(&[
            "**`libraries[].name`** · text · optional",
            "The library's name, by which another library's `dependencies` name it. Absent: the \
             name of its folder.",
        ])
    );
    assert_eq!(
        hover(&["libraries", "path"]),
        shows(&[
            "**`libraries[].path`** · text · required",
            "The library's folder, relative to this file's folder. The editor indexes its `.st` \
             and `.pou` files and reports no unused-symbol warnings for them.",
        ])
    );
    assert_eq!(
        hover(&["libraries", "dependencies", "name"]),
        shows(&[
            "**`libraries[].dependencies[].name`** · text · required",
            "The name of the library that is used.",
        ])
    );
}

/// `[package] version`, which a package's own file gives, is optional, and the runtime's token is
/// described as plain text in the file; a key that the file does not accept has no hover. Wrong
/// behaviour caught: a package's version called required, though a package without one is used,
/// a hover that hides how the token is kept, or one for a misspelt key.
#[test]
fn a_packages_version_and_the_runtimes_token_say_how_they_are_used() {
    assert_eq!(
        hover(&["package", "version"]),
        shows(&[
            "**`package.version`** · text · optional",
            "The package's version, which a project's `[dependencies]` entry may require: the \
             editor reports another version (`L002`), and `trust-runtime build` refuses it.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "control_auth_token"]),
        shows(&[
            "**`runtime.control_auth_token`** · text · optional",
            "The token that the editor sends with its requests to the runtime at \
             `control_endpoint`. The file holds it as plain text: keep it out of a repository \
             that others read.",
        ])
    );
    assert_eq!(
        hover(&["indexing", "evict_to_percent"]),
        shows(&[
            "**`indexing.evict_to_percent`** · whole number · optional",
            "The share of `memory_budget_mb`, in percent, that the memory for the files that are \
             not open is brought down to when it exceeds the budget: 1 to 100; a value outside \
             warns (`C003`) and counts as the nearest of them. Only the main project's value \
             holds. Absent: 80.",
        ])
    );
    assert_eq!(hover(&["runtime", "control_token"]), None);
    assert_eq!(hover(&["projekt", "stdlib"]), None);
}

/// The runtime's keys of the file are described by the runtime: `[build] debug` and `[signing]
/// key`, which only the runtime reads, and `[signing]`, a section that only it reads. A section or
/// key that both read, `[build]` and `[project] vendor_profile`, shows the language server's
/// description, then the runtime's. Wrong behaviour caught: a key that the build reads without a
/// hover, or a key that both read described by one reader alone, which hides what the other does
/// with it, such as the rules that the build compiles a CODESYS project with.
#[test]
fn the_runtimes_keys_say_what_the_build_does_with_them() {
    assert_eq!(
        hover(&["build", "debug"]),
        shows(&[
            "**`build.debug`** · `true` or `false` · optional",
            "Whether `trust-runtime build` compiles a debug image, with the debugger's hooks at \
             each statement, or, for `false`, a release image without them; `trust-dev test` and \
             `trust-runtime bench` compile as it chooses. Absent: `true`.",
        ])
    );
    assert_eq!(
        hover(&["signing"]),
        shows(&[
            "**`signing`** · section · optional",
            "The key that the tools sign the project's program images with.",
        ])
    );
    assert_eq!(
        hover(&["signing", "key"]),
        shows(&[
            "**`signing.key`** · text · optional",
            "The file of the project's signing key, relative to the project folder, that the \
             tools sign the project's program images with: an Ed25519 key in PKCS#8 PEM, alone \
             or with an SLH-DSA-SHA2-128s key in PKCS#8 PEM, which they then sign with too. The \
             file must exist. Absent: the user's own key in truST's configuration folder, which \
             the first signing creates.",
        ])
    );
    assert_eq!(
        hover(&["build"]),
        shows(&[
            "**`build`** · section · optional",
            "How the language server resolves the project's dependencies, and build settings \
             that the `trust-lsp.projectInfo` command reports to tools.",
            "How `trust-runtime build` compiles the project's program image: with the debugger's \
             hooks or without, and with the text of the sources or without.",
        ])
    );
    assert_eq!(
        hover(&["project", "vendor_profile"]),
        shows(&[
            "**`project.vendor_profile`** · text · optional",
            "The PLC whose dialect the project follows: `codesys`, `beckhoff`, `twincat`, \
             `siemens`, `mitsubishi`, `gxworks3` or `iec`, in any case. In the editor, \
             `codesys`, `beckhoff` and `twincat` choose CODESYS's language rules for the checks, \
             and the others IEC 61131-3's; the name also chooses the formatter's style, the \
             default warnings (`siemens` switches `W004` and `W005` off) and the standard \
             functions offered (`stdlib`).",
            "Absent: IEC 61131-3, with no style or warnings of a vendor. An unknown name warns \
             (`C006`) and keeps IEC 61131-3 in the editor.",
            "The rules that `trust-runtime build` compiles the program with, and that the \
             runtime, the debugger and the runtime's web IDE take: CODESYS's language and \
             conversion rules for `codesys`, `beckhoff` and `twincat`; IEC 61131-3's for `iec`, \
             `siemens`, `mitsubishi` and `gxworks3`, and when the name is absent or empty. Another \
             name is refused, with the names that it may take, by `trust-runtime`, \
             `trust-dev test`, a debug session and `trust-harness --project`.",
        ])
    );
}
