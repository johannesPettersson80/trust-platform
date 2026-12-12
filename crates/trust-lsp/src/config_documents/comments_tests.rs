//! The comment lines of the examples' configuration files (specification 25 §12.5). The file's
//! line is the one that the specification gives; each section's line is the first sentence of the
//! description that the runtime keeps beside the section's field, worked out by hand from it:
//! `bundle` "Identifies the file format of this `runtime.toml`. It holds only ...", `resource` "The
//! resource this runtime runs: its name ...", `resource.tasks` "Task entries that the runtime
//! checks but does not apply: ...", `runtime.web` "The built-in web server: the web interface ...",
//! `runtime.mesh` "The runtime-to-runtime mesh, built on Zenoh: ...", `io` "The project's I/O:
//! ...", `io.drivers` "The project's drivers, in the multi-driver form: ..." and a driver's
//! `params` "The driver's settings, as a table. ...".

use std::fs;
use std::path::{Path, PathBuf};

use tower_lsp::lsp_types::Url;

use super::super::{file_of, ConfigFile};
use super::{first_sentence, with_comments};

const RUNTIME: &str = concat!(
    "## runtime.toml: the runtime's settings. Reference: ",
    "https://johannespettersson80.github.io/trust-platform/reference/config/runtime-toml/\n"
);

const IO: &str = concat!(
    "## io.toml: the project's I/O drivers and the safe values of its outputs. Reference: ",
    "https://johannespettersson80.github.io/trust-platform/reference/config/io-toml/\n"
);

const TRUST: &str = concat!(
    "## trust.toml: the project's Rust settings. Reference: ",
    "https://johannespettersson80.github.io/trust-platform/reference/config/trust-toml/\n"
);

/// `text` with the lines that the descriptions give, as a file named `name`.
fn commented(name: &str, text: &str) -> String {
    let uri = Url::parse(&format!("file:///plant/{name}")).expect("a URI");
    with_comments(file_of(&uri).expect("a configuration file"), name, text)
}

/// The file's line comes first, and each section's line directly above its heading, the first
/// sentence of its description without what follows it. Wrong behaviour caught: no line for the
/// file, a section without its line, the whole description or its default written, a colon kept
/// at the sentence's end, or the period inside the code span `runtime.toml` read as the end.
#[test]
fn the_file_has_its_line_and_each_section_the_first_sentence_of_its_description() {
    let text = "[bundle]\nversion = 1\n\n[resource]\nname = \"R\"\ncycle_interval_ms = 10\n\n\
                [runtime.web]\nenabled = true\n";
    let expected = format!(
        "{RUNTIME}## Identifies the file format of this `runtime.toml`.\n[bundle]\nversion = 1\n\n\
         ## The resource this runtime runs.\n[resource]\nname = \"R\"\ncycle_interval_ms = 10\n\n\
         ## The built-in web server.\n[runtime.web]\nenabled = true\n"
    );
    assert_eq!(commented("runtime.toml", text), expected);
}

/// A list of sections and a driver's `params` have their line above their first heading only, and
/// the file's line names the file's kind. Wrong behaviour caught: the line repeated above each
/// entry of a list, or a driver's `params` without its line, or with the line of another file's
/// kind.
#[test]
fn a_list_of_sections_and_a_drivers_params_have_the_line_above_their_first_heading_only() {
    let text = "[io]\nsafe_state = []\n\n[[io.drivers]]\nname = \"modbus-tcp\"\n\n\
                [io.drivers.params]\nunit_id = 1\n\n[[io.drivers]]\nname = \"mqtt\"\n\n\
                [io.drivers.params]\nbroker = \"localhost:1883\"\n";
    let expected = format!(
        "{IO}## The project's I/O.\n[io]\nsafe_state = []\n\n\
         ## The project's drivers, in the multi-driver form.\n[[io.drivers]]\n\
         name = \"modbus-tcp\"\n\n## The driver's settings, as a table.\n[io.drivers.params]\n\
         unit_id = 1\n\n[[io.drivers]]\nname = \"mqtt\"\n\n[io.drivers.params]\n\
         broker = \"localhost:1883\"\n"
    );
    assert_eq!(commented("io.toml", text), expected);
    let tasks = "[[resource.tasks]]\nname = \"Fast\"\n\n[[resource.tasks]]\nname = \"Slow\"\n";
    assert_eq!(
        commented("runtime.toml", tasks),
        format!("{RUNTIME}## Task entries that the runtime checks but does not apply.\n{tasks}")
    );
}

