//! The hover of a key in `trust-lsp.toml` (specification 14 §6.6.12, specification 25 §12.2), in
//! the layout that it gives: its full name, the kind of value it takes, whether the file must give
//! it, and its description without its default; the values of a setting of fixed choices, each with
//! what it means; the settings of a section, one line each; and the default on a line of its own.
//! Each expected text is the language server's description of the setting, written out by hand from
//! the code that reads the setting, and each value's meaning from the list of the setting's values
//! beside its check; each kind and requirement follows from the type that the setting is read into.

use std::sync::LazyLock;

use serde_json::Value;

use super::{as_read, describe};

static SCHEMA: LazyLock<Value> =
    LazyLock::new(crate::config_documents::settings_file::settings_file_schema);

/// The hover of `path` as its reader sees it ([`as_read`]).
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| as_read(&hover))
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// A package's settings in `[dependencies]` are named below the name that the user gives the
/// package, whose own hover lists them, and `[dependencies]` says that a package is a folder's text
/// or a table. Wrong behaviour caught: a package's `path` or `tag` without a hover, the user's own
/// package name without the settings that it takes, or a hover for a key that a package does not
/// take.
#[test]
fn a_packages_settings_are_named_below_the_name_that_the_user_gives_it() {
    assert_eq!(
        hover(&["dependencies"]),
        shows(&[
            "**`dependencies`** · table of names and texts or sections · optional",
            "The truST packages that this project uses, each under a name that you choose: a \
             folder, such as `MyLib = \"../my_lib\"`, or a table, such as `MyLib = { path = \
             \"../my_lib\", version = \"1.0.0\" }` or `MyLib = { git = \
             \"https://example.com/my_lib.git\", tag = \"v1.0.0\" }`. The editor indexes each \
             package, and the packages that it uses, as a library, and `trust-runtime build` \
             compiles their sources with the project's.",
            "**Settings of each entry**",
            "- **`branch`** · text: The git branch to use, at its newest commit each time the \
             language server fetches it.",
            "- **`git`** · text: The package's git repository: a URL, such as \
             `https://example.com/my_lib.git`, or a local repository.",
            "- **`path`** · text: The package's folder, relative to this file's folder.",
            "- **`rev`** · text: The git commit to use, by its hash or any name that git takes.",
            "- **`tag`** · text: The git tag to use.",
            "- **`version`** · text: The version that the package must have, its `[package] \
             version`: the editor reports another (`L002`), and `trust-runtime build` refuses it.",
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
    assert_eq!(
        hover(&["dependencies", "MyLib"]),
        shows(&[
            "**`dependencies.MyLib`** · text or section · optional",
            "**Settings**",
            "- **`branch`** · text: The git branch to use, at its newest commit each time the \
             language server fetches it.",
            "- **`git`** · text: The package's git repository: a URL, such as \
             `https://example.com/my_lib.git`, or a local repository.",
            "- **`path`** · text: The package's folder, relative to this file's folder.",
            "- **`rev`** · text: The git commit to use, by its hash or any name that git takes.",
            "- **`tag`** · text: The git tag to use.",
            "- **`version`** · text: The version that the package must have, its `[package] \
             version`: the editor reports another (`L002`), and `trust-runtime build` refuses it.",
        ])
    );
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
            "**Settings of each entry**",
            "- **`defines`** · list of texts: The target's defines.",
            "- **`flags`** · list of texts: The target's compiler flags.",
            "- **`name`** · text · required: The target's name.",
            "- **`profile`** · text: The target's build profile's name.",
        ])
    );
    assert_eq!(
        hover(&["libraries", "name"]),
        shows(&[
            "**`libraries[].name`** · text · optional",
            "The library's name, by which another library's `dependencies` name it.",
            "**Default:** the name of its folder.",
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
             holds.",
            "**Default:** `80`",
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
             `trust-runtime bench` compile as it chooses.",
            "**Default:** `true`",
        ])
    );
    assert_eq!(
        hover(&["signing"]),
        shows(&[
            "**`signing`** · section · optional",
            "The key that the tools sign the project's program images with.",
            "**Settings**",
            "- **`key`** · text: The file of the project's signing key, relative to the project \
             folder, that the tools sign the project's program images with: an Ed25519 key in \
             PKCS#8 PEM, alone or with an SLH-DSA-SHA2-128s key in PKCS#8 PEM, which they then \
             sign with too. Default: the user's own key in truST's configuration folder, which the \
             first signing creates.",
        ])
    );
    assert_eq!(
        hover(&["signing", "key"]),
        shows(&[
            "**`signing.key`** · text · optional",
            "The file of the project's signing key, relative to the project folder, that the tools \
             sign the project's program images with: an Ed25519 key in PKCS#8 PEM, alone or with \
             an SLH-DSA-SHA2-128s key in PKCS#8 PEM, which they then sign with too. The file must \
             exist.",
            "**Default:** the user's own key in truST's configuration folder, which the first \
             signing creates.",
        ])
    );
    assert_eq!(
        hover(&["build"]),
        shows(&[
            "**`build`** · section · optional",
            "How the language server resolves the project's dependencies, and build settings that \
             the `trust-lsp.projectInfo` command reports to tools.",
            "How `trust-runtime build` compiles the project's program image: with the debugger's \
             hooks or without, and with the text of the sources or without.",
            "**Settings**",
            "- **`debug`** · `true` or `false`: Whether `trust-runtime build` compiles a debug \
             image, with the debugger's hooks at each statement, or, for `false`, a release image \
             without them; `trust-dev test` and `trust-runtime bench` compile as it chooses. \
             Default: `true`.",
            "- **`defines`** · list of texts: Defines, which the `trust-lsp.projectInfo` command \
             reports for a tool's toolchain.",
            "- **`dependencies_locked`** · `true` or `false`: Whether every dependency must match \
             the lock file (`dependency_lockfile`): a `path` dependency the folder that it \
             records, and a `git` dependency without `rev`, `tag` or `branch` the commit that it \
             records (else `L006`). Default: `false`, and the language server writes the lock file \
             each time every dependency resolves.",
            "- **`dependencies_offline`** · `true` or `false`: Whether the language server stays \
             off the network for `git` dependencies: it clones, fetches and checks out nothing, uses \
             a dependency only when its copy in `.trust-lsp/deps/git` is at the commit to use (else \
             `L007`), and leaves the lock file as it is. Default: `false`.",
            "- **`dependency_lockfile`** · text: The lock file, which records the folder or git \
             commit that each dependency resolved to, relative to the project folder. Default: \
             `trust-lsp.lock`.",
            "- **`embed_source`** · `true` or `false`: Whether the program image holds the text of \
             the project's sources, so that a tool can tell which files differ from the program \
             that a runtime runs. Default: `true` for a computer, `false` for a chip, whose flash \
             the text would take.",
            "- **`flags`** · list of texts: Compiler flags, which the `trust-lsp.projectInfo` \
             command reports for a tool's toolchain.",
            "- **`profile`** · text: A build profile's name, such as `debug` or `release`, which \
             the `trust-lsp.projectInfo` command reports.",
            "- **`target`** · text: A target's name, which the `trust-lsp.projectInfo` command \
             reports for a tool to choose a toolchain.",
        ])
    );
    assert_eq!(
        hover(&["project", "vendor_profile"]),
        shows(&[
            "**`project.vendor_profile`** · text · optional",
            "The PLC whose dialect the project follows. The case does not matter. The name also \
             chooses the formatter's style and the standard functions offered (`stdlib`). An \
             unknown name warns (`C006`) and keeps IEC 61131-3 in the editor.",
            "The rules that `trust-runtime build` compiles the program with, and that the runtime, \
             the debugger and the runtime's web IDE take: those of the name, and IEC 61131-3's \
             when the name is absent or empty. Another name is refused, with the names that it may \
             take, by `trust-runtime`, `trust-dev test`, a debug session and `trust-harness \
             --project`.",
            "**Values**",
            "- **`\"beckhoff\"`**: Beckhoff TwinCAT 3, which is built on CODESYS: the same as \
             `codesys`.",
            "- **`\"codesys\"`**: CODESYS's language and conversion rules, and a formatting \
             style of 4 spaces.",
            "- **`\"gxworks3\"`**: Mitsubishi GX Works3: IEC 61131-3's rules, and a formatting \
             style of 4 spaces.",
            "- **`\"iec\"`**: IEC 61131-3's rules, without a vendor's formatting style.",
            "- **`\"mitsubishi\"`**: The same as `gxworks3`.",
            "- **`\"siemens\"`**: IEC 61131-3's rules, a formatting style of 2 spaces, and `W004` \
             and `W005` off unless `[diagnostics]` switches them on.",
            "- **`\"twincat\"`**: The same as `beckhoff`.",
            "**Default:** IEC 61131-3, with no style or warnings of a vendor.",
        ])
    );
}

