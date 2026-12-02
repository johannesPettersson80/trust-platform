//! The projects of a workspace folder (specification 14 §7.6): every folder that holds a project
//! config is a project, a file belongs to the deepest project folder that holds it, and each
//! project is analyzed on its own (§10.2), seeing its library folders but no other project.

use super::*;
use crate::handlers::workspace::opens_an_unseen_project;
use tower_lsp::lsp_types::{NumberOrString, Url};

/// Line A's program, whose pump the line's own file declares.
const LINE_A_MAIN: &str = "
PROGRAM Main
VAR
    pump : FB_Pump;
END_VAR
pump(run := TRUE);
END_PROGRAM
";

/// Line A's pump, which uses the shared library's `FB_Limit`.
const LINE_A_PUMP: &str = "
FUNCTION_BLOCK FB_Pump
VAR_INPUT
    run : BOOL;
END_VAR
VAR
    limit : FB_Limit;
END_VAR
limit(value := 1);
END_FUNCTION_BLOCK
";

/// Line B's program, with the same name as line A's.
const LINE_B_MAIN: &str = "
PROGRAM Main
VAR
    valve : FB_Valve;
END_VAR
valve(open := TRUE);
END_PROGRAM
";

const LINE_B_VALVE: &str = "
FUNCTION_BLOCK FB_Valve
VAR_INPUT
    open : BOOL;
END_VAR
END_FUNCTION_BLOCK
";

/// The shared library, which line A names and line B does not.
const LIMIT: &str = "
FUNCTION_BLOCK FB_Limit
VAR_INPUT
    value : INT;
END_VAR
END_FUNCTION_BLOCK
";

const LINE_A_CONFIG: &str = "[[libraries]]\nname = \"shared\"\npath = \"../shared\"\n";

/// A folder of two lines and a shared library; each line is a project when `configs`.
fn plant(name: &str, configs: bool) -> PathBuf {
    let base = temp_dir(name);
    let mut files = vec![
        ("line_a/src/Main.st", LINE_A_MAIN),
        ("line_a/src/Pump.st", LINE_A_PUMP),
        ("line_b/src/Main.st", LINE_B_MAIN),
        ("line_b/src/Valve.st", LINE_B_VALVE),
        ("shared/Limit.st", LIMIT),
    ];
    if configs {
        files.push(("line_a/trust-lsp.toml", LINE_A_CONFIG));
        files.push(("line_b/trust-lsp.toml", ""));
    }
    for (path, text) in files {
        let file = base.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        std::fs::write(&file, text).expect("write a file");
    }
    base
}

/// A fresh server state with `root` as its only workspace folder, indexed as the language server
/// loads one.
async fn index_folder(root: &std::path::Path) -> ServerState {
    let state = ServerState::new();
    state.set_workspace_folders(vec![Url::from_directory_path(root).expect("root uri")]);
    index_workspace(&test_client(), &state).await;
    state.mark_index_first_pass_done();
    state
}

/// The indexed document whose path ends with `suffix`.
fn document(state: &ServerState, suffix: &str) -> crate::state::Document {
    state
        .documents()
        .into_iter()
        .find(|doc| doc.uri.path().ends_with(suffix))
        .unwrap_or_else(|| panic!("no indexed document ends with {suffix}"))
}

/// The diagnostics of the document `suffix` as `code: message`.
fn diagnostics(state: &ServerState, suffix: &str) -> Vec<String> {
    let doc = document(state, suffix);
    super::diagnostics::collect_diagnostics_with_ticket(
        state,
        &doc.uri,
        &doc.content,
        doc.file_id,
        None,
    )
    .into_iter()
    .map(|diagnostic| {
        let code = match diagnostic.code {
            Some(NumberOrString::String(code)) => code,
            _ => String::new(),
        };
        format!("{code}: {}", diagnostic.message)
    })
    .collect()
}

fn errors(state: &ServerState, suffix: &str) -> Vec<String> {
    diagnostics(state, suffix)
        .into_iter()
        .filter(|line| line.starts_with('E'))
        .collect()
}

