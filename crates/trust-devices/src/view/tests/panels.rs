//! What the panel of a fieldbus device says of its values (specification 25 §5.4, §5.13 and §5.14), for
//! devices as the files of a project hold them.

use super::fixtures::runtime_named;
use super::wiring::{canvas, driver, modbus, runs, say, stopped};
use crate::browse::tests::bench::Bench;
use crate::fake_runtime::Script;
use crate::view::types::{Connection, DevicesView};

const LINE: &str = "192.168.10.20";

/// The value of the row `label` in the panel of `connection`.
fn row<'a>(connection: &'a Connection, label: &str) -> Option<&'a str> {
    let mut rows = connection
        .inspector
        .sections
        .iter()
        .flat_map(|section| &section.rows);
    rows.find(|row| row.label == label)
        .map(|row| row.value.as_str())
}

/// The devices of the runtime `Filling` with `protocol`, in the order of its file.
fn devices<'a>(view: &'a DevicesView, protocol: &str) -> Vec<&'a Connection> {
    let connections = runtime_named(view, "Filling").connections.iter();
    connections
        .filter(|connection| connection.protocol == protocol)
        .collect()
}

/// A Modbus device at `address` with the values `lists`, as `io.toml` writes them.
fn meter(address: &str, lists: &str) -> String {
    driver(
        "modbus-tcp",
        &format!("address = \"{address}\"\nunit_id = 1\n{lists}"),
    )
}

const LEVEL: &str = "input_points = [{ name = \"Level\", function = \"read_holding_registers\", \
     address = 4, data_type = \"i16\", image_offset = 4 }]\n";

/// §5.13: "the variables that truST declared, each with what it is on the device, such as `Level: holding
/// register 0`"; §5.14: an empty list "reads `Nothing`", and a device whose file names no values says
/// `All inputs of the program` or `All outputs of the program`. Catches a device of an older project that
/// seems to exchange nothing while it exchanges everything, and a panel with places of the memory only.
#[test]
fn a_modbus_device_names_its_values() {
    let device = |lists: &str| {
        let view = canvas(vec![runs(
            "Filling",
            LINE,
            9901,
            &[meter("192.168.50.21:502", lists)],
        )]);
        let connection = devices(&view, "modbus_tcp")[0];
        ["The program reads", "The program writes"]
            .map(|way| row(connection, way).map(str::to_owned))
    };
    let said = |reads: &str, writes: &str| [Some(reads.to_owned()), Some(writes.to_owned())];
    let written =
        "output_points = [{ name = \"Speed\", function = \"write_single_register\", address = 9, \
         data_type = \"u16\", image_offset = 0 }]\n";
    assert_eq!(
        device(&format!("{LEVEL}output_points = []\n")),
        said("Level: holding register 4", "Nothing")
    );
    assert_eq!(
        device(&format!("input_points = []\n{written}")),
        said("Nothing", "Speed: holding register 9")
    );
    assert_eq!(
        device(""),
        said("All inputs of the program", "All outputs of the program")
    );
    assert_eq!(
        device(LEVEL),
        said("Level: holding register 4", "All outputs of the program")
    );
}

/// §5.13: a panel says "each with what it is on the device" of a pin and of a message of a CAN bus too. Catches the
/// text of the file, `{"address":"%IX0.0","line":17}`, in a panel, and the ID 385 that everybody knows as 0x181.
#[test]
fn pins_and_messages_are_said_in_words() {
    let pins = driver(
        "gpio",
        "backend = \"sysfs\"\ninputs = [{ address = \"%IX0.0\", line = 17 }, { address = \"%IX0.1\", line = 22, \
         debounce_ms = 20 }]\noutputs = [{ address = \"%QX0.0\", line = 27 }]\n",
    );
    let bus = driver(
        "can",
        "line = \"can0\"\nreceive = [{ id = 385, address = \"%IB16\", length = 8 }]\n",
    );
    let view = canvas(vec![runs("Filling", LINE, 9901, &[pins, bus])]);
    let pins = devices(&view, "gpio")[0];
    assert_eq!(row(pins, "Inputs"), Some("%IX0.0: pin 17\n%IX0.1: pin 22"));
    assert_eq!(row(pins, "Outputs"), Some("%QX0.0: pin 27"));
    let bus = devices(&view, "can")[0];
    let said = bus
        .inspector
        .sections
        .iter()
        .flat_map(|section| &section.rows);
    let said: Vec<&str> = said.map(|row| row.value.as_str()).collect();
    assert!(said.contains(&"0x181: %IB16"), "{said:?}");
}

