//! The list of the points that a changed program does not fit (specification 11 §6.7.1, "Refusals that a
//! tool acts on").

use trust_runtime_core::error::{LinkPlace, LinksUnfit, RuntimeError};

use super::*;
use crate::config::{IoConfig, IoDriverConfig};
use crate::io::IoSafeState;

/// The points that `running` lists as it refuses the program of `globals` and `body`, each with its
/// protocol, its link and its variable.
fn unfit(running: &Linked, globals: &str, body: &str) -> Vec<(&'static str, LinkPlace, String)> {
    let changed = TestHarness::from_sources(&with(running.libraries, &program(globals, body)))
        .expect("the changed program builds");
    let refusal = running
        .harness
        .runtime()
        .links_in(&changed.runtime().names())
        .err();
    let Some(RuntimeError::LinksUnfit(unfit)) = refusal else {
        panic!("the links do not refuse the change as unfit: {refusal:?}")
    };
    unfit
        .points
        .into_iter()
        .map(|point| (point.protocol, point.link, point.variable.to_string()))
        .collect()
}

/// Specification 11 §6.7.1: a change without `speed` and with a `setpoint` of another type fits neither
/// point, and the refusal lists both with the protocol and the connection, whichever of the four clients
/// they belong to; a change that lacks `setpoint` alone lists that one. Catches a list that ends at the
/// first point, as the text does, and one that names points which fit.
#[test]
fn every_point_of_a_connection_that_does_not_fit_is_listed() {
    for (running, protocol, connection) in [
        (s7(), "s7", "press1"),
        (enip(), "enip", "line1"),
        (ads(), "ads", "line1"),
        (opcua(), "opcua_client", "line1"),
    ] {
        let point = |variable: &str| {
            let link = LinkPlace::Connection(connection.into());
            (protocol, link, variable.to_owned())
        };
        assert_eq!(
            unfit(
                &running,
                "pace : DINT; setpoint : STRING;",
                "shown := pace;"
            ),
            [point("speed"), point("setpoint")]
        );
        assert_eq!(
            unfit(&running, WITHOUT_SETPOINT.0, WITHOUT_SETPOINT.1),
            [point("setpoint")]
        );
    }
}

/// The program whose `P1` declares `declared` and nothing else.
fn declaring(declared: &str) -> TestHarness {
    let source = program("", "");
    let own = "VAR shown AT %QD0 : DINT;";
    assert_eq!(source.matches(own).count(), 1);
    TestHarness::from_source(&source.replace(own, &format!("{own} {declared}")))
        .expect("the program builds")
}

/// The mapping of the variable `name` of `P1` in `direction`.
fn mapping(name: &str, direction: &str) -> String {
    format!("{{ tag = \"P1.{name}\", topic = \"line/{name}\", direction = \"{direction}\" }},")
}

/// The refusal of the online change to `changed` of a program that declares `running`, by an `mqtt` driver
/// with `params` behind a simulated one. No broker answers at the driver's address, which the refusal does
/// not need.
fn refused(running: &str, params: &str, changed: &str) -> LinksUnfit {
    let driver = |name: &str, params: &str| IoDriverConfig {
        name: name.into(),
        params: params
            .parse::<toml::Table>()
            .expect("the parameters")
            .into(),
        enabled: true,
    };
    let mut running = declaring(running);
    running
        .runtime_mut()
        .add_io_config(
            &IoConfig {
                drivers: vec![
                    driver("simulated", ""),
                    driver("mqtt", &format!("broker = \"127.0.0.1:1\"\n{params}")),
                ],
                safe_state: IoSafeState::default(),
            },
            std::path::Path::new("."),
        )
        .expect("the drivers start");
    let changed = declaring(changed);
    let refusal = running.runtime().links_in(&changed.runtime().names()).err();
    let Some(RuntimeError::LinksUnfit(unfit)) = refusal else {
        panic!("the links do not refuse the change as unfit: {refusal:?}")
    };
    *unfit
}