/// Catches nested project configs ignored, the G276 finding: a folder of several projects was one
/// project, and every `PROGRAM Main` collided with the others'. Without the lines' configs the
/// folder is one project and the programs collide (E104); with them neither line has an error.
#[tokio::test]
async fn each_project_of_a_folder_is_analyzed_on_its_own() {
    let one = index_folder(&plant("nested-projects-one", false)).await;
    assert!(
        errors(&one, "line_a/src/Main.st")
            .iter()
            .any(|error| error.starts_with("E104")),
        "without the lines' configs the folder is one project: {:?}",
        errors(&one, "line_a/src/Main.st")
    );

    let state = index_folder(&plant("nested-projects-two", true)).await;
    for file in [
        "line_a/src/Main.st",
        "line_a/src/Pump.st",
        "line_b/src/Main.st",
        "line_b/src/Valve.st",
    ] {
        assert!(
            errors(&state, file).is_empty(),
            "{file} resolves every name it writes in its own project: {:?}",
            errors(&state, file)
        );
    }
}

/// Catches a project that sees a neighbour's files or misses its library folder: line A's pump
/// finds the shared `FB_Limit` through line A's `[[libraries]]`, while the declarations completion
/// reads in line B hold nothing of line A or of the library, which line B does not name.
#[tokio::test]
async fn a_project_sees_its_library_folder_and_not_its_neighbour() {
    let state = index_folder(&plant("nested-projects-library", true)).await;
    assert!(
        errors(&state, "line_a/src/Pump.st").is_empty(),
        "{:?}",
        errors(&state, "line_a/src/Pump.st")
    );
    let line_b = document(&state, "line_b/src/Main.st");
    let reachable: Vec<String> = state.with_database(|db| {
        db.file_symbols_with_every_declaration(line_b.file_id)
            .iter()
            .map(|symbol| symbol.name.to_string())
            .collect()
    });
    for other in ["FB_Pump", "FB_Limit"] {
        assert!(
            !reachable.iter().any(|name| name == other),
            "completion in line B offers nothing of line A or the library: '{other}' in \
             {reachable:?}"
        );
    }
}

/// Catches a file's configuration taken from the workspace folder instead of its own project, and
/// a file opened after indexing that is analyzed outside its project: line B's file reads line
/// B's configuration, and a new file in line A finds line A's pump.
#[tokio::test]
async fn a_file_follows_its_own_project_also_when_opened_later() {
    let base = plant("nested-projects-open", true);
    let state = index_folder(&base).await;
    let line_b = document(&state, "line_b/src/Main.st");
    let config = state
        .workspace_config_for_uri(&line_b.uri)
        .expect("line B's configuration");
    assert_eq!(
        config.root.canonicalize().expect("line B"),
        base.join("line_b").canonicalize().expect("line B")
    );

    let new_file = base.join("line_a/src/Second.st");
    let text =
        "PROGRAM Second\nVAR\n    pump : FB_Pump;\nEND_VAR\npump(run := FALSE);\nEND_PROGRAM\n";
    std::fs::write(&new_file, text).expect("write the new file");
    let uri = Url::from_file_path(&new_file).expect("the new file's uri");
    state.open_document(uri, 1, text.to_string());
    assert!(
        errors(&state, "line_a/src/Second.st").is_empty(),
        "a file opened later is analyzed in its project: {:?}",
        errors(&state, "line_a/src/Second.st")
    );
}

/// Catches a file opened from another folder analyzed on its own (§7.2.1 with §7.6): it belongs,
/// while it is open, to the root project of the first workspace folder, so its program collides
/// with that project's program of the same name, as it collided with the one project before a
/// folder held several; and it joins no nested project, so its `Main` meets neither line's.
#[tokio::test]
async fn a_file_from_another_folder_belongs_to_the_first_folders_root_project() {
    let base = plant("nested-projects-elsewhere-root", true);
    std::fs::write(base.join("Shared.st"), "PROGRAM Shared\nEND_PROGRAM\n")
        .expect("the root's program");
    let state = index_folder(&base).await;
    let file = temp_dir("nested-projects-elsewhere").join("Outside.st");
    let text = "PROGRAM Shared\nEND_PROGRAM\n\nPROGRAM Main\nEND_PROGRAM\n";
    std::fs::write(&file, text).expect("the file from elsewhere");
    let uri = Url::from_file_path(&file).expect("its uri");
    state.open_document(uri, 1, text.to_string());
    let outside = errors(&state, "/Outside.st");
    assert!(
        outside
            .iter()
            .any(|error| error.starts_with("E104") && error.contains("Shared")),
        "the file from elsewhere is in the root project while open: {outside:?}"
    );
    assert!(
        !outside.iter().any(|error| error.contains("Main")),
        "it joins no nested project: {outside:?}"
    );
}