/// §5.13: "A device without a name is called by what it is … and by its address too where a text is about another
/// one", and here one text is about both. None of them answers. Catches `Modbus device` twice in one sentence, and
/// `and 1 more` in place of the one that it could name.
#[test]
fn devices_without_a_name_are_told_apart_by_where_they_are() {
    let line =
        |at: usize| format!("Modbus device at 192.168.50.{at}:502: The device does not answer");
    let attention = |count: usize| {
        let addresses = (1..=count).map(|at| format!("192.168.50.{at}:502"));
        let drivers: Vec<String> = addresses.map(|address| modbus(&address, 1)).collect();
        let filling = runs("Filling", LINE, 9901, &drivers);
        let lost = say(
            filling,
            "modbus_tcp",
            ("error", "modbus input refresh pending"),
        );
        let problem = runtime_named(&canvas(vec![lost]), "Filling")
            .inspector
            .problem
            .clone();
        problem.expect("what needs attention")
    };
    let two = attention(2);
    assert_eq!(two.title, "2 things need attention");
    assert_eq!(two.text, Some(format!("{}\n{}", line(1), line(2))));
    let five = attention(5).text.expect("the devices");
    assert_eq!(five.lines().last(), Some(line(5).as_str()));
    let six = attention(6).text.expect("the devices");
    assert_eq!(six.lines().count(), 5);
    assert_eq!(six.lines().last(), Some("and 2 more"));
}

