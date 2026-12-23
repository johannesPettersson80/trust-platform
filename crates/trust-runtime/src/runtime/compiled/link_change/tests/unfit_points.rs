//! The list of the points that a changed program does not fit (specification 11 §6.7.1, "Refusals that a
//! tool acts on").

use trust_runtime_core::error::{LinkPlace, RuntimeError};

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

/// Specification 11 §6.7.1: a tag mapping of an MQTT driver is listed with the driver's place in
/// `io.toml`, here 1 behind a simulated one, and the tag's name. No broker answers at the address, which
/// the list does not need. Catches a driver counted among the MQTT drivers alone.
#[test]
fn a_mapping_of_an_mqtt_driver_is_listed_with_the_drivers_place() {
    let driver = |name: &str, params: &str| IoDriverConfig {
        name: name.into(),
        params: params
            .parse::<toml::Table>()
            .expect("the parameters")
            .into(),
        enabled: true,
    };
    let mapping = |tag: &str, direction: &str| {
        format!("{{ tag = \"{tag}\", topic = \"line/{tag}\", direction = \"{direction}\" }},")
    };
    let mappings = [mapping("P1.fast", "read"), mapping("P1.shown", "write")].concat();
    let with_fast = |declaration: &str| {
        let source = program("", "").replace("END_VAR\n\nEND_PROGRAM", declaration);
        TestHarness::from_source(&source).expect("the program builds")
    };
    let mut running = with_fast("fast : INT; END_VAR\nEND_PROGRAM");
    running
        .runtime_mut()
        .add_io_config(&IoConfig {
            drivers: vec![
                driver("simulated", ""),
                driver(
                    "mqtt",
                    &format!("broker = \"127.0.0.1:1\"\nmappings = [{mappings}]"),
                ),
            ],
            safe_state: IoSafeState::default(),
        })
        .expect("the drivers start");
    let changed = with_fast("fast : STRING; END_VAR\nEND_PROGRAM");
    let refusal = running.runtime().links_in(&changed.runtime().names()).err();
    let Some(RuntimeError::LinksUnfit(unfit)) = refusal else {
        panic!("the links do not refuse the change as unfit: {refusal:?}")
    };
    let [point] = unfit.points.as_slice() else {
        panic!("not one point: {unfit:?}")
    };
    assert_eq!(
        (point.protocol, &point.link, point.variable.as_str()),
        ("mqtt", &LinkPlace::Driver(1), "P1.fast")
    );
}