/// Specification 14 §7.6: a folder inside a project that the project names as a dependency is the
/// project's library, though it holds its own manifest, as a package does. The package's file is
/// library surface: it warns about none of its function blocks, `FB_Spare` included, which nothing
/// uses. Catches the package made a project of its own by its manifest (G377), where its every
/// function block warned as unused, plant_demo's `Hmi.Display` among them. The program still finds
/// the package's `FB_Limit`, as it did before.
#[tokio::test]
async fn a_dependency_package_inside_the_project_is_its_library() {
    let base = temp_dir("nested-projects-in-tree-package");
    for (path, text) in [
        (
            "trust-lsp.toml",
            "[project]\ninclude_paths = [\"src\"]\n\n[dependencies]\nPkg = { path = \"packages/pkg\", version = \"0.1.0\" }\n",
        ),
        (
            "packages/pkg/trust-lsp.toml",
            "[package]\nversion = \"0.1.0\"\n\n[project]\ninclude_paths = [\"src\"]\n",
        ),
        (
            "packages/pkg/src/Limit.st",
            "FUNCTION_BLOCK FB_Limit\nVAR_INPUT\n    value : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\n\nFUNCTION_BLOCK FB_Spare\nEND_FUNCTION_BLOCK\n",
        ),
        ("src/Main.st", "PROGRAM Main\nVAR\n    limit : FB_Limit;\nEND_VAR\nlimit(value := 1);\nEND_PROGRAM\n"),
    ] {
        let file = base.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        std::fs::write(&file, text).expect("write a file");
    }
    let state = index_folder(&base).await;
    assert!(
        errors(&state, "src/Main.st").is_empty(),
        "the program finds the package's block: {:?}",
        errors(&state, "src/Main.st")
    );
    let package = diagnostics(&state, "packages/pkg/src/Limit.st");
    assert!(
        package.iter().all(|line| !line.starts_with("W009")),
        "the package's blocks are library surface: {package:?}"
    );
}

/// Writes `files` under a fresh folder named `name` and gives it back.
fn layout(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let base = temp_dir(name);
    for (path, text) in files {
        let file = base.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        std::fs::write(&file, text).expect("write a file");
    }
    base
}

/// The `[package]` manifest of a library.
const PACKAGE_MANIFEST: &str =
    "[package]\nversion = \"0.1.0\"\n\n[project]\ninclude_paths = [\"src\"]\n";

/// Specification 14 §7.6: only the library folder that the project names is its library. A
/// project nested below that folder, `libs/plant/examples/line`, is a project of its own again,
/// so its `PROGRAM Main` and the project's own do not collide. Catches a rule that swallows every
/// project below a named library folder into the project, which then reports E104 for `Main`.
#[tokio::test]
async fn a_project_below_an_in_tree_library_is_still_its_own() {
    let base = layout(
        "nested-projects-below-library",
        &[
            (
                "trust-lsp.toml",
                "[project]\ninclude_paths = [\"src\"]\n\n[[libraries]]\nname = \"plant\"\npath = \"libs/plant\"\n",
            ),
            ("src/Plant.st", "PROGRAM Main\nEND_PROGRAM\n"),
            ("libs/plant/trust-lsp.toml", PACKAGE_MANIFEST),
            ("libs/plant/src/Valve.st", "FUNCTION_BLOCK FB_Valve\nEND_FUNCTION_BLOCK\n"),
            ("libs/plant/examples/line/trust-lsp.toml", ""),
            ("libs/plant/examples/line/src/Main.st", "PROGRAM Main\nEND_PROGRAM\n"),
        ],
    );
    let state = index_folder(&base).await;
    assert!(
        errors(&state, "src/Plant.st")
            .iter()
            .chain(&errors(&state, "examples/line/src/Main.st"))
            .all(|line| !line.starts_with("E104")),
        "the line below the library is a project of its own: {:?} {:?}",
        errors(&state, "src/Plant.st"),
        errors(&state, "examples/line/src/Main.st")
    );
    let library = diagnostics(&state, "libs/plant/src/Valve.st");
    assert!(
        library.iter().all(|line| !line.starts_with("W009")),
        "the named `[[libraries]]` folder is library surface: {library:?}"
    );
}

