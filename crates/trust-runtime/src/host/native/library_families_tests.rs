//! A library's block families join the program as specification 44 NX-23 and NX-24 and specification 48
//! RU-93 say; every expected order, place and refusal is theirs, worked out by hand.

use trust_hir::Dialect;
use trust_runtime_core::components::Component;
use trust_runtime_core::native::image::{
    Image, MemberDetail, SectionId, Target, TypeRecord, MEMBER_BYTES,
};
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::native::reflect::{type_is_a, walk_instances, Walk};

use super::super::front::Front;
use super::super::prepare::{generate, Generation, Prepared};
use super::super::{rust_pous, service_table};
use super::{of_program, Instance, LibraryCrate, Numbers, ProgramFamily, SystemNeed};
use crate::harness::SourceFile;

/// The library: a client, a server, a pipe that another family serves and a class, and a client of
/// another library's with an output that Comm's have not.
const LIBRARY: &str = "
NAMESPACE Comm
TYPE Cause : (NoFault := 0, Refused := 7) UDINT; END_TYPE
FUNCTION_BLOCK Client
VAR_INPUT
    Enable : BOOL;
    Port : UINT;
END_VAR
VAR_IN_OUT
    Rx : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Last : Cause;
END_VAR
VAR
    Calls : UDINT;
    Rows : ARRAY[1..2, 0..2] OF INT;
END_VAR
VAR CONSTANT
    Most : UINT := 4;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Server
VAR_INPUT
    Port : UINT;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Pipe
VAR_INPUT
    Name : STRING[20];
END_VAR
END_FUNCTION_BLOCK
CLASS Line
VAR
    Port : UINT;
END_VAR
END_CLASS
END_NAMESPACE
FUNCTION_BLOCK LayerClient EXTENDS Comm.Client
VAR_OUTPUT
    SockResult : UDINT;
END_VAR
VAR
    Spare : Comm.Client;
END_VAR
END_FUNCTION_BLOCK
";

/// A family of the crate that serves `kinds`, the members that it names of its first kind, and the port of
/// each other kind.
fn family(name: &str, kinds: &str, more: &str, members: &str) -> String {
    let others = kinds.split(", ").skip(1);
    let others = others.filter_map(|kind| kind.split_once(" = "));
    let others: String = others
        .map(|(kind, _)| {
            format!(
                "#[members(kind = {kind})]\n\
                 impl {kind} {{ const PORT: In<F{name}, u16> = In::new(\"Port\"); }}\n"
            )
        })
        .collect();
    format!(
        "#[trust_family(name = \"{name}\", version = 1{more})]\n\
         #[kinds({kinds})]\n\
         #[budget(exchange = \"20us\", operation = \"200us\", lifecycle = \"1ms\")]\n\
         #[stages(largest = 8)]\n\
         pub struct F{name};\n\
         #[members(kind = Client)]\n\
         impl Client {{ {members} }}\n{others}"
    )
}

const SOCKETS: &str = "Client = \"Comm.Client\", Server = \"Comm.Server\"";

/// The crate of the library Comm whose root file declares `families`, the types `names`.
fn comm(names: &str, families: &str) -> LibraryCrate {
    let folder = trust_test_support::unique_temp_path("library-families");
    std::fs::create_dir_all(&folder).expect("the folder");
    let root = folder.join("lib.rs");
    let text = format!("trust_plc::families!({names});\n{families}");
    std::fs::write(&root, text).expect("the root file");
    LibraryCrate {
        library: "Comm".into(),
        label: "libraries/comm/rust".into(),
        project: folder.clone(),
        sources: folder.join("comm/src"),
        package: "comm-net".into(),
        name: "comm_net".into(),
        families: rust_pous::families(&folder, &root).expect("the families"),
        folder,
    }
}

/// The sockets family with the members `members` of the client.
pub(in super::super) fn sockets(members: &str) -> LibraryCrate {
    comm("Fsockets", &family("sockets", SOCKETS, "", members))
}

pub(in super::super) const PORT: &str = "const PORT: In<Fsockets, u16> = In::new(\"Port\");";

/// The front of the library with `program`, which declares its program types and its configuration.
fn front(program: &str) -> Front {
    let sources = [
        SourceFile::with_path("comm/src/comm.st", LIBRARY),
        SourceFile::with_path("src/main.st", program),
    ];
    Front::analyze(&sources, &[], Dialect::Iec).expect("the program checks")
}

