//! The hover of a driver's settings inside `params` in `io.toml` (specification 25 §12.2): the
//! driver that the setting's entry names describes it, in a list heading, an inline table and a
//! sub-table, for every driver that takes settings.

use super::*;

/// A driver's setting in `io.toml` is described by the driver that its own entry names, and its
/// hover links `io.toml`'s page: the Modbus/TCP driver describes `unit_id`, and the same key in the
/// entry of `loopback`, which takes no settings, has no hover. Wrong behaviour caught: a driver's
/// settings without a hover, or one entry's driver describing another entry's settings.
#[test]
fn a_drivers_setting_in_io_toml_is_described_by_its_entrys_driver() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { unit_id = 2 }\n\n\
                [[io.drivers]]\nname = \"loopback\"\nparams = { unit_id = 3 }\n";
    assert!(opened(&documents, "/io.toml", text));
    let hover = documents
        .hover(&uri("/io.toml"), Position::new(2, 12))
        .expect("a hover on the Modbus/TCP driver's `unit_id`");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    assert!(
        markup.value.starts_with(
            "**`io.drivers[].params.unit_id`** · whole number · optional\n\n\
             The unit identifier that every request carries"
        ),
        "{}",
        markup.value
    );
    assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
    assert_eq!(hover.range, Some(range(2, 11, 18)));
    assert_eq!(
        documents.hover(&uri("/io.toml"), Position::new(6, 12)),
        None
    );
}

/// A point's setting in a list of sections below the single driver's `params` is named below the
/// list and described by the driver, with whether a point must give it. Wrong behaviour caught: a
/// point's `image_offset` in `[[io.params.input_points]]` without a hover, named without the `[]`
/// of its list, or shown as optional although a point without it is refused.
#[test]
fn a_points_setting_in_a_list_heading_is_described_by_the_driver() {
    let documents = ConfigDocuments::default();
    let text = "[io]\ndriver = \"modbus-tcp\"\n\n[[io.params.input_points]]\naddress = 4\n\
                image_offset = 0\n";
    assert!(opened(&documents, "/io.toml", text));
    let hover = documents
        .hover(&uri("/io.toml"), Position::new(5, 3))
        .expect("a hover on the point's `image_offset`");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    assert!(
        markup.value.starts_with(
            "**`io.params.input_points[].image_offset`** · whole number · required\n\n\
             The byte of the input image where the point's value starts."
        ),
        "{}",
        markup.value
    );
    assert_eq!(hover.range, Some(range(5, 0, 12)));
}

/// The MQTT driver describes the settings of a table and of a list's entries below an entry's
/// `params`, written as sections of their own: the `[io.drivers.params.sparkplug]` heading and its
/// `group_id`, and `direction` in `[[io.drivers.params.mappings]]` with its values, each in the
/// entry that the `[[io.drivers]]` heading before it begins, not the `loopback` entry after it.
/// Wrong behaviour caught: a table inside `params` or its setting without a hover, or a mapping's
/// setting named without the `[]` of its list or described by another entry's driver.
#[test]
fn an_mqtt_drivers_sections_are_described_by_the_driver() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"mqtt\"\n\n[io.drivers.params]\n\
                broker = \"mqtt://127.0.0.1:1883\"\n\n[io.drivers.params.sparkplug]\n\
                group_id = \"plant\"\n\n[[io.drivers.params.mappings]]\ndirection = \"write\"\n\n\
                [[io.drivers]]\nname = \"loopback\"\n";
    assert!(opened(&documents, "/io.toml", text));
    for (position, starts, covers) in [
        (
            Position::new(6, 22),
            "**`io.drivers[].params.sparkplug`** · section · optional\n\n\
             The Sparkplug B edge node profile",
            range(6, 19, 28),
        ),
        (
            Position::new(7, 3),
            "**`io.drivers[].params.sparkplug.group_id`** · text · required\n\n\
             The Sparkplug group of the edge node",
            range(7, 0, 8),
        ),
        (
            Position::new(10, 3),
            "**`io.drivers[].params.mappings[].direction`** · text · required\n\n\
             Which way the variable's value goes.\n\n**Values**\n- **`\"read\"`**: ",
            range(10, 0, 9),
        ),
    ] {
        let hover = documents
            .hover(&uri("/io.toml"), position)
            .unwrap_or_else(|| panic!("a hover at {position:?}"));
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(markup.value.starts_with(starts), "{}", markup.value);
        assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
        assert_eq!(hover.range, Some(covers));
    }
}