/// A section that the user names, such as each `[tasks.<name>]` of `trust.toml`, whose own schema
/// says nothing, has the line of the table that holds such sections above the first of them, as
/// the entries of a list have the list's: "The tasks of a Rust-first project's resource: one
/// `[tasks.<name>]` each, ..." and "The program instances of a Rust-first project's resource: one
/// `[programs.<name>]` each, ...". Wrong behaviour caught: such sections without a line, or with
/// a line above each of them.
#[test]
fn sections_that_the_user_names_have_their_tables_line_above_the_first() {
    let text = "[tasks.Fast]\ninterval = \"10ms\"\npriority = 1\n\n[tasks.Slow]\n\
                interval = \"100ms\"\npriority = 2\n\n[programs.Main]\ntype = \"MAIN\"\n";
    let expected = format!(
        "{TRUST}## The tasks of a Rust-first project's resource.\n[tasks.Fast]\n\
         interval = \"10ms\"\npriority = 1\n\n[tasks.Slow]\ninterval = \"100ms\"\npriority = 2\n\n\
         ## The program instances of a Rust-first project's resource.\n[programs.Main]\n\
         type = \"MAIN\"\n"
    );
    assert_eq!(commented("trust.toml", text), expected);
}

/// Every comment that does not begin with `##` stays as it is written, one above a heading above
/// the section's line, and the section's line is indented as its heading is. Wrong behaviour
/// caught: a hand-written comment removed or moved, a `##` after a value taken for a line of the
/// descriptions, or a section's line that does not stand directly above its heading.
#[test]
fn written_comments_stay_and_the_sections_line_stands_directly_above_its_heading() {
    let text = "# The demo's runtime.\n[runtime.web]\n# Serve the HMI on 8080.\n\
                listen = \"0.0.0.0:8080\" ## kept\n\n  [runtime.mesh]\nenabled = false\n";
    let expected = format!(
        "{RUNTIME}# The demo's runtime.\n## The built-in web server.\n[runtime.web]\n\
         # Serve the HMI on 8080.\nlisten = \"0.0.0.0:8080\" ## kept\n\n\
         \x20 ## The runtime-to-runtime mesh, built on Zenoh.\n  [runtime.mesh]\nenabled = false\n"
    );
    assert_eq!(commented("runtime.toml", text), expected);
}

/// The lines are written again from the descriptions: lines that differ, and lines that no
/// heading follows, go, and a file that has its lines keeps them as they are. Wrong behaviour
/// caught: an old line kept beside the new one, a second set of lines added on each run, or a
/// line that the descriptions no longer give left in the file.
#[test]
fn the_lines_are_written_again_and_never_twice() {
    let text = "## runtime.toml: an old line.\n## Not the web server.\n[runtime.web]\n##\n\
                enabled = true\n";
    let expected = format!("{RUNTIME}## The built-in web server.\n[runtime.web]\nenabled = true\n");
    assert_eq!(commented("runtime.toml", text), expected);
    assert_eq!(commented("runtime.toml", &expected), expected);
}

/// A heading that the descriptions do not describe has no line, and those after it have theirs.
/// Wrong behaviour caught: an empty or invented line above a section that the runtime does not
/// take, or the lines after it lost.
#[test]
fn a_heading_that_no_description_describes_has_no_line() {
    let text = "[runtime.nope]\na = 1\n\n[runtime.web]\n";
    let expected =
        format!("{RUNTIME}[runtime.nope]\na = 1\n\n## The built-in web server.\n[runtime.web]\n");
    assert_eq!(commented("runtime.toml", text), expected);
}

/// A file with Windows line breaks keeps them in its new lines, and its old lines go with their
/// line breaks. Wrong behaviour caught: a file of mixed line breaks, or a `\r` left behind.
#[test]
fn windows_line_breaks_stay_windows_line_breaks() {
    let text = "## An old line.\r\n[runtime.web]\r\nenabled = true\r\n";
    let expected = format!(
        "{}## The built-in web server.\r\n[runtime.web]\r\nenabled = true\r\n",
        RUNTIME.replace('\n', "\r\n")
    );
    assert_eq!(commented("runtime.toml", text), expected);
}