/// Specification 14 §7.6: a library that a project names but does not hold, `../shared` beside
/// `app`, stays a project of its own, as it was: its `PROGRAM Main` and the workspace root's do not
/// collide. Catches a rule that also takes a library outside the naming project out of the
/// projects, which puts its files into the root project.
#[tokio::test]
async fn a_shared_library_beside_the_project_that_names_it_stays_its_own() {
    let base = layout(
        "nested-projects-shared-beside",
        &[
            ("trust-lsp.toml", "[project]\ninclude_paths = [\"src\"]\n"),
            ("src/Root.st", "PROGRAM Main\nEND_PROGRAM\n"),
            (
                "app/trust-lsp.toml",
                "[project]\ninclude_paths = [\"src\"]\n\n[dependencies]\nShared = { path = \"../shared\", version = \"0.1.0\" }\n",
            ),
            ("app/src/Cell.st", "PROGRAM Cell\nEND_PROGRAM\n"),
            ("shared/trust-lsp.toml", PACKAGE_MANIFEST),
            ("shared/src/Main.st", "PROGRAM Main\nEND_PROGRAM\n"),
        ],
    );
    let state = index_folder(&base).await;
    assert!(
        errors(&state, "src/Root.st")
            .iter()
            .chain(&errors(&state, "shared/src/Main.st"))
            .all(|line| !line.starts_with("E104")),
        "the shared library beside app is a project of its own: {:?} {:?}",
        errors(&state, "src/Root.st"),
        errors(&state, "shared/src/Main.st")
    );
}

/// Specification 14 §7.6: a project folder made after the indexing, whose config file no watcher
/// event reported, forms when one of its documents opens. The document declares `PROGRAM Main`, as
/// the workspace folder's own project does: judged in the root project it collides with that `Main`
/// (E104); its open asks for an index pass, after which it is judged in its own project and asks
/// for no further pass. Catches a server that forms projects only from watcher events, which leaves
/// a folder unformed when the watcher misses a file written into a new folder (W54: the snippet
/// test's folder stayed in the root project for 30 s), and a check that asks for a pass at every
/// open.
#[tokio::test]
async fn a_project_folder_that_no_watcher_event_reported_forms_when_its_document_opens() {
    const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";
    let base = layout("nested-projects-unseen", &[("Main.st", MAIN)]);
    let state = index_folder(&base).await;
    let folder = base.join("snippets").join("expanded");
    std::fs::create_dir_all(&folder).expect("the folder");
    std::fs::write(folder.join("trust-lsp.toml"), "[project]\n").expect("its config");
    let source = folder.join("Expanded.st");
    std::fs::write(&source, MAIN).expect("its source");
    let uri = Url::from_file_path(&source).expect("its uri");
    state.open_document(uri.clone(), 1, MAIN.to_string());
    let first = errors(&state, "snippets/expanded/Expanded.st");
    assert!(
        first.iter().any(|line| line.starts_with("E104")),
        "judged in the root project first: {first:?}"
    );
    assert!(
        opens_an_unseen_project(&state, &uri),
        "the open asks for an index pass"
    );

    index_workspace(&test_client(), &state).await;
    let after = errors(&state, "snippets/expanded/Expanded.st");
    assert!(
        after.iter().all(|line| !line.starts_with("E104")),
        "judged in its own project after the pass: {after:?}"
    );
    assert!(
        !opens_an_unseen_project(&state, &uri),
        "and it asks for no further pass"
    );
}

/// Specification 14 §7.6: a library folder that its project names asks for no index pass when one
/// of its documents opens, though it holds a config file, as a package holds its manifest: the
/// indexing makes it no project (G377), so the open finds nothing unseen, nor does the open of a
/// file of the project itself. Catches a check that ignores the library rule and indexes the
/// workspace again at every open of a package's file.
#[tokio::test]
async fn a_library_folder_that_its_project_names_asks_for_no_index_pass() {
    let base = layout(
        "nested-projects-library-open",
        &[
            (
                "trust-lsp.toml",
                "[project]\ninclude_paths = [\"src\"]\n\n[dependencies]\nPkg = { path = \"pkg\", version = \"0.1.0\" }\n",
            ),
            ("src/Main.st", "PROGRAM Main\nEND_PROGRAM\n"),
            ("pkg/trust-lsp.toml", PACKAGE_MANIFEST),
            ("pkg/src/Valve.st", "FUNCTION_BLOCK FB_Valve\nEND_FUNCTION_BLOCK\n"),
        ],
    );
    let state = index_folder(&base).await;
    for file in ["pkg/src/Valve.st", "src/Main.st"] {
        let doc = document(&state, file);
        state.open_document(doc.uri.clone(), 1, doc.content.clone());
        assert!(
            !opens_an_unseen_project(&state, &doc.uri),
            "{file} asks for no index pass"
        );
    }
}