/// Through the hover, a `gpio` entry's settings, also in an `[[...inputs]]` heading, and the
/// settings of an entry that names its driver `ecat`, another name of `ethercat`, also inside an
/// inline list of modules, are described by each entry's own driver. Wrong behaviour caught: the
/// second entry's keys described by the first entry's driver, an alias that finds no settings, or
/// a key inside an inline list without a hover.
#[test]
fn gpio_and_ethercat_settings_are_described_by_their_drivers() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"gpio\"\n\n[io.drivers.params]\nbackend = \"sysfs\"\n\n\
                [[io.drivers.params.inputs]]\naddress = \"%IX0.0\"\nline = 17\n\n\
                [[io.drivers]]\nname = \"ecat\"\n\
                params = { adapter = \"eth0\", modules = [{ model = \"EL2008\" }] }\n";
    assert!(opened(&documents, "/io.toml", text));
    for (position, starts, covers) in [
        (
            Position::new(4, 2),
            "**`io.drivers[].params.backend`** · text · optional\n\n\
             How the driver reaches the lines",
            range(4, 0, 7),
        ),
        (
            Position::new(8, 1),
            "**`io.drivers[].params.inputs[].line`** · whole number or text · required\n\n\
             The line's number, 0 to 4294967295",
            range(8, 0, 4),
        ),
        (
            Position::new(12, 13),
            "**`io.drivers[].params.adapter`** · text · optional\n\n\
             The network adapter that the EtherCAT bus is on",
            range(12, 11, 18),
        ),
        (
            Position::new(12, 44),
            "**`io.drivers[].params.modules[].model`** · text · required\n\n\
             The terminal's model",
            range(12, 42, 47),
        ),
    ] {
        let hover = documents
            .hover(&uri("/io.toml"), position)
            .unwrap_or_else(|| panic!("a hover at {position:?}"));
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(markup.value.starts_with(starts), "{}", markup.value);
        assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
        assert_eq!(hover.range, Some(covers));
    }
}

/// Through the hover, the settings of an `analog`, a `pwm`, a `counter` and a `can` driver are
/// described by each entry's own driver: an analog output's `initial`, a PWM output's
/// `frequency_hz`, which an output must give, and a counter input's `edge`, each inside an inline
/// list; the CAN bus's `bitrate` in its `[io.drivers.params]` section, and a receive's
/// `timeout_ms` in a `[[io.drivers.params.receive]]` heading. Wrong behaviour caught: a key of
/// one of these drivers without a hover, or described by another entry's driver.
#[test]
fn analog_pwm_counter_and_can_settings_are_described_by_their_drivers() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"analog\"\nparams = { outputs = [{ address = \"%QW0\", \
                line = \"DAC1\", initial = 1500 }] }\n\n\
                [[io.drivers]]\nname = \"pwm\"\nparams = { outputs = [{ address = \"%QW2\", \
                line = \"GPIO4\", frequency_hz = 1000 }] }\n\n\
                [[io.drivers]]\nname = \"counter\"\nparams = { inputs = [{ address = \"%ID0\", \
                line = \"GPIO5\", edge = \"both\" }] }\n\n\
                [[io.drivers]]\nname = \"can\"\n\n[io.drivers.params]\nline = \"can0\"\n\
                bitrate = 500000\n\n[[io.drivers.params.receive]]\nid = 0x181\n\
                address = \"%IB0\"\nlength = 8\ntimeout_ms = 100\n";
    assert!(opened(&documents, "/io.toml", text));
    for (position, starts, covers) in [
        (
            Position::new(2, 59),
            "**`io.drivers[].params.outputs[].initial`** · whole number · optional\n\n\
             The millivolts that the line is driven to",
            range(2, 57, 64),
        ),
        (
            Position::new(6, 60),
            "**`io.drivers[].params.outputs[].frequency_hz`** · whole number · required\n\n\
             The output's frequency in hertz",
            range(6, 58, 70),
        ),
        (
            Position::new(10, 58),
            "**`io.drivers[].params.inputs[].edge`** · text · optional\n\n\
             The edges of `line` that a `pulse` counter counts",
            range(10, 57, 61),
        ),
        (
            Position::new(17, 3),
            "**`io.drivers[].params.bitrate`** · whole number · required\n\n\
             The bus's bit rate in bit/s",
            range(17, 0, 7),
        ),
        (
            Position::new(23, 2),
            "**`io.drivers[].params.receive[].timeout_ms`** · whole number · optional\n\n\
             The milliseconds without the frame",
            range(23, 0, 10),
        ),
    ] {
        let hover = documents
            .hover(&uri("/io.toml"), position)
            .unwrap_or_else(|| panic!("a hover at {position:?}"));
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(markup.value.starts_with(starts), "{}", markup.value);
        assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
        assert_eq!(hover.range, Some(covers));
    }
}
