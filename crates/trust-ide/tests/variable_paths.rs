//! Specification 25 §12.6: a path that a configuration file writes names the variables of the
//! program as the runtime names them (specification 10 §11.1.2 and §11.1.3; a program's
//! `VAR_GLOBAL` is lifted into the global table). Each expected declaration is the place in the
//! sources below where the variable, member or instance is declared, found by hand.

use trust_hir::db::{FileId, SourceDatabase};
use trust_hir::Database;
use trust_ide::variable_paths::{Named, PathStep, ProgramPaths};
use PathStep::{Index, Name};

const TYPES: &str = "\
TYPE
    TankData : STRUCT
        Level : REAL;
        Limits : ARRAY[1..2] OF REAL;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK Pump
VAR_OUTPUT
    Running : BOOL;
END_VAR
VAR_TEMP
    Scratch : INT;
END_VAR
END_FUNCTION_BLOCK

NAMESPACE Utility
VAR_GLOBAL
    Pressure : REAL;
END_VAR
END_NAMESPACE
";

const PROGRAMS: &str = "\
PROGRAM MainProgram
VAR
    Speed : REAL;
    P101 : Pump;
    Tank : TankData;
    Levels : ARRAY[1..3] OF REAL;
END_VAR
VAR_GLOBAL
    Shared : INT;
END_VAR
VAR CONSTANT
    Limit : INT := 5;
    Bounds : ARRAY[1..2] OF INT := [1, 2];
END_VAR
END_PROGRAM
";

const SPARE: &str = "\
PROGRAM Spare
VAR
    Idle : BOOL;
END_VAR
END_PROGRAM
";

const CONFIGURATION: &str = "\
CONFIGURATION Plant
VAR_GLOBAL
    TempA : REAL;
END_VAR
VAR_GLOBAL CONSTANT
    MaxTemp : REAL := 90.0;
END_VAR
RESOURCE Cpu ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : MainProgram;
END_RESOURCE
END_CONFIGURATION
";

/// A project whose configuration runs `MainProgram` as `Main`.
const CONFIGURED: &[&str] = &[TYPES, PROGRAMS, CONFIGURATION];

/// A project without a configuration, whose every program runs under its own name.
const UNCONFIGURED: &[&str] = &[TYPES, PROGRAMS, SPARE];

/// What a step of a path names, and the number of the source, the first byte and the text of its
/// declaration.
type Part = (Named, usize, usize, String);

/// The program of a project of `sources`, each a source of its own.
struct Project {
    db: Database,
    sources: &'static [&'static str],
}

