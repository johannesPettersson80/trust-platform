use super::DevicePlaces;
use crate::io::IoAddress;

/// Which of `addresses` the device `driver` with the settings `params` exchanges with the program.
fn exchanged<'a>(driver: &str, params: &str, addresses: &[&'a str]) -> Vec<&'a str> {
    let params = toml::from_str(params).expect("settings");
    let places = DevicePlaces::of(driver, &params);
    let holds = |address: &&&str| places.hold(&IoAddress::parse(address).expect("an address"));
    addresses.iter().filter(holds).copied().collect()
}

/// Specification 11 §6.8.1a: a driver reports the values that it exchanges itself, at the places that its settings
/// give. Worked out by hand: an EL1008 and an EL2008 behind their coupler have the first byte of the inputs and of
/// the outputs; the Modbus register lies at %IW4 and the coil at %QX1.0; the GPIO line at %IX3.2 takes its byte; an
/// analog input is the word %IW8. Catches a Modbus device that shows the channels of the EtherCAT bus beside it, and
/// a marker that counts as a value of a device.
#[test]
fn a_device_exchanges_the_values_at_its_own_places() {
    let addresses = [
        "%IX0.0", "%IX0.7", "%IX1.0", "%IX3.2", "%IW4", "%IW8", "%QX0.0", "%QX1.0", "%QX1.1",
        "%MX0.0",
    ];
    let bus = "adapter = 'mock'\nmodules = [{ model = 'EK1100', slot = 0 }, \
        { model = 'EL1008', slot = 1, channels = 8 }, { model = 'EL2008', slot = 2, channels = 8 }]";
    assert_eq!(
        exchanged("ethercat", bus, &addresses),
        ["%IX0.0", "%IX0.7", "%QX0.0"]
    );
    let meter = "address = '192.168.1.50:502'\n\
        input_points = [{ name = 'Level', function = 'read_holding_registers', address = 0, \
        data_type = 'u16', image_offset = 4 }]\n\
        output_points = [{ name = 'Valve', function = 'write_single_coil', address = 0, \
        image_offset = 1, image_bit = 0 }]";
    assert_eq!(
        exchanged("modbus-tcp", meter, &addresses),
        ["%IW4", "%QX1.0"]
    );
    let pins = "inputs = [{ address = '%IX3.2', line = 17 }]";
    assert_eq!(exchanged("gpio", pins, &addresses), ["%IX3.2"]);
    let sensor = "inputs = [{ address = '%IW8', path = '/sys/bus/iio/devices/iio:device0/in_voltage0_raw' }]";
    assert_eq!(exchanged("analog", sensor, &addresses), ["%IW8"]);
}

/// Specification 11 §6.5 and §6.8.1a: a Modbus device without a list exchanges that direction whole, as raw MQTT
/// topics and the simulated driver do, and one with a mistake in its settings exchanges nothing that anybody knows.
/// Catches a raw device without any value, and one with a mistake that shows what others exchange.
#[test]
fn a_device_that_exchanges_the_raw_image_has_every_value_of_it() {
    let addresses = ["%IX0.0", "%IW4", "%QX0.0", "%MW2"];
    let all = ["%IX0.0", "%IW4", "%QX0.0"];
    let raw =
        "address = '192.168.1.50:502'\noutput_points = [{ function = 'write_single_register', \
        address = 0, data_type = 'u16', image_offset = 8 }]";
    assert_eq!(exchanged("modbus_tcp", raw, &addresses), ["%IX0.0", "%IW4"]);
    let topics = "broker = '127.0.0.1:1883'\ntopic_in = 'in'\ntopic_out = 'out'";
    assert_eq!(exchanged("mqtt", topics, &addresses), all);
    assert_eq!(exchanged("simulated", "", &addresses), all);
    let wrong = "address = '192.168.1.50:502'\nunit_id = 'one'";
    assert!(exchanged("modbus-tcp", wrong, &addresses).is_empty());
}
