//! Specification 11 §6.8.1a, "Values by name": the values of I/O devices as variables of the program.

use std::path::PathBuf;

use super::{
    bus_channels, channels_in_the_program, gains_values, modbus_values, names_in_the_program,
    place, refusals, DeviceValue, Placed, Refusal, IO_DECLARATIONS,
};
use crate::bundle_builder::device_variables::WITHOUT_DEVICE;
use crate::harness::CompileSession;

struct Project(PathBuf);

impl Project {
    fn new(sources: &[(&str, &str)]) -> Self {
        let project = Self(trust_test_support::unique_temp_path("io-variables"));
        std::fs::create_dir_all(project.0.join("src")).expect("the sources' folder");
        for (path, text) in sources {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(path, text).expect("a file");
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    /// What saving `text` over `stored` gives, with its declarations written.
    fn save(&self, stored: Option<&str>, text: &str) -> String {
        let Placed { text, declared } = place(&self.0, stored, text).expect("the text is taken");
        for (path, text) in declared {
            match text {
                Some(text) => {
                    std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
                    std::fs::write(path, text).expect("the declarations");
                }
                None => std::fs::remove_file(path).expect("a file that goes"),
            }
        }
        text
    }

    /// The declarations of `path`, one line for each variable, without the comments behind them.
    fn declared(&self, path: &str) -> Vec<String> {
        self.read(path)
            .lines()
            .filter(|line| line.contains(" : ") && line.starts_with("    "))
            .map(|line| {
                line.split(" (*")
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            })
            .collect()
    }

    fn builds(&self) {
        let sources =
            crate::bundle_builder::collect_project_source_files(&self.0, &[]).expect("sources");
        CompileSession::from_sources(sources)
            .declarations()
            .expect("the program builds");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const MAIN: (&str, &str) = ("src/Main.st", "PROGRAM Main\nEND_PROGRAM\n");

/// A file with one Modbus device that has these values.
fn meter(input: &str, output: &str) -> String {
    format!(
        "[[io.drivers]]\nname = \"modbus-tcp\"\n[io.drivers.params]\naddress = \"192.168.1.50:502\"\n\
         input_points = [{input}]\noutput_points = [{output}]\n"
    )
}

/// The places of a list of values: byte and bit.
fn places(text: &str, driver: usize, list: &str) -> Vec<(i64, Option<i64>)> {
    let table: toml::Table = text.parse().expect("an io.toml");
    let number = |value: &toml::Value, key: &str| value.get(key).and_then(toml::Value::as_integer);
    table["io"]["drivers"][driver]["params"][list]
        .as_array()
        .expect("a list")
        .iter()
        .map(|value| {
            (
                number(value, "image_offset").expect("a place"),
                number(value, "image_bit"),
            )
        })
        .collect()
}

/// Worked out by hand: `Level` is an INT at the first free byte, 0; `Temperature`, a REAL, starts at a
/// multiple of four behind it, 4; `Running` and `Fault`, two `bool`s that follow each other, share byte 8.
/// The output direction counts for itself. Catches a value without a place, one that shares the bytes of
/// another, a REAL that is not where `%ID` can be, and a declaration that the program does not build with.
#[test]
fn values_get_places_of_their_own_and_a_declaration() {
    let program = "PROGRAM Main\nVAR_EXTERNAL\n    Level : INT;\n    Temperature : REAL;\n    Running : BOOL;\n    \
                   Fault : BOOL;\n    Setpoint : UINT;\nEND_VAR\nIF Running AND NOT Fault THEN\n    Setpoint := \
                   INT_TO_UINT(Level);\nEND_IF;\nEND_PROGRAM\n";
    let project = Project::new(&[("src/Main.st", program)]);
    let text = project.save(
        None,
        &meter(
            "{ name = \"Level\", function = \"read_holding_registers\", address = 4, data_type = \"i16\" }, \
             { name = \"Temperature\", address = 10, data_type = \"f32\" }, \
             { name = \"Running\", function = \"read_coils\", address = 0 }, \
             { name = \"Fault\", function = \"read_discrete_inputs\", address = 1 }",
            "{ name = \"Setpoint\", address = 20 }",
        ),
    );
    assert_eq!(
        places(&text, 0, "input_points"),
        [(0, None), (4, None), (8, Some(0)), (8, Some(1))]
    );
    assert_eq!(places(&text, 0, "output_points"), [(0, None)]);
    assert_eq!(
        project.read(IO_DECLARATIONS),
        "(* The variables that this project's I/O devices exchange. Devices & Connections keeps this file:\n   \
         a change made here is gone after the next one made there. *)\n\
         VAR_GLOBAL\n    (* Modbus TCP: 192.168.1.50:502 *)\n    \
         Level AT %IW0 : INT; (* holding register 4 *)\n    \
         Temperature AT %ID4 : REAL; (* input register 10 *)\n    \
         Running AT %IX8.0 : BOOL; (* coil 0 *)\n    \
         Fault AT %IX8.1 : BOOL; (* discrete input 1 *)\n    \
         Setpoint AT %QW0 : UINT; (* holding register 20 *)\nEND_VAR\n"
    );
    project.builds();
    assert_eq!(
        place(&project.0, Some(&text), &text),
        Ok(Placed {
            text: text.clone(),
            declared: Vec::new()
        }),
        "the same file changes nothing"
    );
}

/// A place is behind every one that is taken: the bytes of a CAN frame (0 to 7), of a pin (`%IX9.3`), of
/// the program, whose array of ten bytes at `%IB12` ends before 22, and of another value, turned off or
/// not (22 and 23). The next INT is at 24. For the outputs the safe state names `%QW6`, so the next one is
/// at 8. A device that exchanges the whole image has no place. Catches two devices that fill one variable,
/// and an output that takes the safe value of another one.
#[test]
fn a_new_value_is_behind_everything_that_has_a_place() {
    let globals = "VAR_GLOBAL\n    Buffer AT %IB12 : ARRAY [0..9] OF BYTE;\nEND_VAR\n";
    let project = Project::new(&[MAIN, ("src/Globals.st", globals)]);
    let others = "[[io.drivers]]\nname = \"can\"\n[io.drivers.params]\ninterface = \"can0\"\nbitrate = 250000\n\
                  receive = [{ id = 256, length = 8, address = \"%IB0\" }]\n\n\
                  [[io.drivers]]\nname = \"gpio\"\n[io.drivers.params]\ninputs = [{ address = \"%IX9.3\", line = 17 }]\n\n\
                  [[io.drivers]]\nname = \"modbus-tcp\"\nenabled = false\n[io.drivers.params]\naddress = \"192.168.1.51:502\"\n\
                  input_points = [{ address = 0, image_offset = 22 }]\noutput_points = []\n\n\
                  [[io.drivers]]\nname = \"modbus-tcp\"\n[io.drivers.params]\naddress = \"192.168.1.52:502\"\n\n\
                  [[io.safe_state]]\naddress = \"%QW6\"\nvalue = \"0\"\n\n";
    let value = "{ name = \"Level\", address = 4, data_type = \"i16\" }";
    let text = project.save(
        None,
        &format!("{others}{}", meter(value, "{ address = 4 }")),
    );
    assert_eq!(places(&text, 4, "input_points"), [(24, None)]);
    assert_eq!(places(&text, 4, "output_points"), [(8, None)]);
    assert!(
        text.starts_with(others),
        "the rest of the file stays: {text}"
    );
}

/// An EtherCAT bus begins at byte 0 of both directions. The value `Valve` stood there, so it moves behind
/// the bus's one byte, to `%QX1.0`, and its declaration and its safe value follow; a value that the program
/// reads by its address has no name that could follow, so it keeps its place. Catches a valve that is
/// switched by a terminal's output, and a safe value that is written to that terminal.
#[test]
fn values_and_their_safe_values_move_behind_a_new_bus() {
    let project = Project::new(&[(
        "src/Main.st",
        "PROGRAM Main\nVAR_EXTERNAL\n    Valve : BOOL;\nEND_VAR\nValve := TRUE;\nEND_PROGRAM\n",
    )]);
    let valve = "{ name = \"Valve\", address = 3, function = \"write_single_coil\" }";
    let safe = "\n[[io.safe_state]]\naddress = \"%QX0.0\" # closed\nvalue = \"FALSE\"\n";
    let alone = project.save(None, &meter("{ address = 0, image_offset = 0 }", valve));
    let alone = format!("{alone}{safe}");
    assert_eq!(
        project.declared(IO_DECLARATIONS),
        ["Valve AT %QX0.0 : BOOL;"]
    );
    let bus =
        "[[io.drivers]]\nname = \"ethercat\"\n[io.drivers.params]\nadapter = \"mock\"\nmodules = [\
               { model = \"EK1100\", slot = 0 }, { model = \"EL2008\", slot = 1 }]\n\
               selected_channels = [\"ethercat.slot1.channel0\"]\n\n";
    let with_bus = project.save(Some(&alone), &format!("{bus}{alone}"));
    assert_eq!(places(&with_bus, 1, "output_points"), [(1, Some(0))]);
    assert_eq!(places(&with_bus, 1, "input_points"), [(0, None)]);
    assert!(
        with_bus.contains("address = \"%QX1.0\" # closed\n"),
        "{with_bus}"
    );
    assert_eq!(
        project.declared(IO_DECLARATIONS),
        [
            "EL2008_1_Channel_1 AT %QX0.0 : BOOL;",
            "Valve AT %QX1.0 : BOOL;"
        ]
    );
    project.builds();
    // The bus stays where it is, and so does a value that was moved behind it.
    let longer = with_bus.replace(
        "{ model = \"EL2008\", slot = 1 }]",
        "{ model = \"EL2008\", slot = 1 }, { model = \"EL1008\", slot = 2 }]",
    );
    let again = project.save(Some(&with_bus), &longer);
    assert_eq!(places(&again, 1, "output_points"), [(1, Some(0))]);
}

/// Each terminal has whole bytes of its own, as on the bus: two EL1004 with four channels take two bytes,
/// so the first channel of the second one is `%IX1.0`. A channel is counted from 1, its name says the
/// terminal and its place, and where the program has a variable of that name, it gets the next one. A
/// channel that the terminal does not have has no variable. Catches a channel that shows the value of
/// another terminal, and a build that ends with two variables of one name.
#[test]
fn channels_are_variables_at_the_place_of_their_terminal() {
    let project = Project::new(&[
        MAIN,
        (
            "src/Globals.st",
            "VAR_GLOBAL\n    EL1004_2_Channel_1 : INT;\nEND_VAR\n",
        ),
    ]);
    let bus = "[io]\ndriver = \"ethercat\"\n\n[io.params]\nadapter = \"eth0\"\nmodules = [\
               { model = \"EK1100\" }, { model = \"EL1004\", channels = 4 }, { model = \"EL1004\", channels = 4 }]\n\
               selected_channels = [\"ethercat.slot2.channel0\", \"ethercat.slot1.channel3\", \"ethercat.slot1.channel4\"]\n";
    let text = project.save(None, bus);
    assert_eq!(text, bus, "a bus gets no place in the file");
    assert_eq!(
        project.declared(IO_DECLARATIONS),
        [
            "EL1004_1_Channel_4 AT %IX0.3 : BOOL;",
            "EL1004_2_Channel_1_2 AT %IX1.0 : BOOL;"
        ]
    );
    project.builds();
}

/// A bus with one input terminal at `%IX0`, and two output terminals at `%QX0` and `%QX1`.
fn bus(channels: &str) -> String {
    format!(
        "[io]\ndriver = \"ethercat\"\n\n[io.params]\nadapter = \"eth0\"\nmodules = [{{ model = \"EK1100\" }}, \
         {{ model = \"EL1008\" }}, {{ model = \"EL2008\" }}, {{ model = \"EL2008\" }}]\n\
         selected_channels = [{channels}]\n"
    )
}

/// The parameters of the first device of `text`.
fn first_device(text: &str) -> toml::Value {
    super::file_devices(text).remove(0).params
}

/// The program has `Start` at `%IX0.1` and `Lamp` at `%QX0.0` itself, and all of `%QB1` as `Lamps`: these
/// channels get no second variable, and the choice names the program's. An input beside `Start` gets one,
/// though the program also reads the whole byte. Catches a second variable at an output, of which the one
/// declared last decides what the terminal switches: the lamp then stays off.
#[test]
fn a_channel_that_the_program_has_a_variable_for_gets_no_second_one() {
    let main = "PROGRAM Main\nVAR\n    Start AT %IX0.1 : BOOL;\n    Lamp AT %QX0.0 : BOOL;\nEND_VAR\nLamp := \
                Start;\nEND_PROGRAM\n";
    let globals = "VAR_GLOBAL\n    Lamps AT %QB1 : BYTE;\n    Inputs AT %IB0 : BYTE;\nEND_VAR\n";
    let project = Project::new(&[("src/Main.st", main), ("src/Globals.st", globals)]);
    let text = bus(
        "\"ethercat.slot1.channel0\", \"ethercat.slot1.channel1\", \"ethercat.slot2.channel0\", \
         \"ethercat.slot2.channel1\", \"ethercat.slot3.channel4\"",
    );
    project.save(None, &text);
    assert_eq!(
        project.declared(IO_DECLARATIONS),
        [
            "EL1008_1_Channel_1 AT %IX0.0 : BOOL;",
            "EL2008_2_Channel_2 AT %QX0.1 : BOOL;"
        ]
    );
    project.builds();
    let names = channels_in_the_program(&project.0, &first_device(&text));
    let name = |path: &str| names.get(path).map(String::as_str);
    assert_eq!(name("ethercat.slot1.channel0"), Some("EL1008_1_Channel_1"));
    assert_eq!(name("ethercat.slot1.channel1"), Some("Start"));
    assert_eq!(name("ethercat.slot1.channel2"), None);
    assert_eq!(name("ethercat.slot2.channel0"), Some("Lamp"));
    assert_eq!(name("ethercat.slot2.channel1"), Some("EL2008_2_Channel_2"));
    assert_eq!(name("ethercat.slot3.channel7"), Some("Lamps"));
}

/// truST declared the channel, and the program uses it by that name. A variable that the user writes at the
/// same place later takes it away only once the program has stopped using it. Catches a program that no
/// longer builds, or an output that nothing switches any more, after a save of something else.
#[test]
fn a_channel_keeps_its_variable_while_the_program_uses_it() {
    let main = |more: &str, used: &str| {
        format!(
            "PROGRAM Main\nVAR_EXTERNAL\n    EL2008_2_Channel_1 : BOOL;\nEND_VAR\n{more}{used} := TRUE;\nEND_PROGRAM\n"
        )
    };
    let project = Project::new(&[("src/Main.st", &main("", "EL2008_2_Channel_1"))]);
    let text = bus("\"ethercat.slot2.channel0\"");
    let declared = ["EL2008_2_Channel_1 AT %QX0.0 : BOOL;"];
    project.save(None, &text);
    assert_eq!(project.declared(IO_DECLARATIONS), declared);
    let lamp = "VAR\n    Lamp AT %QX0.0 : BOOL;\nEND_VAR\n";
    project.write("src/Main.st", &main(lamp, "EL2008_2_Channel_1"));
    project.save(Some(&text), &text);
    assert_eq!(project.declared(IO_DECLARATIONS), declared);
    let own =
        "PROGRAM Main\nVAR\n    Lamp AT %QX0.0 : BOOL;\nEND_VAR\nLamp := TRUE;\nEND_PROGRAM\n";
    project.write("src/Main.st", own);
    project.save(Some(&text), &text);
    assert_eq!(project.read(IO_DECLARATIONS), "");
}

/// The values of an older project have no names. The program has the first one as its own `Valve`, which is
/// the name that a form shows, and no other one is taken for it: `Valve` stays the program's variable, and
/// nothing is declared. The coil is one bit of `Lamps`, which has no name of its own to give. Catches a
/// second variable at the valve's output, which would keep it closed.
#[test]
fn a_value_has_the_name_of_the_programs_variable_at_its_place() {
    let main = "PROGRAM Main\nVAR\n    Valve AT %QW0 : INT;\nEND_VAR\nValve := 5;\nEND_PROGRAM\n";
    let globals = "VAR_GLOBAL\n    Lamps AT %QB2 : BYTE;\nEND_VAR\n";
    let project = Project::new(&[("src/Main.st", main), ("src/Globals.st", globals)]);
    let value = |valve: &str, coil: &str| {
        meter(
            "",
            &format!(
                "{{ {valve}address = 3, data_type = \"i16\", image_offset = 0 }}, {{ {coil}address = 7, \
                 function = \"write_multiple_coils\", image_offset = 2, image_bit = 3 }}"
            ),
        )
    };
    let stored = value("", "");
    assert_eq!(
        names_in_the_program(&project.0, &first_device(&stored)),
        [("output_points", 0, "Valve".to_owned())]
    );
    let drive = value("name = \"Drive\", ", "name = \"Horn\", ");
    assert_eq!(
        refused_name(&project, Some(&stored), &drive),
        [
            (
                "output_points[0].name".to_owned(),
                "The program calls this value Valve already. Enter that name.".to_owned()
            ),
            (
                "output_points[1].name".to_owned(),
                "The program writes this value with Lamps already. Remove it here and add it again, then \
                 it gets a place of its own."
                    .to_owned()
            ),
        ]
    );
    let named = value("name = \"Valve\", ", "");
    assert_eq!(project.save(Some(&stored), &named), named);
    assert_eq!(project.read(IO_DECLARATIONS), "");
    project.builds();
}

/// `Level` is the program's own variable, an INT at `%IW0`. An EtherCAT bus that takes this byte does not move
/// it, because the program's declaration would not follow, and a REAL needs another place than the program
/// gives it. Catches a value that leaves the variable of the program behind without a word.
#[test]
fn a_value_that_is_the_programs_variable_stays_at_its_place() {
    let globals = "VAR_GLOBAL\n    Level AT %IW0 : INT;\nEND_VAR\n";
    let project = Project::new(&[MAIN, ("src/Globals.st", globals)]);
    let level = |data_type: &str| {
        meter(
            &format!(
                "{{ name = \"Level\", address = 0, data_type = \"{data_type}\", image_offset = 0 }}"
            ),
            "",
        )
    };
    let stored = level("i16");
    let bus =
        "[[io.drivers]]\nname = \"ethercat\"\n[io.drivers.params]\nadapter = \"mock\"\nmodules = [\
               { model = \"EK1100\" }, { model = \"EL1008\" }]\n\n";
    let with_bus = project.save(Some(&stored), &format!("{bus}{stored}"));
    assert_eq!(places(&with_bus, 1, "input_points"), [(0, None)]);
    assert_eq!(project.read(IO_DECLARATIONS), "");
    assert_eq!(
        refused_name(&project, Some(&stored), &level("f32")),
        [(
            "input_points[0].data_type".to_owned(),
            "The program has Level as INT. Change it there first.".to_owned()
        )]
    );
    let real = "VAR_GLOBAL\n    Level AT %ID0 : REAL;\nEND_VAR\n";
    project.write("src/Globals.st", real);
    assert_eq!(project.save(Some(&stored), &level("f32")), level("f32"));
    assert_eq!(project.read(IO_DECLARATIONS), "");
}

/// `Level` becomes a REAL, which needs four bytes where the INT had two: it takes the next free place, 4,
/// behind `Speed` at 2. Typed again as an INT without a place, `Speed` gets the one that it had. Catches a
/// value whose new type reaches into the next one, which the driver then refuses with an address that the
/// user never typed.
#[test]
fn a_value_moves_only_when_its_type_has_another_size() {
    let project = Project::new(&[MAIN]);
    let level = |data_type: &str, place: &str| {
        format!("{{ name = \"Level\", address = 0, data_type = \"{data_type}\"{place} }}")
    };
    let speed = "{ name = \"Speed\", address = 9, data_type = \"i16\" }";
    let first = project.save(None, &meter(&format!("{}, {speed}", level("i16", "")), ""));
    assert_eq!(places(&first, 0, "input_points"), [(0, None), (2, None)]);
    let wider = meter(
        &format!("{}, {speed}", level("f32", ", image_offset = 0")),
        "",
    );
    let second = project.save(Some(&first), &wider);
    assert_eq!(places(&second, 0, "input_points"), [(4, None), (2, None)]);
    let as_wide = meter(&level("u16", ", image_offset = 0"), "");
    let third = project.save(Some(&first), &as_wide);
    assert_eq!(places(&third, 0, "input_points"), [(0, None)]);
}

/// A `bool` that is added behind the last one takes the next bit of its byte, and the ninth starts a new
/// byte. Catches a byte for each `bool`, and a bit that two of them have.
#[test]
fn bools_that_follow_each_other_share_a_byte() {
    let project = Project::new(&[MAIN]);
    let bools = |count: usize| {
        (0..count)
            .map(|at| format!("{{ name = \"B{at}\", address = {at}, function = \"read_coils\" }}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let two = project.save(None, &meter(&bools(2), ""));
    let nine = project.save(Some(&two), &meter(&bools(9), ""));
    let expected: Vec<_> = (0..8)
        .map(|bit| (0, Some(bit)))
        .chain([(1, Some(0))])
        .collect();
    assert_eq!(places(&nine, 0, "input_points"), expected);
}

fn refused_name(project: &Project, stored: Option<&str>, text: &str) -> Vec<(String, String)> {
    let refused = refusals(&project.0, stored, text);
    assert_eq!(
        place(&project.0, stored, text).err().unwrap_or_default(),
        refused
    );
    refused
        .into_iter()
        .map(|Refusal { key, message, .. }| (key, message))
        .collect()
}

/// Each wrong name is refused at its field, with what to do. A name that the file has already is not, so
/// that an old mistake does not stop the change of another device. Catches a program that does not build
/// after a device was added, and a save of the address that is refused for a name nobody touched.
#[test]
fn a_name_that_the_program_cannot_have_is_refused_at_its_field() {
    let globals = "VAR_GLOBAL\n    Level : INT;\nEND_VAR\nTYPE Mode : (Off, On); END_TYPE\n";
    let project = Project::new(&[MAIN, ("src/Globals.st", globals)]);
    let already =
        |name: &str| format!("The program has a variable {name} already. Enter another name.");
    for (name, message) in [
        (
            "1st",
            "Use letters, digits and _. The first one is a letter.".to_owned(),
        ),
        (
            "Tank level",
            "Use letters, digits and _. The first one is a letter.".to_owned(),
        ),
        (
            "while",
            "while is a word of the language. Enter another name.".to_owned(),
        ),
        ("LEVEL", already("LEVEL")),
        ("Mode", already("Mode")),
        ("Main", already("Main")),
    ] {
        let text = meter(
            "",
            &format!("{{ name = \"{name}\", address = 1, data_type = \"i16\" }}"),
        );
        assert_eq!(
            refused_name(&project, None, &text),
            [("output_points[0].name".to_owned(), message)]
        );
        assert_eq!(
            refused_name(&project, Some(&text), &text),
            [],
            "{name} is there already"
        );
    }
    let twice = meter(
        "{ name = \"Speed\", address = 0 }",
        "{ name = \"speed\", address = 1 }",
    );
    assert_eq!(
        refused_name(&project, None, &twice),
        [("output_points[0].name".to_owned(), already("speed"))]
    );
}

/// Specification 25 §5.14: "A device with neither is refused". One that was empty before does not stop the
/// change of another device. Catches a device that loses its last value and then stops the whole runtime.
#[test]
fn a_device_that_loses_its_last_value_is_refused() {
    let project = Project::new(&[MAIN]);
    let empty = meter("", "");
    let one = meter("{ name = \"Speed\", address = 0 }", "");
    let refused = [(
        "input_points".to_owned(),
        "Add at least one value.".to_owned(),
    )];
    assert_eq!(refused_name(&project, None, &empty), refused);
    assert_eq!(refused_name(&project, Some(&one), &empty), refused);
    assert_eq!(refused_name(&project, Some(&empty), &empty), []);
    assert_eq!(refused_name(&project, Some(&empty), &one), []);
}

/// The program declares `Level` at `%IW6` itself, so the value takes that place, and the declaration stays
/// the user's. At another place or of another type the name is taken. Catches a second declaration, with
/// which the program does not build, and a value that never reaches the variable that the user wrote.
#[test]
fn the_programs_own_declaration_is_the_values() {
    let globals = "VAR_GLOBAL\n    Level AT %IW6 : INT;\nEND_VAR\n";
    let project = Project::new(&[MAIN, ("src/Globals.st", globals)]);
    let level = |more: &str| meter(&format!("{{ name = \"Level\", address = 0{more} }}"), "");
    let text = project.save(None, &level(", data_type = \"i16\""));
    assert_eq!(places(&text, 0, "input_points"), [(6, None)]);
    assert_eq!(project.read(IO_DECLARATIONS), "");
    for other in [
        ", data_type = \"u16\"",
        ", data_type = \"i16\", image_offset = 8",
    ] {
        assert_eq!(
            refused_name(&project, None, &level(other)).len(),
            1,
            "{other}"
        );
    }
}

/// `Valve` has a safe value as an INT. As a REAL it would need another one, so the change is refused at its
/// type, and goes once the safe value is gone. Catches an output that loses its safe value unseen.
#[test]
fn a_safe_value_stops_a_type_of_another_size() {
    let project = Project::new(&[MAIN]);
    let valve = |data_type: &str| {
        format!(
            "{{ name = \"Valve\", address = 0, data_type = \"{data_type}\", image_offset = 0 }}"
        )
    };
    let safe = "\n[[io.safe_state]]\naddress = \"%QW0\"\nvalue = \"5\"\n";
    let stored = format!("{}{safe}", meter("", &valve("i16")));
    let wider = meter("", &valve("f32"));
    assert_eq!(
        refused_name(&project, Some(&stored), &format!("{wider}{safe}")),
        [(
            "output_points[0].data_type".to_owned(),
            "A safe value is stored for Valve as INT. Remove it under Safe outputs in the settings of the \
             runtime first."
                .to_owned()
        )]
    );
    assert_eq!(refused_name(&project, Some(&stored), &wider), []);
}

/// A removed device takes its variables away; one that the program still uses stays declared, without its
/// place, which the next device may take. Catches a program that no longer builds after a device was
/// removed, and an old variable that shows the value of a new device.
#[test]
fn a_variable_without_its_device_has_no_place() {
    let project = Project::new(&[(
        "src/Main.st",
        "PROGRAM Main\nVAR_EXTERNAL\n    Level : INT;\nEND_VAR\nVAR\n    High : BOOL;\nEND_VAR\nHigh := Level > 5;\nEND_PROGRAM\n",
    )]);
    let values = "{ name = \"Level\", address = 0, data_type = \"i16\" }, { name = \"Unused\", address = 1 }";
    let text = project.save(None, &meter(values, ""));
    project.save(Some(&text), "[io]\ndriver = \"none\"\nparams = {}\n");
    assert_eq!(project.read(IO_DECLARATIONS), "");
    assert_eq!(project.declared(WITHOUT_DEVICE), ["Level : INT;"]);
    project.builds();
}

/// A device whose settings have a mistake keeps what is declared for it while another one is changed, and no
/// new value takes its place. Catches a repaired device whose variables are gone from the program.
#[test]
fn a_device_with_a_mistake_keeps_its_variables() {
    let project = Project::new(&[(
        "src/Main.st",
        "PROGRAM Main\nVAR_EXTERNAL\n    Level : INT;\nEND_VAR\nLevel;\nEND_PROGRAM\n",
    )]);
    let level = meter("{ name = \"Level\", address = 0, data_type = \"i16\" }", "");
    let first = project.save(None, &level);
    let broken = first.replace("192.168.1.50:502", "nowhere");
    let both = format!(
        "{broken}\n{}",
        meter("{ name = \"Speed\", address = 0, data_type = \"i16\" }", "")
    );
    let text = project.save(Some(&broken), &both);
    assert_eq!(places(&text, 1, "input_points"), [(2, None)]);
    assert_eq!(
        project.declared(IO_DECLARATIONS),
        ["Speed AT %IW2 : INT;", "Level AT %IW0 : INT;"]
    );
}

/// A runtime's own copy of a project has no sources: its values get places, and no file is written. A file
/// of the user with the name of the declarations stays as it is. Catches a folder `src` in an installed
/// program, and the user's text replaced by truST's.
#[test]
fn a_copy_gets_no_declarations_and_the_users_file_stays() {
    let bundle = trust_test_support::unique_temp_path("io-variables-bundle");
    std::fs::create_dir_all(&bundle).expect("a bundle");
    let text = meter("{ name = \"Level\", address = 0 }", "");
    let placed = place(&bundle, None, &text).expect("the text is taken");
    assert_eq!(places(&placed.text, 0, "input_points"), [(0, None)]);
    assert_eq!(placed.declared, []);
    let _ = std::fs::remove_dir_all(&bundle);

    let theirs = "(* my own *)\nVAR_GLOBAL\n    Mine : INT;\nEND_VAR\n";
    let project = Project::new(&[MAIN, (IO_DECLARATIONS, theirs)]);
    project.save(None, &text);
    assert_eq!(project.read(IO_DECLARATIONS), theirs);
    assert_eq!(
        project.declared("src/generated/io_devices_devices.st"),
        ["Level AT %IW0 : UINT;"]
    );
}

/// A place is written behind the keys of its value. Comments, blank lines and the line ends of a file that
/// was made on Windows stay. Catches a file that is laid out anew by a save of one value.
#[test]
fn the_rest_of_the_file_keeps_its_layout() {
    let project = Project::new(&[MAIN]);
    let text = "# the oven\r\n[[io.drivers]]\r\nname = \"modbus-tcp\"\r\n\r\n[io.drivers.params]\r\naddress = \
                \"192.168.1.50:502\" # rack 3\r\noutput_points = []\r\n\r\n[[io.drivers.params.input_points]]\r\n\
                address = 7 # the level\r\nname = \"Level\"\r\n";
    assert_eq!(
        project.save(None, text),
        format!("{text}image_offset = 0\r\n")
    );
}

/// The names that a driver has besides its own, as the registry reads them, name the same device. Catches a
/// bus of an older project, `ecat`, whose bytes a new value takes, and a device `modbus_tcp` whose
/// values the program never gets.
#[test]
fn a_device_is_known_by_every_name_of_its_driver() {
    let project = Project::new(&[MAIN]);
    let text = "[[io.drivers]]\nname = \" ECAT \"\n[io.drivers.params]\nadapter = \"mock\"\n\
                modules = [{ model = \"EK1100\" }, { model = \"EL1008\" }]\n\
                selected_channels = [\"ethercat.slot1.channel0\"]\n\n\
                [[io.drivers]]\nname = \"modbus_tcp\"\n[io.drivers.params]\n\
                address = \"192.168.1.50:502\"\n\
                input_points = [{ name = \"Level\", function = \"read_holding_registers\", \
                address = 4, data_type = \"i16\" }]\noutput_points = []\n";
    let saved = project.save(None, text);
    // The terminal has byte 0, so the value of two bytes begins at the next even one.
    assert_eq!(places(&saved, 1, "input_points"), [(2, None)]);
    assert_eq!(
        project.declared(IO_DECLARATIONS),
        [
            "EL1008_1_Channel_1 AT %IX0.0 : BOOL;",
            "Level AT %IW2 : INT;"
        ]
    );
}

/// What a panel says of a device's values: each with the name that the program calls it by, or else its
/// place, where it is on the device and its type; a list that holds none, and one that the file does not
/// have, are two things (specification 25 §5.14). Catches a device that writes nothing said to
/// exchange every output.
#[test]
fn a_devices_values_are_told_in_words() {
    let params = |text: &str| text.parse::<toml::Table>().expect("TOML").into();
    let named = params(
        "address = \"192.168.1.50:502\"\noutput_points = []\ninput_points = [\
         { name = \"Level\", function = \"read_holding_registers\", address = 4, data_type = \"i16\" },\
         { function = \"read_discrete_inputs\", address = 1, image_offset = 6, image_bit = 3 }]\n",
    );
    let value = |called: &str, register: &str, data_type| DeviceValue {
        called: called.to_owned(),
        register: register.to_owned(),
        data_type,
    };
    assert_eq!(
        modbus_values(&named),
        Some([
            Some(vec![
                value("Level", "holding register 4", "INT"),
                value("%IX6.3", "discrete input 1", "BOOL"),
            ]),
            Some(Vec::new()),
        ])
    );
    let old = params("address = \"192.168.1.50:502\"\n");
    assert_eq!(modbus_values(&old), Some([None, None]));
    let wrong = params("address = \"plc\"\ninput_points = []\n");
    assert_eq!(modbus_values(&wrong), None);
}

/// How many channels of a bus the program gets, counted on the terminals that the bus has. Catches the
/// coupler counted as a channel, and a chosen channel of a terminal that is gone counted as one more.
#[test]
fn the_channels_of_a_bus_are_counted_on_its_terminals() {
    let bus = |channels: &str| -> toml::Value {
        format!(
            "adapter = \"mock\"\nmodules = [{{ model = \"EK1100\" }}, {{ model = \"EL1008\" }}, \
             {{ model = \"EL2004\", channels = 4 }}]\nselected_channels = [{channels}]\n"
        )
        .parse::<toml::Table>()
        .expect("TOML")
        .into()
    };
    assert_eq!(bus_channels(&bus("")), Some((0, 12)));
    let chosen = "\"ethercat.slot1.channel7\", \"ethercat.slot2.channel0\", \
                  \"ethercat.slot2.channel4\", \"ethercat.slot5.channel0\"";
    assert_eq!(bus_channels(&bus(chosen)), Some((2, 12)));
}

/// Whether a change brings the program new inputs or outputs, in which direction: a value more or a wider one of
/// a Modbus device, a channel more of a bus, and every channel of a new bus that names none (specification 25
/// §5.14). Catches a new output that is taken for an input, a question about a value that is only renamed, and a
/// new bus that seems to bring nothing.
#[test]
fn a_change_says_in_which_direction_the_program_gets_more() {
    let params = |text: &str| -> toml::Value { text.parse::<toml::Table>().expect("TOML").into() };
    let meter = |inputs: &str, outputs: &str| {
        params(&format!(
            "address = \"192.168.1.50:502\"\ninput_points = [{inputs}]\noutput_points = [{outputs}]\n"
        ))
    };
    let level = |name: &str, data_type: &str| {
        format!(
            "{{ name = \"{name}\", function = \"read_holding_registers\", address = 4, \
             data_type = \"{data_type}\" }}"
        )
    };
    let valve =
        "{ name = \"Valve\", function = \"write_single_coil\", address = 1, data_type = \"bool\" }";
    let now = meter(&level("Level", "i16"), "");
    let gains = |new: &toml::Value| gains_values("modbus_tcp", Some(&now), new);
    assert_eq!(gains_values("modbus-tcp", None, &now), [true, false]);
    assert_eq!(gains(&now), [false, false]);
    assert_eq!(gains(&meter(&level("Height", "u16"), "")), [false, false]);
    assert_eq!(gains(&meter(&level("Level", "f32"), "")), [true, false]);
    assert_eq!(gains(&meter(&level("Level", "i16"), valve)), [false, true]);
    assert_eq!(gains(&meter("", valve)), [false, true]);

    let bus = |selected: &str| {
        params(&format!(
            "adapter = \"mock\"\nmodules = [{{ model = \"EK1100\" }}, {{ model = \"EL2008\" }}]\n{selected}"
        ))
    };
    let one = bus("selected_channels = [\"ethercat.slot1.channel0\"]\n");
    let none = bus("selected_channels = []\n");
    assert_eq!(gains_values("ethercat", None, &bus("")), [false, true]);
    assert_eq!(gains_values("ethercat", None, &none), [false, false]);
    assert_eq!(gains_values("ethercat", Some(&none), &one), [false, true]);
    assert_eq!(gains_values("ethercat", Some(&one), &none), [false, false]);
    assert_eq!(
        gains_values("mqtt", None, &params("broker = \"10.0.0.9:1883\"")),
        [false, false]
    );
}