impl Project {
    fn new(sources: &'static [&'static str]) -> Self {
        let mut db = Database::new();
        for (index, source) in sources.iter().enumerate() {
            db.set_source_text(FileId(index as u32), (*source).to_string());
        }
        Self { db, sources }
    }

    /// What each step of `steps` names, seen from the source of the programs.
    fn resolved(&self, steps: &[PathStep<'_>]) -> Option<Vec<Part>> {
        let parts = ProgramPaths::new(&self.db, FileId(1)).resolve(steps)?;
        Some(
            parts
                .into_iter()
                .map(|part| {
                    let file = part.declaration.file_id.0 as usize;
                    let start = usize::from(part.declaration.range.start());
                    let end = usize::from(part.declaration.range.end());
                    let text = self.sources[file][start..end].to_string();
                    (part.named, file, start, text)
                })
                .collect(),
        )
    }

    /// The program, function block or class whose instance each step of `steps` names.
    fn instances_of(&self, steps: &[PathStep<'_>]) -> Vec<Option<String>> {
        ProgramPaths::new(&self.db, FileId(1))
            .resolve(steps)
            .expect("the path names something")
            .into_iter()
            .map(|part| part.instance_of.map(|name| name.to_string()))
            .collect()
    }

    /// Whether each step of the path `steps`, which names something, names a constant or part of
    /// one.
    fn constants_of(&self, steps: &[PathStep<'_>]) -> Vec<bool> {
        ProgramPaths::new(&self.db, FileId(1))
            .resolve(steps)
            .expect("the path names something")
            .into_iter()
            .map(|part| part.constant)
            .collect()
    }

    /// What each step of `steps` names as far as they name something, as `resolved` gives it.
    fn resolved_prefix(&self, steps: &[PathStep<'_>]) -> Vec<(Named, usize)> {
        ProgramPaths::new(&self.db, FileId(1))
            .resolve_prefix(steps)
            .into_iter()
            .map(|part| (part.named, part.declaration.file_id.0 as usize))
            .collect()
    }

    /// The names of the program instances, seen from the source of the types, in order of name.
    fn instances(&self) -> Vec<String> {
        let paths = ProgramPaths::new(&self.db, FileId(0));
        let mut names: Vec<String> = paths
            .program_instances()
            .iter()
            .map(ToString::to_string)
            .collect();
        names.sort();
        names
    }

    /// What `named` names, declared where `name` starts in the first place that `marker` starts
    /// in source `file`.
    fn at(&self, named: Named, file: usize, marker: &str, name: &str) -> Part {
        let start = self.sources[file]
            .find(marker)
            .unwrap_or_else(|| panic!("`{marker}` in source {file}"))
            + marker.find(name).expect("the name in its marker");
        (named, file, start, name.to_string())
    }
}

/// A global is named by its name, in any case, and a program's variable is no global. Catches a
/// global left out of the roots, as one that a configuration declares, a name compared with its
/// case, and a program's variable named as a global.
#[test]
fn a_global_is_named_by_its_name_in_any_case() {
    let project = Project::new(CONFIGURED);
    let temp_a = project.at(Named::Global, 2, "TempA : REAL", "TempA");
    assert_eq!(
        project.resolved(&[Name("TempA")]),
        Some(vec![temp_a.clone()])
    );
    assert_eq!(project.resolved(&[Name("tempa")]), Some(vec![temp_a]));
    assert_eq!(project.resolved(&[Name("Speed")]), None);
}

/// A configured program instance is named by the name that the configuration gives it, and its own
/// variables below it. Catches the instance's declaration not found, and the program's own variable
/// named as a member of another instance.
#[test]
fn a_configured_instance_names_its_programs_variables() {
    let project = Project::new(CONFIGURED);
    assert_eq!(
        project.resolved(&[Name("Main"), Name("Speed")]),
        Some(vec![
            project.at(Named::Instance, 2, "PROGRAM Main WITH", "Main"),
            project.at(Named::ProgramVariable, 1, "Speed : REAL", "Speed"),
        ])
    );
}

/// With a configuration, the program instances are those that it names, and a program is not
/// named by its own name; without one, each program runs under its own name (specification 10
/// §11.1.3). Catches a configured program named by its own name, which names no instance that
/// runs, and a program of a project without a configuration left unnamed.
#[test]
fn a_program_runs_under_its_configured_name_or_without_a_configuration_its_own() {
    let configured = Project::new(CONFIGURED);
    assert_eq!(configured.instances(), ["Main"]);
    assert_eq!(
        configured.resolved(&[Name("MainProgram"), Name("Speed")]),
        None
    );
    let unconfigured = Project::new(UNCONFIGURED);
    assert_eq!(unconfigured.instances(), ["MainProgram", "Spare"]);
    assert_eq!(
        unconfigured.resolved(&[Name("MainProgram"), Name("Speed")]),
        Some(vec![
            unconfigured.at(Named::Instance, 1, "PROGRAM MainProgram", "MainProgram"),
            unconfigured.at(Named::ProgramVariable, 1, "Speed : REAL", "Speed"),
        ])
    );
    assert_eq!(
        unconfigured.resolved(&[Name("Spare"), Name("Idle")]),
        Some(vec![
            unconfigured.at(Named::Instance, 2, "PROGRAM Spare", "Spare"),
            unconfigured.at(Named::ProgramVariable, 2, "Idle : BOOL", "Idle"),
        ])
    );
}

/// A member of a function block's instance follows its instance's name, and a temporary, which the
/// instance does not hold, names nothing. Catches the member looked up in the program instead of
/// the block, and a temporary named as a member.
#[test]
fn a_function_block_members_path_names_the_member() {
    let project = Project::new(CONFIGURED);
    assert_eq!(
        project.resolved(&[Name("Main"), Name("P101"), Name("Running")]),
        Some(vec![
            project.at(Named::Instance, 2, "PROGRAM Main WITH", "Main"),
            project.at(Named::ProgramVariable, 1, "P101 : Pump", "P101"),
            project.at(Named::Member, 0, "Running : BOOL", "Running"),
        ])
    );
    assert_eq!(
        project.resolved(&[Name("Main"), Name("P101"), Name("Scratch")]),
        None
    );
}

/// A structure's field is declared in its structure, and an array's element where its array is,
/// with each index within the declared bounds. Catches a field without its declaration, an index
/// past the bounds or below them, and two indices for an array of one dimension.
#[test]
fn a_structures_field_and_an_arrays_element_within_its_bounds() {
    let project = Project::new(CONFIGURED);
    let main = project.at(Named::Instance, 2, "PROGRAM Main WITH", "Main");
    let tank = project.at(Named::ProgramVariable, 1, "Tank : TankData", "Tank");
    assert_eq!(
        project.resolved(&[Name("Main"), Name("Tank"), Name("Level")]),
        Some(vec![
            main.clone(),
            tank.clone(),
            project.at(Named::Member, 0, "Level : REAL", "Level"),
        ])
    );
    let limits = project.at(Named::Member, 0, "Limits : ARRAY", "Limits");
    let mut limit = limits.clone();
    limit.0 = Named::Element;
    assert_eq!(
        project.resolved(&[Name("Main"), Name("Tank"), Name("Limits"), Index(&[2])]),
        Some(vec![main.clone(), tank, limits, limit])
    );
    let levels = project.at(Named::ProgramVariable, 1, "Levels : ARRAY", "Levels");
    let mut level = levels.clone();
    level.0 = Named::Element;
    assert_eq!(
        project.resolved(&[Name("Main"), Name("Levels"), Index(&[3])]),
        Some(vec![main, levels, level])
    );
    for indices in [&[4][..], &[0], &[1, 1]] {
        assert_eq!(
            project.resolved(&[Name("Main"), Name("Levels"), Index(indices)]),
            None,
            "Levels{indices:?}"
        );
    }
}

/// A union and a program with a variable of it, whose program runs under its own name.
const UNION_TYPES: &str = "\
TYPE
    Packet : UNION
        Raw : DWORD;
        Halves : ARRAY[0..1] OF WORD;
    END_UNION;
END_TYPE
";

const UNION_PROGRAM: &str = "\
PROGRAM Main
VAR
    Payload : Packet;
END_VAR
END_PROGRAM
";

/// Specification 44 §5.7 and §13.3: a member of a union is reached as a structure's field is, by
/// its name in any case and declared in its union, and an element of a union's array member where
/// that member is. Catches a union's member that names nothing, which the editor underlines though
/// the runtime and the build take it, and a name that the union does not declare taken for one.
#[test]
fn a_unions_member_is_declared_in_its_union() {
    let project = Project::new(&[UNION_TYPES, UNION_PROGRAM]);
    let main = project.at(Named::Instance, 1, "PROGRAM Main", "Main");
    let payload = project.at(Named::ProgramVariable, 1, "Payload : Packet", "Payload");
    assert_eq!(
        project.resolved(&[Name("Main"), Name("payload"), Name("RAW")]),
        Some(vec![
            main.clone(),
            payload.clone(),
            project.at(Named::Member, 0, "Raw : DWORD", "Raw"),
        ])
    );
    let halves = project.at(Named::Member, 0, "Halves : ARRAY", "Halves");
    let mut half = halves.clone();
    half.0 = Named::Element;
    assert_eq!(
        project.resolved(&[Name("Main"), Name("Payload"), Name("Halves"), Index(&[1])]),
        Some(vec![main, payload, halves, half])
    );
    assert_eq!(
        project.resolved(&[Name("Main"), Name("Payload"), Name("Low")]),
        None
    );
}

/// A name that the program does not declare names nothing. Catches a path that stops resolving at
/// its first unknown name and answers what it had found.
#[test]
fn a_name_that_the_program_does_not_declare_names_nothing() {
    let project = Project::new(CONFIGURED);
    assert_eq!(project.resolved(&[Name("Main"), Name("Sped")]), None);
    assert_eq!(project.resolved(&[Name("Nothing")]), None);
    assert_eq!(project.resolved(&[Name("TempA"), Name("Level")]), None);
}

/// A program's `VAR_GLOBAL` is a global, named by its own name and not below the program's
/// instance, as the runtime lifts it into the global table (specification 10); the program's
/// `VAR CONSTANT` stays its own. Catches a program's global named only below its instance, where
/// the runtime has no such variable, and the program's constant named as a global.
#[test]
fn a_programs_var_global_is_a_global_and_its_constant_its_own() {
    let project = Project::new(CONFIGURED);
    assert_eq!(
        project.resolved(&[Name("Shared")]),
        Some(vec![project.at(Named::Global, 1, "Shared : INT", "Shared")])
    );
    assert_eq!(project.resolved(&[Name("Main"), Name("Shared")]), None);
    assert_eq!(project.resolved(&[Name("Limit")]), None);
    assert_eq!(
        project.resolved(&[Name("Main"), Name("Limit")]),
        Some(vec![
            project.at(Named::Instance, 2, "PROGRAM Main WITH", "Main"),
            project.at(Named::ProgramVariable, 1, "Limit : INT", "Limit"),
        ])
    );
}

/// A namespace's global is named below its namespace. Catches a namespace left out of the roots,
/// and its global named without it.
#[test]
fn a_namespaces_global_is_named_below_its_namespace() {
    let project = Project::new(CONFIGURED);
    assert_eq!(
        project.resolved(&[Name("Utility"), Name("Pressure")]),
        Some(vec![
            project.at(Named::Namespace, 0, "NAMESPACE Utility", "Utility"),
            project.at(Named::Global, 0, "Pressure : REAL", "Pressure"),
        ])
    );
    assert_eq!(project.resolved(&[Name("Pressure")]), None);
}

/// Two programs in namespaces, `Cell` and `Line` in `Plant`, each with a `VAR_GLOBAL`, after an
/// empty source.
const NAMESPACED: &[&str] = &[
    "",
    "\
NAMESPACE Cell
PROGRAM Filler
VAR_GLOBAL
    Shared : INT := 3;
END_VAR
END_PROGRAM
END_NAMESPACE

NAMESPACE Plant
NAMESPACE Line
PROGRAM Packer
VAR_GLOBAL
    Speed : REAL;
END_VAR
END_PROGRAM
END_NAMESPACE
END_NAMESPACE
",
];

/// The global that a program's `VAR_GLOBAL` declares in a namespace keeps its namespaces' names
/// before its own, as the runtime names it (specification 10, "Namespace-owned globals retain
/// their qualified names"): `Cell.Shared`, and in nested namespaces `Plant.Line.Speed`. Its own
/// name alone, below only the inner namespace, below only the outer one or below another
/// namespace names nothing: the runtime has no such variable. Catches the namespace's step that
/// finds only the namespace's own globals, which left `Cell.Shared` underlined (checklist G665),
/// such a global named by its own name alone, and a global of a program of another or an inner
/// namespace named below this one.
#[test]
fn a_programs_global_in_a_namespace_is_named_below_its_namespaces() {
    let project = Project::new(NAMESPACED);
    assert_eq!(
        project.resolved(&[Name("Cell"), Name("Shared")]),
        Some(vec![
            project.at(Named::Namespace, 1, "NAMESPACE Cell", "Cell"),
            project.at(Named::Global, 1, "Shared : INT", "Shared"),
        ])
    );
    assert_eq!(
        project.resolved(&[Name("Plant"), Name("Line"), Name("Speed")]),
        Some(vec![
            project.at(Named::Namespace, 1, "NAMESPACE Plant", "Plant"),
            project.at(Named::Namespace, 1, "NAMESPACE Line", "Line"),
            project.at(Named::Global, 1, "Speed : REAL", "Speed"),
        ])
    );
    assert_eq!(project.resolved(&[Name("Shared")]), None);
    assert_eq!(project.resolved(&[Name("Speed")]), None);
    assert_eq!(project.resolved(&[Name("Line"), Name("Speed")]), None);
    assert_eq!(project.resolved(&[Name("Plant"), Name("Speed")]), None);
    assert_eq!(project.resolved(&[Name("Cell"), Name("Speed")]), None);
}

/// A path that stops naming something resolves as far as it names something: every step before
/// the first that names nothing, and none where its first name names nothing. Catches the parts
/// before the failing step lost, a part made up for it, and a step after it resolved.
#[test]
fn a_path_resolves_as_far_as_it_names_something() {
    let project = Project::new(CONFIGURED);
    let main_tank = vec![(Named::Instance, 2), (Named::ProgramVariable, 1)];
    assert_eq!(
        project.resolved_prefix(&[Name("Main"), Name("Tank"), Name("Lvl"), Name("Level")]),
        main_tank
    );
    assert_eq!(
        project.resolved_prefix(&[Name("Main"), Name("Levels"), Index(&[4])]),
        main_tank
    );
    assert_eq!(
        project.resolved_prefix(&[Name("Main"), Name("Tank"), Name("Level")]),
        vec![
            (Named::Instance, 2),
            (Named::ProgramVariable, 1),
            (Named::Member, 0)
        ]
    );
    assert_eq!(
        project.resolved_prefix(&[Name("Nothing"), Name("Speed")]),
        vec![]
    );
    assert_eq!(project.resolved_prefix(&[]), vec![]);
}

/// A step that names an instance of a program or a function block, which holds no value of its
/// own, says of which; a value and a namespace say none. Catches an instance taken for a value,
/// as the mesh would publish it, and a value taken for an instance.
#[test]
fn a_step_that_names_an_instance_says_of_what() {
    let project = Project::new(CONFIGURED);
    let of = |name: &str| Some(name.to_string());
    assert_eq!(
        project.instances_of(&[Name("Main"), Name("P101"), Name("Running")]),
        vec![of("MainProgram"), of("Pump"), None]
    );
    assert_eq!(
        project.instances_of(&[Name("Main"), Name("Tank"), Name("Level")]),
        vec![of("MainProgram"), None, None]
    );
    assert_eq!(
        project.instances_of(&[Name("Utility"), Name("Pressure")]),
        vec![None, None]
    );
}

/// The text of the source that declares a program is found by the program's name, in any letter
/// case; a function block's name and a name that nothing declares find none. Catches the source
/// of a configuration's program instance or of a block given for a program's.
#[test]
fn a_programs_source_is_found_by_its_name() {
    let project = Project::new(CONFIGURED);
    let paths = ProgramPaths::new(&project.db, FileId(1));
    assert_eq!(
        paths
            .program_source("mainprogram")
            .as_deref()
            .map(String::as_str),
        Some(PROGRAMS)
    );
    assert_eq!(paths.program_source("Main"), None);
    assert_eq!(paths.program_source("Pump"), None);
    assert_eq!(paths.program_source("Missing"), None);
}

/// Function blocks with properties, the second one's inherited, and a program, which runs under
/// its own name, that holds an instance of each.
const VALVES: &[&str] = &[
    "\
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
METHOD PUBLIC Close
    Position := 0.0;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK BigValve EXTENDS Valve
END_FUNCTION_BLOCK
",
    "\
PROGRAM Line
VAR
    V1 : Valve;
    V2 : BigValve;
    Speed : REAL;
END_VAR
END_PROGRAM
",
];

/// A path whose first step that names nothing names a property of the instance before it, its
/// block's own or inherited, in any letter case, is told apart from one that names nothing
/// (specification 39 §7 item 2): `Line.V1.Setpoint` and `Line.V2.Setpoint`, which `BigValve`
/// inherits, name one. A variable (`Line.V1.Position`), a method (`Line.V1.Close`), a name that
/// the block does not declare, a name below a value and a name of the program itself name none.
/// Catches an inherited property missed, a variable or a method taken for a property, and a
/// property looked for below a value.
#[test]
fn a_step_that_names_a_property_of_an_instance_is_told() {
    let project = Project::new(VALVES);
    let paths = ProgramPaths::new(&project.db, FileId(1));
    assert!(paths.names_property(&[Name("Line"), Name("V1"), Name("Setpoint")]));
    assert!(paths.names_property(&[Name("line"), Name("v2"), Name("SETPOINT")]));
    for steps in [
        &[Name("Line"), Name("V1"), Name("Position")][..],
        &[Name("Line"), Name("V1"), Name("Close")],
        &[Name("Line"), Name("V1"), Name("Missing")],
        &[Name("Line"), Name("Speed"), Name("Setpoint")],
        &[Name("Line"), Name("Setpoint")],
        &[Name("Setpoint")],
    ] {
        assert!(!paths.names_property(steps), "{steps:?}");
    }
}

/// A step says whether it names a constant, or a member or an element of one, which no write
/// changes (IEC 61131-3 §6.5.4): a program's `VAR CONSTANT` (`Main.Limit`), an element of a
/// constant array (`Main.Bounds[1]`) and a configuration's `VAR_GLOBAL CONSTANT` (`MaxTemp`); a
/// variable and its members are none. Catches a constant not marked, and an element of a constant
/// taken for a variable that a write changes.
#[test]
fn a_step_says_whether_it_names_a_constant_or_part_of_one() {
    let project = Project::new(CONFIGURED);
    assert_eq!(
        project.constants_of(&[Name("Main"), Name("Limit")]),
        [false, true]
    );
    assert_eq!(
        project.constants_of(&[Name("Main"), Name("Bounds"), Index(&[1])]),
        [false, true, true]
    );
    assert_eq!(project.constants_of(&[Name("MaxTemp")]), [true]);
    assert_eq!(
        project.constants_of(&[Name("Main"), Name("Tank"), Name("Level")]),
        [false, false, false]
    );
}

/// The variables as the compiled program lists them (specification 44 §5.7), named as the runtime
/// names them (specification 10): the globals, the namespace's `Pressure` as `Utility.Pressure`,
/// the program's `VAR_GLOBAL` `Shared` by its own name and the configuration's `TempA` and
/// constant `MaxTemp`, then the variables of the program instance `Main` as `Main.Name`, its
/// constants among them and `P101` an instance of `Pump`; not `Pump`'s members or temporary, and
/// not the program `Spare`, which the configuration does not run. Without a configuration, each
/// program runs under its own name. Catches a global named without its namespace, a program's
/// `VAR_GLOBAL` named as a variable of the program, a program that does not run listed, a member of
/// a function block listed, and an instance not marked.
#[test]
fn the_variables_are_listed_as_the_runtime_names_them() {
    let listed = |sources: &'static [&'static str]| -> Vec<(String, Option<String>, bool, bool)> {
        let project = Project::new(sources);
        let mut variables: Vec<_> = ProgramPaths::new(&project.db, FileId(1))
            .variables()
            .into_iter()
            .map(|variable| {
                (
                    variable.name.to_string(),
                    variable.program.map(|program| program.to_string()),
                    variable.constant,
                    variable.instance,
                )
            })
            .collect();
        variables.sort();
        variables
    };
    let global = |name: &str, constant: bool| (name.to_owned(), None, constant, false);
    let of = |program: &str, name: &str, constant: bool, instance: bool| {
        (
            format!("{program}.{name}"),
            Some(program.to_owned()),
            constant,
            instance,
        )
    };
    assert_eq!(
        listed(CONFIGURED),
        vec![
            of("Main", "Bounds", true, false),
            of("Main", "Levels", false, false),
            of("Main", "Limit", true, false),
            of("Main", "P101", false, true),
            of("Main", "Speed", false, false),
            of("Main", "Tank", false, false),
            global("MaxTemp", true),
            global("Shared", false),
            global("TempA", false),
            global("Utility.Pressure", false),
        ]
    );
    assert_eq!(
        listed(UNCONFIGURED),
        vec![
            of("MainProgram", "Bounds", true, false),
            of("MainProgram", "Levels", false, false),
            of("MainProgram", "Limit", true, false),
            of("MainProgram", "P101", false, true),
            of("MainProgram", "Speed", false, false),
            of("MainProgram", "Tank", false, false),
            global("Shared", false),
            of("Spare", "Idle", false, false),
            global("Utility.Pressure", false),
        ]
    );
}

/// A program whose `Secret` is hidden (specification 10 §4.8).
const HIDING: &str = "\
PROGRAM Hiding
VAR
    Shown : INT;
    {attribute 'hide'}
    Secret : INT;
END_VAR
END_PROGRAM
";

/// A variable marked `{attribute 'hide'}` is listed as hidden, which the servers leave out or
/// publish as their rules say; its neighbour is not. Catches the mark lost, which would make the
/// editor list a variable that the OPC UA server never publishes.
#[test]
fn a_hidden_variable_is_listed_as_hidden() {
    let project = Project::new(&[HIDING]);
    let mut hidden: Vec<(String, bool)> = ProgramPaths::new(&project.db, FileId(0))
        .variables()
        .into_iter()
        .map(|variable| (variable.name.to_string(), variable.hidden))
        .collect();
    hidden.sort();
    assert_eq!(
        hidden,
        vec![
            ("Hiding.Secret".to_owned(), true),
            ("Hiding.Shown".to_owned(), false),
        ]
    );
}

/// A program with a temporary and an external beside its own variable, and the global that the
/// external refers to.
const MIXING: &str = "\
VAR_GLOBAL
    Level : REAL;
END_VAR

PROGRAM Mixer
VAR
    Speed : REAL;
END_VAR
VAR_TEMP
    Scratch : INT;
END_VAR
VAR_EXTERNAL
    Level : REAL;
END_VAR
END_PROGRAM
";

/// A program's temporary and its `VAR_EXTERNAL` are not among its variables: the compiled program
/// holds no temporary between cycles, and an external is the global, listed by the global's own
/// name (specification 44 §5.7). Catches `Mixer.Scratch` or `Mixer.Level` listed, which would make
/// the editor count a variable that no server publishes.
#[test]
fn a_programs_temporaries_and_externals_are_not_listed() {
    let project = Project::new(&[MIXING]);
    let mut names: Vec<String> = ProgramPaths::new(&project.db, FileId(0))
        .variables()
        .into_iter()
        .map(|variable| variable.name.to_string())
        .collect();
    names.sort();
    assert_eq!(names, vec!["Level".to_owned(), "Mixer.Speed".to_owned()]);
}

/// A program with an instance of a block that extends another, an instance of `TON` and a variable
/// that holds a value of its own; the base block has an input, an output, an in-out, a variable, a
/// temporary and a method with a variable of its own.
const BLOCKS: &str = "\
FUNCTION_BLOCK Valve
VAR_INPUT
    Open : BOOL;
END_VAR
VAR_OUTPUT
    Opened : BOOL;
END_VAR
VAR_IN_OUT
    Command : INT;
END_VAR
VAR
    Count : INT;
END_VAR
VAR_TEMP
    Scratch : INT;
END_VAR
METHOD Reset
VAR
    Step : INT;
END_VAR
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK SafeValve EXTENDS Valve
VAR
    Interlock : BOOL;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Line
VAR
    Inlet : SafeValve;
    Delay : TON;
    Speed : INT;
END_VAR
END_PROGRAM
";

/// The members of an instance are the variables that the compiled program lists under it
/// (specification 44 §5.7): the base block's input, output and variable, then the block's own
/// variable, each named below the instance and of no program instance; a standard block's inputs
/// and outputs (IEC 61131-3 Table 46, `TON`: `IN`, `PT`, `Q`, `ET`); and none for a variable that
/// is no instance. Catches a base's members left out, an in-out, a temporary or a method's variable
/// listed, which hold no value of the instance's, and a member named without its instance.
#[test]
fn an_instances_members_are_listed_as_the_runtime_names_them() {
    let project = Project::new(&[BLOCKS]);
    let paths = ProgramPaths::new(&project.db, FileId(0));
    let variables = paths.variables();
    let members_of = |name: &str| -> Vec<(String, Option<String>, String)> {
        let variable = variables
            .iter()
            .find(|variable| variable.name == name)
            .unwrap_or_else(|| panic!("{name} listed"));
        paths
            .members(variable)
            .into_iter()
            .map(|member| {
                (
                    member.name.to_string(),
                    member.program.map(|program| program.to_string()),
                    member.member.to_string(),
                )
            })
            .collect()
    };
    let member = |name: &str, own: &str| (name.to_owned(), None, own.to_owned());
    assert_eq!(
        members_of("Line.Inlet"),
        vec![
            member("Line.Inlet.Open", "Open"),
            member("Line.Inlet.Opened", "Opened"),
            member("Line.Inlet.Count", "Count"),
            member("Line.Inlet.Interlock", "Interlock"),
        ]
    );
    assert_eq!(
        members_of("Line.Delay"),
        vec![
            member("Line.Delay.IN", "IN"),
            member("Line.Delay.PT", "PT"),
            member("Line.Delay.Q", "Q"),
            member("Line.Delay.ET", "ET"),
        ]
    );
    assert_eq!(members_of("Line.Speed"), Vec::new());
}

/// The type of what a path names is its declaration's, through the path's members and elements
/// (specification 25 §12.6, a plant's value): `REAL` for `Main.Speed`, `Main.Tank.Level`,
/// `Main.Levels[2]`, `TempA` and `Utility.Pressure`; `INT` for the constant `Main.Limit`; the
/// structure `TankData` for `Main.Tank` and the block `Pump` for `Main.P101`; and none for the
/// program instance `Main`, the namespace `Utility` and a name that names nothing. Catches the type
/// of a step before the last given, a program instance or a namespace given a type, and a path
/// that names nothing given one.
#[test]
fn the_type_of_what_a_path_names_is_its_declarations() {
    let project = Project::new(CONFIGURED);
    let paths = ProgramPaths::new(&project.db, FileId(1));
    let types = paths.declaration_types();
    let type_of = |steps: &[PathStep<'_>]| {
        paths
            .type_of(steps)
            .map(|ty| types.type_name(ty).expect("a named type").to_string())
    };
    let named = |name: &str| Some(name.to_owned());
    assert_eq!(type_of(&[Name("Main"), Name("Speed")]), named("REAL"));
    assert_eq!(
        type_of(&[Name("main"), Name("TANK"), Name("Level")]),
        named("REAL")
    );
    assert_eq!(
        type_of(&[Name("Main"), Name("Levels"), Index(&[2])]),
        named("REAL")
    );
    assert_eq!(type_of(&[Name("TempA")]), named("REAL"));
    assert_eq!(type_of(&[Name("Utility"), Name("Pressure")]), named("REAL"));
    assert_eq!(type_of(&[Name("Main"), Name("Limit")]), named("INT"));
    assert_eq!(type_of(&[Name("Main"), Name("Tank")]), named("TankData"));
    assert_eq!(type_of(&[Name("Main"), Name("P101")]), named("Pump"));
    for steps in [
        &[Name("Main")][..],
        &[Name("Utility")],
        &[Name("Main"), Name("Missing")],
    ] {
        assert_eq!(paths.type_of(steps), None, "{steps:?}");
    }
}

/// The Control library's `PID` in its namespace, a block derived from it, a block `PID` outside
/// any namespace, and a program, which runs under its own name, with an instance of each.
const CONTROLLERS: &[&str] = &[
    "\
NAMESPACE Control
FUNCTION_BLOCK PID
VAR
    Output : REAL;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE

FUNCTION_BLOCK TunedPid EXTENDS Control.PID
END_FUNCTION_BLOCK

FUNCTION_BLOCK PID
VAR
    Output : REAL;
END_VAR
END_FUNCTION_BLOCK
",
    "\
PROGRAM Loop
VAR
    TIC101 : Control.PID;
    TIC102 : TunedPid;
    Own : PID;
    Speed : REAL;
END_VAR
END_PROGRAM
",
];

/// An instance is of its block, named with the block's namespaces, `Control.PID`, and of each
/// block that it derives from, in any letter case; a block outside any namespace is named by its
/// own name. A value, a program instance and a namespace are instances of nothing. This is how the
/// runtime asks it of the compiled program (`ProgramRead::is_a`), for a plant's `pid:`
/// (specification 46 §13.2). Catches a block named without its namespace, so that another block
/// `PID` passes for the Control library's, a base left out, and a program taken for a block's
/// instance.
#[test]
fn an_instance_is_of_its_block_and_of_the_blocks_it_derives_from() {
    let project = Project::new(CONTROLLERS);
    let paths = ProgramPaths::new(&project.db, FileId(1));
    let of = |steps: &[PathStep<'_>], name: &str| paths.is_instance_of(steps, name);
    assert!(of(&[Name("Loop"), Name("TIC101")], "Control.PID"));
    assert!(of(&[Name("loop"), Name("tic101")], "CONTROL.pid"));
    assert!(!of(&[Name("Loop"), Name("TIC101")], "PID"));
    assert!(of(&[Name("Loop"), Name("TIC102")], "TunedPid"));
    assert!(of(&[Name("Loop"), Name("TIC102")], "Control.PID"));
    assert!(of(&[Name("Loop"), Name("Own")], "PID"));
    assert!(!of(&[Name("Loop"), Name("Own")], "Control.PID"));
    assert!(!of(&[Name("Loop"), Name("Speed")], "REAL"));
    assert!(!of(&[Name("Loop")], "Loop"));
    assert!(!of(&[Name("Control")], "Control"));
}