pub(in super::super) fn prepared(front: &Front) -> Prepared<'_> {
    let generation = Generation::for_target(Target::Aarch64);
    generate(front, &[], generation, false).expect("the program generates")
}

/// A program `Main` with the variables `vars`.
pub(in super::super) fn main(vars: &str) -> Front {
    front(&format!(
        "PROGRAM Main\nVAR\n{vars}\nEND_VAR\nEND_PROGRAM\n\
         CONFIGURATION Cell\nRESOURCE Station ON PLC\nTASK T (INTERVAL := T#10ms, PRIORITY := 1);\n\
         PROGRAM Main WITH T : Main;\nEND_RESOURCE\nEND_CONFIGURATION\n"
    ))
}

/// Refused or not, what `of_program` says of the crate `library` for the program of `front`.
fn refusal(library: LibraryCrate, front: &Front) -> String {
    let mut prepared = prepared(front);
    let error = of_program(&[library], front, &mut prepared.model).expect_err("a refusal");
    error.to_string()
}

/// NX-24: the program instances in the order of their names in the symbol table (Alpha before Beta,
/// which the configuration declares first), then the globals; in each by area, the retained area (5)
/// before the instances' (6) and the globals' (4) before the retained one, and there by offset, whatever
/// their kinds; the elements of an array with the last index fastest. A block inside another of the
/// family is not listed, and one of a type derived from a kind is. The kernel's own walk, by which
/// today's engines find their blocks, finds the same. Catches servers that take their clients in another
/// order than today, and a spare block inside a block that would be served beside it.
#[test]
fn the_instances_come_in_the_order_of_their_places() {
    let front = front(
        "TYPE Pair : STRUCT Mark : INT; Up : Comm.Server; Down : Comm.Client; END_STRUCT; END_TYPE
PROGRAM Station
VAR
    Late : ARRAY[1..2] OF Pair;
    Other : Comm.Pipe;
    Grid : ARRAY[0..1, 5..6] OF Comm.Server;
    Mine : LayerClient;
END_VAR
VAR RETAIN
    Kept : Comm.Client;
END_VAR
END_PROGRAM
CONFIGURATION Cell
VAR_GLOBAL
    Shared : Comm.Server;
END_VAR
VAR_GLOBAL RETAIN
    Held : Comm.Server;
END_VAR
RESOURCE Station ON PLC
TASK T (INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Beta WITH T : Station;
PROGRAM Alpha WITH T : Station;
END_RESOURCE
END_CONFIGURATION
",
    );
    let library = sockets(PORT);
    let mut prepared = prepared(&front);

    let (families, warned) =
        of_program(std::slice::from_ref(&library), &front, &mut prepared.model)
            .expect("the family");

    let [family] = families.as_slice() else {
        panic!("one family of the program");
    };
    let of = |instance: &str| {
        [
            ("Kept", 0),
            ("Late[1].Up", 1),
            ("Late[1].Down", 0),
            ("Late[2].Up", 1),
            ("Late[2].Down", 0),
            ("Grid[0,5]", 1),
            ("Grid[0,6]", 1),
            ("Grid[1,5]", 1),
            ("Grid[1,6]", 1),
            ("Mine", 0),
        ]
        .map(|(path, kind)| (format!("{instance}.{path}"), kind))
    };
    let mut expected: Vec<(String, usize)> = of("Alpha").into();
    expected.extend(of("Beta"));
    expected.extend([("Shared".into(), 1), ("Held".into(), 1)]);
    let found: Vec<_> = family
        .instances
        .iter()
        .map(|instance| (instance.path.clone(), instance.kind))
        .collect();
    assert_eq!(found, expected);
    let variable = |path: &str| {
        let mut instances = family.instances.iter();
        let instance = instances.find(|instance| instance.path == path);
        &*instance.expect(path).variable
    };
    // Of each program instance four clients and six servers, and the two globals.
    assert_eq!(family.counts(), [8, 14]);
    assert_eq!(variable("Beta.Late[2].Down"), "BETA.LATE");
    assert_eq!(variable("Shared"), "SHARED");
    assert!(warned.is_empty(), "{warned:?}");

    assert_eq!(places(family), walked(&mut prepared));
}

/// The path, the place and the type of each instance of `family`.
fn places(family: &ProgramFamily) -> Vec<(String, Place, u32)> {
    let instances = family.instances.iter().cloned();
    instances
        .map(|instance| {
            let Instance {
                path,
                area,
                offset,
                ty,
                ..
            } = instance;
            (path, Place::Area { area, offset }, ty.0)
        })
        .collect()
}

/// As [`places`], the clients and servers that the kernel's walk finds in the image of `prepared`, by
/// which today's engines find their blocks.
fn walked(prepared: &mut Prepared<'_>) -> Vec<(String, Place, u32)> {
    let Prepared {
        front,
        model,
        generated,
        ..
    } = prepared;
    let tables = service_table::program_tables(front, model, generated, Target::Aarch64);
    let tables = tables.expect("the tables");
    let image = Image::parse(&tables).expect("the image");
    let mut walked = Vec::new();
    walk_instances(&image, &mut |path, at| {
        let is = |name| type_is_a(&image, at.type_index, name).expect("a type");
        if !is("Comm.Client") && !is("Comm.Server") {
            return Walk::Descend;
        }
        walked.push((path.to_string(), at.place, at.type_index));
        Walk::Skip
    })
    .expect("the walk");
    walked
}

/// NX-24 and specification 44 §5.7: the `VAR_STAT` of a method lies in each instance of its block, an
/// inherited method's too, a program's method's in the program instance and a function's among the
/// globals, so the program holds the blocks there. Worked by hand: `Line` declares the client `Up` in
/// `Run`, and `Long` extends it with the server `Down` in `Serve`, so `Long` holds both, the base's first.
/// Catches a block that the build leaves out without a word, so that no scan ever serves it.
#[test]
fn a_block_in_a_method_s_static_variables_is_one_of_the_family_s() {
    let front = front(
        "NAMESPACE Cell
FUNCTION_BLOCK Line
METHOD PUBLIC Run
VAR_STAT
    Up : Comm.Client;
END_VAR
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE
FUNCTION_BLOCK Long EXTENDS Cell.Line
METHOD PUBLIC Serve
VAR_STAT
    Down : Comm.Server;
END_VAR
END_METHOD
END_FUNCTION_BLOCK
FUNCTION Ask : BOOL
VAR_STAT
    Once : Comm.Client;
END_VAR
Ask := FALSE;
END_FUNCTION
PROGRAM Main
VAR
    Lines : ARRAY[1..2] OF Cell.Line;
    Last : Long;
    asked : BOOL;
END_VAR
METHOD PRIVATE Own
VAR_STAT
    Mine : Comm.Client;
END_VAR
END_METHOD
Lines[1].Run();
Last.Serve();
Own();
asked := Ask();
END_PROGRAM
CONFIGURATION Cell1
RESOURCE Station ON PLC
TASK T (INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM P1 WITH T : Main;
END_RESOURCE
END_CONFIGURATION
",
    );
    let library = sockets(PORT);
    let mut prepared = prepared(&front);
    let (families, warned) =
        of_program(std::slice::from_ref(&library), &front, &mut prepared.model)
            .expect("the family");
    let [family] = families.as_slice() else {
        panic!("one family of the program");
    };
    let paths: Vec<_> = family.instances.iter().map(|one| &*one.path).collect();
    assert_eq!(
        paths,
        [
            "P1.Lines[1].__STAT::Cell.Line::Run::Up",
            "P1.Lines[2].__STAT::Cell.Line::Run::Up",
            "P1.Last.__STAT::Cell.Line::Run::Up",
            "P1.Last.__STAT::Long::Serve::Down",
            "P1.__STAT::Main::Own::Mine",
            "__STAT::Ask::Once",
        ]
    );
    assert_eq!(family.counts(), [5, 1]);
    assert!(warned.is_empty(), "{warned:?}");
    assert_eq!(places(family), walked(&mut prepared));
}

/// NX-25: a member's number is its place in the list that the type table gives the instance's own type,
/// inherited members first; an optional member has one in the types that have it. Catches a scan that
/// reads another member than its library's code names, in a derived block above all.
#[test]
fn a_member_s_number_is_its_place_in_the_type_of_the_instance() {
    let front = main("Plain : Comm.Client; Layer : LayerClient; Again : Comm.Client;");
    let library = sockets(
        "const RESULT: Optional<Out<Fsockets, u32>> = Optional::new(\"SockResult\");
         const RX: Buf<Fsockets> = Buf::new(\"rx\");
         const ENABLE: In<Fsockets, bool> = In::new(\"Enable\");
         const LAST: Out<Fsockets, u32> = Out::new(\"Last\");
         const CALLS: Out<Fsockets, u32> = Out::new(\"Calls\");
         const ROWS: In<Fsockets, Array<Array<i16, 0, 3>, 1, 2>> = In::new(\"Rows\");
         const MOST: In<Fsockets, u16> = In::new(\"Most\");",
    );
    let mut prepared = prepared(&front);

    let (families, warned) =
        of_program(std::slice::from_ref(&library), &front, &mut prepared.model)
            .expect("the family");

    assert!(warned.is_empty(), "{warned:?}");
    let numbers = &families[0].numbers;
    assert_eq!(numbers.len(), 2, "a type is listed once: {numbers:?}");
    let Prepared {
        front,
        model,
        generated,
        ..
    } = &mut prepared;
    let tables = service_table::program_tables(front, model, generated, Target::Aarch64);
    let tables = tables.expect("the tables");
    let image = Image::parse(&tables).expect("the image");
    let details = image.section_bytes(SectionId::Types);
    let read = |numbers: &Numbers| -> Vec<String> {
        let types = image.table::<TypeRecord>().expect("the types");
        let block = types.get(numbers.ty.0).expect("the block");
        let named = numbers.members.iter().map(|number| {
            let Some(number) = number else {
                return "none".to_string();
            };
            assert!(*number < block.count, "the number of a member");
            let member = &details[block.detail as usize + *number as usize * MEMBER_BYTES..];
            let name = image.string(MemberDetail::read(member).name);
            name.expect("a name").to_string()
        });
        named.collect()
    };
    let common = ["Rx", "Enable", "Last", "Calls", "Rows", "Most"];
    let with = |first: &str| -> Vec<String> {
        let common = common.iter().map(ToString::to_string);
        std::iter::once(first.to_string()).chain(common).collect()
    };
    assert_eq!(read(&numbers[0]), with("none"));
    assert_eq!(read(&numbers[1]), with("SockResult"));
}

/// RU-93: a member that the code names as another than it is refuses the build, naming the block and
/// the member. Catches a library whose code writes an input of the program, or takes a wider value than
/// the member has, which only a run would show.
#[test]
fn a_member_that_does_not_fit_is_refused() {
    let front = main("Up : Comm.Client;");
    for (constant, wrong) in [
        (
            "const A: In<Fsockets, bool> = In::new(\"Absent\");",
            "the member `Absent` of `Comm.Client` does not exist",
        ),
        (
            // The compiler's own first member of a block that another block extends, a UDINT.
            "const A: In<Fsockets, u32> = In::new(\"__CLASS\");",
            "the member `__CLASS` of `Comm.Client` does not exist",
        ),
        (
            "const A: In<Fsockets, u32> = In::new(\"Port\");",
            "the member `Port` of `Comm.Client` has the type UINT, and the code names the type UDINT",
        ),
        (
            "const A: Out<Fsockets, u16> = Out::new(\"Last\");",
            "has the type Comm.Cause with values of type UDINT, and the code names the type UINT",
        ),
        (
            "const A: Optional<Out<Fsockets, u16>> = Optional::new(\"Last\");",
            "has the type Comm.Cause with values of type UDINT, and the code names the type UINT",
        ),
        (
            "const A: In<Fsockets, Array<i16, 1, 6>> = In::new(\"Rows\");",
            "and the code names the type ARRAY[1..6] OF INT",
        ),
        (
            "const A: In<Fsockets, Array<Array<i16, 1, 3>, 1, 2>> = In::new(\"Rows\");",
            "the member `Rows` of `Comm.Client` has the type",
        ),
        (
            "const A: Out<Fsockets, u16> = Out::new(\"Port\");",
            "is an input, which only the program writes",
        ),
        (
            "const A: Out<Fsockets, u16> = Out::new(\"Most\");",
            "is a constant, which nothing writes",
        ),
        (
            "const A: In<Fsockets, u16> = In::new(\"Rx\");",
            "is an in-out member, which only a `Buf` names",
        ),
        (
            "const A: Buf<Fsockets> = Buf::new(\"Rows\");",
            "is no in-out `ARRAY[*] OF BYTE`, which a `Buf` names",
        ),
    ] {
        let message = refusal(sockets(constant), &front);
        assert!(message.contains(wrong), "{constant}: {message}");
        assert!(message.contains("sockets of the library Comm"), "{message}");
        assert_eq!(message.lines().count(), 1, "{message}");
    }
}

/// Specification 49 §14 item 2: a member of the program's own block may bear a name that a library's
/// code gives an optional member. With another type it is the program's alone, and the build warns.
/// Catches a program that no longer builds because a library learned a new name, and a layer whose result
/// is lost without a word.
#[test]
fn an_optional_member_of_another_type_is_the_program_s_own() {
    let front = front(
        "FUNCTION_BLOCK Own EXTENDS Comm.Client VAR_OUTPUT SockResult : STRING[8]; END_VAR END_FUNCTION_BLOCK
PROGRAM Main VAR Up : Own; END_VAR END_PROGRAM
CONFIGURATION Cell RESOURCE Station ON PLC TASK T (INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Main WITH T : Main; END_RESOURCE END_CONFIGURATION
",
    );
    let library =
        sockets("const RESULT: Optional<Out<Fsockets, u32>> = Optional::new(\"SockResult\");");
    let mut prepared = prepared(&front);

    let (families, warned) =
        of_program(std::slice::from_ref(&library), &front, &mut prepared.model)
            .expect("the family");

    assert_eq!(families[0].numbers[0].members, [None]);
    let [warning] = warned.as_slice() else {
        panic!("one warning: {warned:?}");
    };
    let what =
        "the member `SockResult` of `Own` has the type STRING[8], and the code names the type \
                UDINT: the library's code takes the block as one without it";
    assert!(warning.contains(what), "{warning}");
}

/// NX-24: at most 32 steps lead to an instance, and a family serves its `max_instances` at most; the
/// build names what passes either. Here the array's element is the first step and each member `A` one
/// more. Catches a block that the runtime leaves without effect, without a word.
#[test]
fn what_no_runtime_serves_is_refused() {
    let nested = |steps: usize| {
        let mut types = String::from("TYPE\n");
        for step in 1..steps {
            let inner = if step + 1 == steps {
                "Comm.Client".to_string()
            } else {
                format!("Level{}", step + 1)
            };
            types.push_str(&format!("Level{step} : STRUCT A : {inner}; END_STRUCT;\n"));
        }
        front(&format!(
            "{types}END_TYPE\nPROGRAM Main VAR Deep : ARRAY[7..7] OF Level1; END_VAR END_PROGRAM
CONFIGURATION Cell RESOURCE Station ON PLC TASK T (INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Main WITH T : Main; END_RESOURCE END_CONFIGURATION
"
        ))
    };
    let library = sockets(PORT);
    let deepest = nested(32);
    let mut most = prepared(&deepest);
    let families = of_program(std::slice::from_ref(&library), &deepest, &mut most.model);
    let families = families.expect("32 steps").0;
    let path = format!("Main.Deep[7]{}", ".A".repeat(31));
    assert_eq!(families[0].instances[0].path, path);

    let message = refusal(library, &nested(33));
    let path = format!(
        "its block Main.Deep[7]{} lies more than 32",
        ".A".repeat(32)
    );
    assert!(message.contains(&path), "{message}");

    let served = main("Many : ARRAY[1..3] OF Comm.Client;");
    let limited = |most: &str| comm("Fsockets", &family("sockets", SOCKETS, most, PORT));
    let mut all = prepared(&served);
    let enough = [limited(", max_instances = 3")];
    assert!(of_program(&enough, &served, &mut all.model).is_ok());
    let message = refusal(limited(", max_instances = 2"), &served);
    let counted = "the program has 3 of its blocks, and it serves 2 at most";
    assert!(message.contains(counted), "{message}");
}

/// NX-34: a kind is a function block that has one family and derives from no other kind; and a family
/// without an instance is no part of the program (NX-23). Catches a block that two families would each
/// serve, and a program that carries the code of blocks it does not have.
#[test]
fn a_kind_has_one_family() {
    let front = main("Up : Comm.Client;");
    let pipes = "Client = \"Comm.Pipe\"";
    let name = "const NAME: In<Fpipes, Str<20>> = In::new(\"Name\");";
    let both = format!(
        "{}{}",
        family("sockets", SOCKETS, "", PORT),
        family("pipes", pipes, "", name).replace("Client {", "crate::pipes::Client {")
    );
    let library = comm("Fpipes, Fsockets", &both);
    let mut prepared = prepared(&front);
    let (families, _) = of_program(std::slice::from_ref(&library), &front, &mut prepared.model)
        .expect("the families");
    let names: Vec<_> = families
        .iter()
        .map(|family| &*family.declared.family.name)
        .collect();
    assert_eq!(names, ["sockets"]);
    let mut types = prepared.model.types.all();
    assert!(!types.any(|(_, info)| info.name.eq_ignore_ascii_case("Comm.Pipe")));
    // Its rules hold all the same: whoever selects the library later must find it whole.
    let misspelt = both.replace("\"Name\"", "\"Nam\"");
    let message = refusal(comm("Fpipes, Fsockets", &misspelt), &front);
    let wrong = "pipes of the library Comm: the member `Nam` of `Comm.Pipe` does not exist";
    assert!(message.contains(wrong), "{message}");

    for (kinds, wrong) in [
        (
            "Client = \"Comm.Client\", Other = \"Comm.Missing\"",
            "its kind `Comm.Missing` is no function block",
        ),
        (
            "Client = \"Comm.Client\", Other = \"Comm.Cause\"",
            "its kind `Comm.Cause` is no function block",
        ),
        (
            "Client = \"Comm.Client\", Other = \"Comm.Line\"",
            "its kind `Comm.Line` is no function block",
        ),
        (
            "Client = \"Comm.Client\", Other = \"LayerClient\"",
            "its kind `LayerClient` derives from `Comm.Client`, which is a kind too",
        ),
    ] {
        let library = comm("Fsockets", &family("sockets", kinds, "", PORT));
        let message = refusal(library, &front);
        assert!(message.contains(wrong), "{message}");
        assert_eq!(message.lines().count(), 1, "{message}");
    }
    let port = PORT.replace("Fsockets", "Fpipes");
    let twice = both
        .replace("Comm.Pipe", "Comm.Server")
        .replace(name, &port);
    let message = refusal(comm("Fpipes, Fsockets", &twice), &front);
    assert!(
        message.contains("its kind `Comm.Server` belongs to the block family"),
        "{message}"
    );
}

/// RU-93: a family names the system families that its code calls by their components, with `_` for each `-`;
/// a name that is none is refused with the names that are, also for a family that the program does not
/// use. Here the program has a server, whose family needs `net` and, for its clients, `ethernet_frames`.
/// Catches a misspelt need that a library's author never hears of, a component of the runtime that is no
/// system family, and a need that loses its kind or its version.
#[test]
fn a_family_names_the_system_families_that_its_code_calls() {
    let needing = |needs: &str| {
        let family = family("sockets", SOCKETS, "", PORT);
        let family = family.replace("#[budget", &format!("#[needs({needs})]\n#[budget"));
        comm("Fsockets", &family)
    };
    let served = main("Up : Comm.Server;");
    let library = [needing("net = 2, Client: ethernet_frames = 1")];
    let mut program = prepared(&served);
    let families = of_program(&library, &served, &mut program.model)
        .expect("the needs are known")
        .0;
    let need = |kind, system, version| SystemNeed {
        kind,
        system,
        version,
    };
    assert_eq!(
        families[0].needs,
        [
            need(None, Component::Net, 2),
            need(Some(0), Component::EthernetFrames, 1)
        ]
    );

    let without = main("Count : INT;");
    for system in ["nets", "gpio", "ethernet_frame"] {
        let message = refusal(needing(&format!("{system} = 1")), &without);
        let named = format!(
            "it needs `{system}`, which is no system family of the runtime; they are net, serial, can, \
             ethernet_frames, opcua_stack (specification 48 RU-93)"
        );
        assert!(message.contains(&named), "{message}");
    }
}

/// RU-93: a kind is a block of the library's own Structured Text. Catches a library that takes over a block
/// of the project, or of another library, which bears the name that its code expects.
#[test]
fn a_kind_is_a_block_of_its_own_library() {
    let own = "FUNCTION_BLOCK Own VAR_INPUT Port : UINT; END_VAR END_FUNCTION_BLOCK";
    let main = "PROGRAM Main VAR Up : Own; END_VAR END_PROGRAM
CONFIGURATION Cell RESOURCE Station ON PLC TASK T (INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Main WITH T : Main; END_RESOURCE END_CONFIGURATION
";
    for file in ["src/own.st", "other/src/own.st", "comm/src2/own.st"] {
        let sources = [
            SourceFile::with_path("comm/src/comm.st", LIBRARY),
            SourceFile::with_path(file, own),
            SourceFile::with_path("src/main.st", main),
        ];
        let front = Front::analyze(&sources, &[], Dialect::Iec).expect("the program checks");
        let claims = comm("Fsockets", &family("sockets", "Client = \"Own\"", "", PORT));
        let message = refusal(claims, &front);
        let wrong = format!(
            "its kind `Own` is declared in {file}, outside the library's Structured Text in comm/src"
        );
        assert!(message.contains(&wrong), "{message}");
        assert_eq!(message.lines().count(), 1, "{message}");
    }
}