/// The variables that [`refused`] lists.
fn unfit_tags(running: &str, params: &str, changed: &str) -> Vec<String> {
    let unfit = refused(running, params, changed);
    let listed = unfit.points.iter().map(|point| {
        assert_eq!(
            (point.protocol, &point.link),
            ("mqtt", &LinkPlace::Driver(1))
        );
        point.variable.to_string()
    });
    listed.collect()
}

/// Specification 11 §6.7.1: a tag mapping of an MQTT driver is listed with the driver's place in
/// `io.toml`, here 1 behind a simulated one, and the tag's name. Catches a driver counted among the MQTT
/// drivers alone.
#[test]
fn a_mapping_of_an_mqtt_driver_is_listed_with_the_drivers_place() {
    let mappings = [mapping("fast", "read"), mapping("shown", "write")].concat();
    assert_eq!(
        unfit_tags(
            "fast : INT;",
            &format!("mappings = [{mappings}]"),
            "fast : STRING;"
        ),
        ["P1.fast"]
    );
}

/// Each write mapping starts with storage of its own. Giving the variables addresses makes
/// two pairs collide. Binding each mapping alone misses both pairs (specification 11 §6.7.1).
#[test]
fn every_mqtt_mapping_that_shares_output_bits_is_listed() {
    let mappings = [
        mapping("speed", "write"),
        mapping("level", "write"),
        mapping("speed", "read"),
        mapping("speed", "write").replace("line/", "other/"),
        mapping("level", "write").replace("line/", "other/"),
        mapping("spare", "write"),
    ]
    .concat();
    let params = format!(
        "mappings = [{mappings}]\n[[output_points]]\ntopic = 'line/word'\nimage_offset = 0\n\
         data_type = 'u16'\n"
    );
    assert_eq!(
        unfit_tags(
            "speed : INT; level : INT; spare : INT;",
            &params,
            "speed AT %QW4 : INT; level AT %QW6 : INT; spare : INT;"
        ),
        ["P1.speed", "P1.level", "P1.speed", "P1.level"]
    );
}

/// Specification 11 §6.7.1: the sentence names the first point that does not fit, here the first mapping in
/// `io.toml`. In the changed program `speed` has an address that its two mappings then share, and `gone` is not
/// declared. Catches a sentence that names `gone` although a mapping of `speed` stands before it, which sends the
/// user to the second mistake.
#[test]
fn the_refusal_names_the_first_mapping_whatever_is_wrong_with_it() {
    let speed = mapping("speed", "write");
    let again = speed.replace("line/", "other/");
    let gone = mapping("gone", "write");
    let (running, changed) = ("speed : INT; gone : INT;", "speed AT %QW4 : INT;");
    for (mappings, named) in [
        ([&speed, &gone, &again], "overlaps"),
        ([&gone, &speed, &again], "P1.gone"),
    ] {
        let mappings: String = mappings.into_iter().map(String::as_str).collect();
        let params = format!("mappings = [{mappings}]");
        let unfit = refused(running, &params, changed);
        assert!(unfit.why.contains(named), "{named}: {}", unfit.why);
        assert_eq!(unfit.points.len(), 3);
    }
}

/// Specification 11 §6.7.1: a mapping that fits the changed program is not listed, also beside a point
/// that the driver's own list has at the first bytes of the output image. The change drops `slow` alone;
/// `fast` has no address, so its bytes follow the program's own four, and the point `%QW0` stays where it
/// is. Catches a mapping that is tried at the first byte of the output image, where the point lies: the
/// refusal then named `fast` too, which fits.
#[test]
fn a_mapping_that_fits_is_not_listed_beside_a_point_of_the_drivers_own() {
    let mappings = [mapping("fast", "write"), mapping("slow", "write")].concat();
    let params = format!(
        "mappings = [{mappings}]\n[[output_points]]\ntopic = \"line/word\"\nimage_offset = 0\n\
         data_type = \"u16\"\n"
    );
    assert_eq!(
        unfit_tags("fast : INT; slow : INT;", &params, "fast : INT;"),
        ["P1.slow"]
    );
}