/// "When its inputs are also filled by another device, both panels say it in a row `Same inputs`, and whose
/// values the program gets, which are those of the later one in the file." Catches a level that is not the
/// one of the device whose panel shows it, and the row where nobody else fills an input.
#[test]
fn two_devices_that_fill_the_same_inputs_say_whose_values_count() {
    let whole = modbus("192.168.1.50:502", 1);
    let named = meter("192.168.1.51:502", &format!("{LEVEL}output_points = []\n"));
    let others = |drivers: &[String]| {
        let view = canvas(vec![runs("Filling", LINE, 9901, drivers)]);
        let devices = devices(&view, "modbus_tcp");
        let devices = devices
            .into_iter()
            .map(|device| row(device, "Same inputs").map(str::to_owned));
        devices.collect::<Vec<_>>()
    };
    let (first, second) = (
        "Modbus device at 192.168.1.50:502 fills some of these inputs too. There the program gets the values of",
        "Modbus device at 192.168.1.51:502 fills some of these inputs too. There the program gets the values of",
    );
    assert_eq!(
        others(&[whole.clone(), named.clone()]),
        [
            Some(format!("{second} Modbus device at 192.168.1.51:502.")),
            Some(format!("{first} this device.")),
        ]
    );
    assert_eq!(
        others(&[named.clone(), whole]),
        [
            Some(format!("{first} Modbus device at 192.168.1.50:502.")),
            Some(format!("{second} this device.")),
        ]
    );
    assert_eq!(others(&[named]), [None]);
    // §5.5: "A sentence names up to six things. Of more it names the first five and says how many are left."
    let many: Vec<String> = (50..58)
        .map(|end| modbus(&format!("192.168.1.{end}:502"), 1))
        .collect();
    let named = |ends: std::ops::Range<u8>| {
        ends.map(|end| format!("Modbus device at 192.168.1.{end}:502"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let counts = "fill some of these inputs too. There the program gets the values of";
    assert_eq!(
        others(&many)[0],
        Some(format!(
            "{} and 2 more {counts} Modbus device at 192.168.1.57:502.",
            named(51..56)
        ))
    );
    assert_eq!(
        others(&many[..7])[0],
        Some(format!(
            "{} and Modbus device at 192.168.1.56:502 {counts} Modbus device at 192.168.1.56:502.",
            named(51..56)
        ))
    );
}

/// §5.4: "the panel says how many those are: `All 16`, `5 of 16` or `None`". A bus of a coupler, eight
/// inputs and eight outputs has 16 channels; one without a choice is an older one, whose program reads the
/// places itself. Catches the coupler counted as a channel, and terminals without their place.
#[test]
fn a_bus_says_how_many_channels_the_program_gets() {
    let bus = |chosen: &str| {
        let settings = format!(
            "adapter = \"eth0\"\nmodules = [{{ model = \"EK1100\", slot = 0 }}, \
             {{ model = \"EL1008\", slot = 1, channels = 8 }}, \
             {{ model = \"EL2008\", slot = 2, channels = 8 }}]\n{chosen}"
        );
        let view = canvas(vec![runs(
            "Filling",
            LINE,
            9901,
            &[driver("ethercat", &settings)],
        )]);
        let bus = devices(&view, "ethercat")[0];
        ["Channels of the program", "Terminals"].map(|label| row(bus, label).map(str::to_owned))
    };
    let channels = |all: &[(usize, usize)]| {
        let names = all
            .iter()
            .map(|(slot, channel)| format!("\"ethercat.slot{slot}.channel{channel}\""));
        format!(
            "selected_channels = [{}]\n",
            names.collect::<Vec<_>>().join(", ")
        )
    };
    let every: Vec<_> = (1..=2)
        .flat_map(|slot| (0..8).map(move |channel| (slot, channel)))
        .collect();
    let [all, terminals] = bus(&channels(&every));
    assert_eq!(all.as_deref(), Some("All 16"));
    assert_eq!(
        terminals.as_deref(),
        Some("EK1100 · place 0\nEL1008 · place 1 · 8 channels\nEL2008 · place 2 · 8 channels")
    );
    let five = channels(&[(1, 0), (1, 1), (1, 2), (2, 0), (2, 7)]);
    assert_eq!(bus(&five)[0].as_deref(), Some("5 of 16"));
    assert_eq!(bus(&channels(&[]))[0].as_deref(), Some("None"));
}

/// §5.13: "A bus on the port `Without hardware` says so on its frame, in its panel and in the list". Catches a
/// panel that says it only while nothing else is to be said, and the word `mock` of the file.
#[test]
fn a_bus_without_hardware_says_so_whatever_else_it_says() {
    let bus = |adapter: &str, runs_now: bool| {
        let settings =
            format!("adapter = \"{adapter}\"\nmodules = [{{ model = \"EK1100\", slot = 0 }}]\n");
        let filling = runs("Filling", LINE, 9901, &[driver("ethercat", &settings)]);
        let view = canvas(vec![if runs_now { filling } else { stopped(filling) }]);
        let bus = devices(&view, "ethercat")[0];
        let port = row(bus, "Network port").map(str::to_owned);
        (
            bus.inspector.about.clone().unwrap_or_default(),
            port.unwrap_or_default(),
        )
    };
    let says = |about: &str, port: &str| (about.to_owned(), port.to_owned());
    let waits = "The runtime Filling is stopped. It connects when the runtime starts.";
    assert_eq!(
        bus("mock", false),
        says(
            &format!("Simulated, not real hardware. {waits}"),
            "Without hardware"
        )
    );
    assert_eq!(
        bus("mock", true),
        says(
            "Simulated, not real hardware. The runtime answers for the terminals itself.",
            "Without hardware"
        )
    );
    assert_eq!(bus("eth0", false), says(waits, "eth0"));
    assert_eq!(bus("eth0", true), says("", "eth0"));
}

/// §5.10: a mistake in the settings of a device is told in words where the device stands. A runtime reports a
/// PLC that it refuses without its variables. Catches a PLC with a wrong name that asks for variables, which
/// it has, so that nobody finds the mistake; one without variables that names a rule of the file instead
/// of asking for them; and the button `Choose variables` where nothing can be chosen.
#[test]
fn a_refused_plc_says_what_is_wrong_with_it() {
    let title = |client: &str, file: &str, plc: &str| {
        let on = format!("\n[runtime.{client}]\nenabled = true\n");
        let bench = Bench::new("refused-plc", &on, &[(file, plc)], Script::running());
        let plc = bench.connections(client)[0];
        assert_eq!(plc.state.word, "Check settings");
        let problem = plc.inspector.problem.as_ref().expect("the reason");
        (problem.title.clone(), problem.fix[0].label.clone())
    };
    let says = |title: &str| (title.to_owned(), "Settings".to_owned());
    let wrong_name =
        "[[connections]]\nname = \"Press line\"\nhost = \"192.168.1.31\"\nslot = 1\n\n\
         [[connections.points]]\nvar = \"speed\"\naddress = \"DB10.DBD4\"\ntype = \"REAL\"\n";
    assert_eq!(
        title("s7", "s7.toml", wrong_name),
        says("The Name is 1 to 40 letters, digits, _ and -.")
    );
    let no_variables = "[[connections]]\nname = \"Press\"\nhost = \"192.168.1.31\"\n";
    // Such a PLC cannot list its variables: they are typed in its settings, so there is nothing to choose.
    assert_eq!(
        title("enip", "enip.toml", no_variables),
        says("No variables chosen yet")
    );
}