/// A diagnostic's code in `[diagnostics.severity_overrides]`, a name that the user chooses, is
/// described by the severities that it may take, which the table lists for each entry
/// (specification 25 §12.2, item 3). Wrong behaviour caught: the file's own schema not giving the
/// table's entries the severities, which leaves `W003` without a hover while a schema written for a
/// test still passes.
#[test]
fn a_diagnostics_code_is_described_by_the_severities_that_it_may_take() {
    let severities = [
        "- **`\"error\"`**: Shown as an error. Also written `err`.",
        "- **`\"warning\"`**: Shown as a warning. Also written `warn`.",
        "- **`\"info\"`**: Shown as information. Also written `information`.",
        "- **`\"hint\"`**: Shown as a hint, the least of them.",
    ];
    let mut table = vec![
        "**`diagnostics.severity_overrides`** · table of names and texts · optional",
        "The severity of the diagnostics with a code, such as `W003 = \"error\"`. It holds for any \
         code, after the `warn_*` settings, so it does not bring back a warning that they switch \
         off. A blank code or an unknown severity warns (`C005`), and the entry is ignored.",
        "**Values of each entry**",
    ];
    table.extend(severities);
    assert_eq!(hover(&["diagnostics", "severity_overrides"]), shows(&table));
    let mut code = vec![
        "**`diagnostics.severity_overrides.W003`** · text · optional",
        "The severity of the diagnostics with this code. The case does not matter.",
        "**Values**",
    ];
    code.extend(severities);
    assert_eq!(
        hover(&["diagnostics", "severity_overrides", "W003"]),
        shows(&code)
    );
}