/// A section's line is the first sentence of its description: up to the first period or colon
/// that ends a sentence outside a code span, on one line, ending with a period, without the
/// sentence of its default (specification 25 §12.5). Wrong behaviour caught: a sentence cut at the
/// period of a number, or at a colon that a space follows inside a code span, a colon kept, a line
/// break kept, or a line for a description that holds only its default.
#[test]
fn a_sections_line_is_the_first_sentence_of_its_description() {
    assert_eq!(
        first_sentence("The resource this runtime runs: its name and how often it scans."),
        Some("The resource this runtime runs.".to_owned())
    );
    assert_eq!(
        first_sentence("Steps of 0.5 s in `a.b`,\nas the plant takes them"),
        Some("Steps of 0.5 s in `a.b`, as the plant takes them.".to_owned())
    );
    assert_eq!(
        first_sentence("Each entry is `name: value`: the name and what it holds."),
        Some("Each entry is `name: value`.".to_owned())
    );
    assert_eq!(first_sentence("Absent: `false`."), None);
    assert_eq!(first_sentence(""), None);
}

/// Every configuration file of the examples and tutorials, below `examples/` and below each
/// library's `examples/` folder, has the lines that the descriptions give (specification 25
/// §12.5), each section's line of at most 100 characters. With
/// `TRUST_WRITE_EXAMPLE_CONFIG_COMMENTS` set, the test writes them in place. Wrong behaviour
/// caught: an example without the lines, or with lines that no longer match its descriptions after
/// a description changed, a description whose first sentence is too long for a short line, or a
/// file of the HMI with a configuration file's name given them.
#[test]
fn the_examples_configuration_files_have_the_lines_of_their_descriptions() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the repository");
    let mut files = Vec::new();
    collect(&repository.join("examples"), &mut files);
    let libraries = fs::read_dir(repository.join("libraries")).expect("the libraries folder");
    for library in libraries.flatten() {
        collect(&library.path().join("examples"), &mut files);
    }
    let paths: Vec<&Path> = files.iter().map(|(path, _)| path.as_path()).collect();
    for known in [
        "examples/room_heating/runtime.toml",
        "examples/room_heating/trust-lsp.toml",
        "examples/tutorials/09_simulation_coupling/simulation.toml",
    ] {
        assert!(paths.contains(&repository.join(known).as_path()), "{known}");
    }
    let page = repository.join("examples/room_heating/hmi/pages/simulation.toml");
    assert!(page.is_file() && !paths.contains(&page.as_path()));
    let write = std::env::var_os("TRUST_WRITE_EXAMPLE_CONFIG_COMMENTS").is_some();
    let mut differing = Vec::new();
    for (path, file) in &files {
        let text = fs::read_to_string(path).expect("an example's configuration file");
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a file name");
        let written = with_comments(file, name, &text);
        for line in written.lines().skip(1) {
            if line.trim_start().starts_with("##") {
                let shown = path.display();
                assert!(
                    line.chars().count() <= 100,
                    "{shown}: a line over 100 characters: {line}"
                );
            }
        }
        if written != text {
            if write {
                fs::write(path, written).expect("the example's file is written");
            }
            let shown = path.strip_prefix(repository).unwrap_or(path);
            differing.push(shown.display().to_string());
        }
    }
    differing.sort();
    assert!(
        write || differing.is_empty(),
        "{} of the {} configuration files of the examples do not have the lines that their \
         descriptions give, among them {:?}; run this test with \
         TRUST_WRITE_EXAMPLE_CONFIG_COMMENTS=1 to write them",
        differing.len(),
        files.len(),
        &differing[..differing.len().min(5)]
    );
}

/// The configuration files below `folder`, other than in hidden folders and build outputs.
fn collect(folder: &Path, files: &mut Vec<(PathBuf, &'static ConfigFile)>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.starts_with('.') && !["target", "node_modules", "build"].contains(&&*name) {
                collect(&path, files);
            }
        } else if let Some(file) = Url::from_file_path(&path).ok().as_ref().and_then(file_of) {
            files.push((path, file));
        }
    }
}
