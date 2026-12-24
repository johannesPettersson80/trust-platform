//! Specification 11 §6.8.1a, "Communication apply mutation and security": the variables that devices
//! fill in the program, proven with the OPC UA client.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::{change_variables, FileChange, ProjectNames, WITHOUT_DEVICE};
use crate::harness::CompileSession;
use crate::opcua::{
    client_declarations, parse_opcua_client_toml, OpcUaClientConfig, CLIENT_DECLARATIONS,
};

struct Project(PathBuf);

impl Project {
    fn new(name: &str, sources: &[(&str, &str)]) -> Self {
        let folder = trust_test_support::unique_temp_path(name);
        let project = Self(folder);
        std::fs::create_dir_all(project.0.join("src")).expect("the sources' folder");
        for (path, text) in sources {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(path, text).expect("a source");
    }

    /// Writes the declarations that `client` needs, and gives the client's own file and the one
    /// with the variables that no device fills.
    fn declare(&self, client: Option<&OpcUaClientConfig>) -> [String; 2] {
        for (path, text) in client_declarations(&self.0, client) {
            match text {
                Some(text) => {
                    std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
                    std::fs::write(path, text).expect("the declarations");
                }
                None => std::fs::remove_file(path).expect("a file that goes"),
            }
        }
        [CLIENT_DECLARATIONS, WITHOUT_DEVICE]
            .map(|path| std::fs::read_to_string(self.0.join(path)).unwrap_or_default())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn client(points: &str) -> OpcUaClientConfig {
    parse_opcua_client_toml(&format!(
        "[[connections]]\nname = \"boiler\"\nendpoint_url = \"opc.tcp://192.0.2.4:4840\"\n{points}"
    ))
    .expect("a client file")
}

fn point(var: &str, node: &str, data_type: &str) -> String {
    format!(
        "[[connections.points]]\nvar = \"{var}\"\nnode_id = \"{node}\"\ntype = \"{data_type}\"\n"
    )
}

const PROGRAM: &str =
    "PROGRAM Main\nVAR_EXTERNAL\n    Tank_Level : REAL;\nEND_VAR\nVAR\n    High : BOOL;\n\
                       END_VAR\nHigh := Tank_Level > 80.0;\nEND_PROGRAM\n";

/// Catches a point whose variable no program has, with which the runtime does not start, a second
/// declaration of a variable that the program has already, and a wrong type.
#[test]
fn a_point_gets_the_variable_that_the_program_lacks() {
    let project = Project::new(
        "opcua-declarations",
        &[
            ("src/Main.st", PROGRAM),
            (
                "src/Globals.st",
                "VAR_GLOBAL\n    Running : BOOL;\nEND_VAR\n",
            ),
        ],
    );
    let points = [
        point("Tank_Level", "ns=2;s=Tank.Level", "float"),
        point("global.Running", "ns=2;s=Running", "bool"),
        point("Count", "ns=2;i=7", "dint"),
    ]
    .concat();
    let [text, left] = project.declare(Some(&client(&points)));
    assert_eq!(left, "");
    let declared: Vec<&str> = text
        .lines()
        .filter(|line| line.contains(" : ") && line.trim_start().starts_with(char::is_alphabetic))
        .map(str::trim)
        .collect();
    assert_eq!(
        declared,
        [
            "Tank_Level : REAL; (* ns=2;s=Tank.Level *)",
            "Count : DINT; (* ns=2;i=7 *)"
        ]
    );
    let sources =
        crate::bundle_builder::collect_project_source_files(&project.0, &[]).expect("the sources");
    CompileSession::from_sources(sources)
        .declarations()
        .expect("the program knows the variables that it uses");
    assert_eq!(
        client_declarations(&project.0, Some(&client(&points))),
        Vec::<FileChange>::new(),
        "the same client changes nothing"
    );
}

/// Catches a removed device that breaks the build of a program that still uses its variable, and one
/// that leaves a variable behind that nothing uses.
#[test]
fn a_variable_outlives_its_point_only_while_the_program_uses_it() {
    let project = Project::new("opcua-removed", &[("src/Main.st", PROGRAM)]);
    let points = [
        point("Tank_Level", "ns=2;s=Tank.Level", "float"),
        point("Unused", "ns=2;i=8", "bool"),
    ]
    .concat();
    project.declare(Some(&client(&points)));
    let [own, left] = project.declare(None);
    assert_eq!(own, "");
    assert!(left.contains("Tank_Level : REAL;"), "{left}");
    assert!(!left.contains("Unused"), "{left}");
    let sources =
        crate::bundle_builder::collect_project_source_files(&project.0, &[]).expect("the sources");
    CompileSession::from_sources(sources)
        .declarations()
        .expect("the program still builds");
    let back = point("Tank_Level", "ns=2;s=Tank.Level", "float");
    let [own, left] = project.declare(Some(&client(&back)));
    assert!(own.contains("Tank_Level : REAL;"), "{own}");
    assert_eq!(left, "", "a device fills the variable again");
    project.declare(None);
    project.write("src/Main.st", "PROGRAM Main\nEND_PROGRAM\n");
    assert_eq!(project.declare(None), ["", ""]);
}

/// Catches a file with declarations in a folder that holds no sources, such as a runtime's copy of a
/// project, and an empty file for a client that needs none.
#[test]
fn a_folder_without_sources_and_a_client_without_new_variables_get_no_file() {
    let bundle = trust_test_support::unique_temp_path("opcua-bundle");
    std::fs::create_dir_all(&bundle).expect("a bundle");
    let points = point("Tank_Level", "ns=2;s=Tank.Level", "float");
    assert_eq!(client_declarations(&bundle, Some(&client(&points))), []);
    let _ = std::fs::remove_dir_all(&bundle);
    let project = Project::new(
        "opcua-own",
        &[(
            "src/Globals.st",
            "VAR_GLOBAL\n    Tank_Level : REAL;\nEND_VAR\n",
        )],
    );
    assert_eq!(client_declarations(&project.0, Some(&client(&points))), []);
}

/// Catches a server's text that ends the comment and becomes part of the program.
#[test]
fn a_servers_text_stays_inside_its_comment() {
    let project = Project::new(
        "opcua-comment",
        &[("src/Main.st", "PROGRAM Main\nEND_PROGRAM\n")],
    );
    let [text, _] = project.declare(Some(&client(&point(
        "Level",
        "ns=2;s=*) Injected : INT; (*",
        "float",
    ))));
    let names = ProjectNames::of(&project.0, CLIENT_DECLARATIONS);
    assert!(names.used.is_empty() || !names.used.contains("INJECTED"));
    let declared: Vec<(String, String)> = super::globals_in(&text)
        .into_iter()
        .map(|global| (global.name, global.data_type))
        .collect();
    assert_eq!(declared, [("Level".to_owned(), "REAL".to_owned())]);
}

/// Catches two devices that share one variable, a name of another type or thing, and a name that no
/// program can declare.
#[test]
fn a_new_variable_takes_a_name_that_is_free() {
    let project = Project::new(
        "opcua-names",
        &[(
            "src/Main.st",
            "TYPE Mode : (Off, On); END_TYPE\nPROGRAM Boiler\nEND_PROGRAM\nVAR_GLOBAL\n    Level : REAL;\n    \
             Count : INT;\nEND_VAR\n",
        )],
    );
    let names = ProjectNames::of(&project.0, CLIENT_DECLARATIONS);
    let mut taken = BTreeSet::new();
    assert_eq!(names.free_name("Level", Some("REAL"), &taken), "Level");
    taken.insert("LEVEL".to_owned());
    assert_eq!(names.free_name("level", Some("REAL"), &taken), "level_2");
    assert_eq!(names.free_name("Count", Some("DINT"), &taken), "Count_2");
    assert_eq!(names.free_name("Boiler", Some("BOOL"), &taken), "Boiler_2");
    assert_eq!(names.free_name("Mode", Some("BOOL"), &taken), "Mode_2");
    assert_eq!(
        names.free_name("Program", Some("BOOL"), &taken),
        "Program_2"
    );
    assert_eq!(
        names.free_name("1st stage--temp", Some("REAL"), &taken),
        "V1st_stage_temp"
    );
    assert_eq!(names.free_name("温度", Some("REAL"), &taken), "Value");
    taken.clear();
    assert_eq!(names.free_name("Level", None, &taken), "Level_2");
}

/// Catches a file of the user with the client's name, whose text goes when the first device is added.
#[test]
fn a_file_of_the_user_keeps_its_text() {
    let theirs = "(* my own blocks *)\nFUNCTION_BLOCK Reader\nEND_FUNCTION_BLOCK\n";
    let project = Project::new(
        "opcua-declarations-own",
        &[("src/Main.st", PROGRAM), (CLIENT_DECLARATIONS, theirs)],
    );
    let level = point("Tank_Level", "ns=2;s=Tank.Level", "float");
    let beside = "src/generated/opcua_client_devices.st";
    let read = |path: &str| std::fs::read_to_string(project.0.join(path)).unwrap_or_default();

    let [text, _] = project.declare(Some(&client(&level)));
    assert_eq!(text, theirs);
    assert!(
        read(beside).contains("Tank_Level : REAL;"),
        "{}",
        read(beside)
    );

    // The next change finds its own file again, and the last one takes it away.
    let two = format!("{level}{}", point("Count", "ns=2;i=7", "dint"));
    project.declare(Some(&client(&two)));
    assert!(read(beside).contains("Count : DINT;"), "{}", read(beside));
    let [text, left] = project.declare(None);
    assert_eq!((text.as_str(), read(beside).as_str()), (theirs, ""));
    assert!(
        left.contains("Tank_Level : REAL;"),
        "the program still uses it: {left}"
    );
}

/// Specification 11 §6.8.1a: `program_changed` says that a runtime needs the program built again. Catches
/// a changed address of a server, which stands only in the comment above its variables, that sends the user
/// to a download, and a new variable or another type that does not.
#[test]
fn only_other_variables_change_the_program() {
    let project = Project::new("trust-change-variables", &[("src/Main.st", PROGRAM)]);
    let changes = |client: Option<&OpcUaClientConfig>| {
        change_variables(&client_declarations(&project.0, client))
    };
    let level = client(&point("Tank_Level", "ns=2;s=Tank.Level", "float"));
    assert!(changes(Some(&level)), "a new variable");
    project.declare(Some(&level));

    let mut moved = level.clone();
    moved.connections[0].endpoint_url = "opc.tcp://192.0.2.9:4840".into();
    let files = client_declarations(&project.0, Some(&moved));
    assert_eq!(files.len(), 1, "the comment names the new address");
    assert!(!change_variables(&files), "another address alone");

    let double = client(&point("Tank_Level", "ns=2;s=Tank.Level", "double"));
    assert!(changes(Some(&double)), "another type");
    let two = format!(
        "{}{}",
        point("Tank_Level", "ns=2;s=Tank.Level", "float"),
        point("Count", "ns=2;i=7", "dint")
    );
    assert!(changes(Some(&client(&two))), "one more variable");
    // The program still uses it, so it is declared in the other file, with the same type.
    assert!(!changes(None), "a variable that only changes its file");
}