/// Specification 14 §7.6: a nested project whose config file is removed without a watcher event is
/// no project from the index pass that its document's open asks for. Judged in its own project,
/// `line/Line.st`'s `PROGRAM Main` is clean; once its config file is gone, the open asks for a
/// pass, after which the file is judged in the root project beside the root's `Main` (E104), and it
/// asks for no further pass. Catches a server that keeps a removed project until an event or a
/// restart.
#[tokio::test]
async fn a_project_folder_whose_config_file_left_without_an_event_is_no_project_from_its_documents_open(
) {
    const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";
    let base = layout(
        "nested-projects-config-removed",
        &[
            ("Main.st", MAIN),
            ("line/trust-lsp.toml", "[project]\n"),
            ("line/Line.st", MAIN),
        ],
    );
    let state = index_folder(&base).await;
    let first = errors(&state, "line/Line.st");
    assert!(
        first.iter().all(|line| !line.starts_with("E104")),
        "its own project first: {first:?}"
    );
    std::fs::remove_file(base.join("line").join("trust-lsp.toml")).expect("remove its config");
    let doc = document(&state, "line/Line.st");
    state.open_document(doc.uri.clone(), 1, doc.content.clone());
    assert!(
        opens_an_unseen_project(&state, &doc.uri),
        "the open asks for an index pass"
    );

    index_workspace(&test_client(), &state).await;
    let after = errors(&state, "line/Line.st");
    assert!(
        after.iter().any(|line| line.starts_with("E104")),
        "judged in the root project after the pass: {after:?}"
    );
    assert!(
        !opens_an_unseen_project(&state, &doc.uri),
        "and it asks for no further pass"
    );
}

/// Specification 14 §7.6 and §7.2.1: a file opened from outside every workspace folder is in no
/// project folder of the workspace, so its open asks for no index pass, though its own folder holds
/// a config file. Catches a check that asks for a pass at every open of such a file.
#[tokio::test]
async fn a_document_outside_every_workspace_folder_asks_for_no_index_pass() {
    let base = layout(
        "nested-projects-outside-root",
        &[("Main.st", "PROGRAM Main\nEND_PROGRAM\n")],
    );
    let outside = layout(
        "nested-projects-outside-file",
        &[
            ("trust-lsp.toml", "[project]\n"),
            ("Other.st", "PROGRAM Other\nEND_PROGRAM\n"),
        ],
    );
    let state = index_folder(&base).await;
    let uri = Url::from_file_path(outside.join("Other.st")).expect("a file uri");
    state.open_document(uri.clone(), 1, "PROGRAM Other\nEND_PROGRAM\n".to_string());
    assert!(!opens_an_unseen_project(&state, &uri));
}

/// Specification 14 §7.6: the indexing searches no folder through a symbolic link, so it forms no
/// project in a linked folder that holds a config file, and a document opened there asks for no
/// index pass, before and after one: the check stops at the link as the indexing does. Catches a
/// check that follows the link, finds a project that the indexing never forms and asks for a pass
/// at every open.
#[cfg(unix)]
#[tokio::test]
async fn a_linked_folder_with_a_config_file_asks_for_no_index_pass() {
    let target = layout(
        "nested-projects-link-target",
        &[
            ("trust-lsp.toml", "[project]\n"),
            ("Linked.st", "PROGRAM Linked\nEND_PROGRAM\n"),
        ],
    );
    let base = layout(
        "nested-projects-link-root",
        &[("Main.st", "PROGRAM Main\nEND_PROGRAM\n")],
    );
    std::os::unix::fs::symlink(&target, base.join("linked")).expect("a link");
    let state = index_folder(&base).await;
    let uri = Url::from_file_path(base.join("linked").join("Linked.st")).expect("a file uri");
    state.open_document(uri.clone(), 1, "PROGRAM Linked\nEND_PROGRAM\n".to_string());
    assert!(
        !opens_an_unseen_project(&state, &uri),
        "no pass for a linked folder"
    );
    index_workspace(&test_client(), &state).await;
    assert!(!opens_an_unseen_project(&state, &uri), "nor after one");
}
