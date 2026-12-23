use serde_json::json;

use super::*;
use crate::connectors::DiscoveryConfidence;
use crate::search::model::{Identity, RuntimeIdentity, SerialBus, SerialIdentity, SourceId};

fn runtime(id: &str, seen_ms: u64) -> ProtocolFind {
    let identity = RuntimeIdentity {
        name: "filling".to_owned(),
        id: id.to_owned(),
        control: None,
        web: None,
        host_group: None,
        mesh_port: None,
        version: None,
        platform: None,
    };
    ProtocolFind::new(
        SourceId::TrustRuntime,
        "mdns",
        DiscoveryConfidence::Confirmed,
        Identity::TrustRuntime(identity),
        json!({}),
        seen_ms,
    )
}

fn port(name: &str, seen_ms: u64) -> ProtocolFind {
    let identity = SerialIdentity {
        port: name.to_owned(),
        bus: SerialBus::Usb,
        usb: None,
    };
    ProtocolFind::new(
        SourceId::Serial,
        "port_listing",
        DiscoveryConfidence::Likely,
        Identity::Serial(identity),
        json!({ "port": name }),
        seen_ms,
    )
}

/// The devices of one search with these results.
fn found(finds: Vec<ProtocolFind>) -> Vec<FoundDevice> {
    let mut devices = Devices::default();
    for find in finds {
        devices.add(find);
    }
    devices.snapshot(None).0
}

fn address(text: &str) -> DeviceKey {
    DeviceKey::Address(text.to_owned())
}

// A board that the USB search and the network search each found is one device; without the shared keys it
// would stand on the shelf twice.
#[test]
fn what_two_searches_found_on_one_board_is_one_device() {
    let on_usb = found(vec![port("ttyACM0", 1).keyed(
        "ttyACM0".to_owned(),
        vec![DeviceKey::UsbSerial("0671FF".to_owned())],
    )]);
    let in_network = found(vec![runtime("cell", 2).keyed(
        "cell".to_owned(),
        vec![
            address("192.168.1.30"),
            DeviceKey::UsbSerial("0671FF".to_owned()),
        ],
    )]);

    let all = joined(on_usb.iter().chain(&in_network));

    let [board] = all.as_slice() else {
        panic!("one board, not {all:?}");
    };
    assert_eq!(board.finds.len(), 2);
    assert_eq!(board.addresses, ["192.168.1.30"]);
}

// A result that a later search sees again moves its time forward; it is not listed twice.
#[test]
fn a_result_seen_again_is_listed_once_with_its_latest_time() {
    let keyed =
        |seen| runtime("cell", seen).keyed("cell".to_owned(), vec![address("192.168.1.30")]);
    let (first, second) = (found(vec![keyed(10)]), found(vec![keyed(40)]));

    let all = joined(first.iter().chain(&second));

    assert_eq!(all.len(), 1);
    assert_eq!(all[0].finds.len(), 1);
    assert_eq!(all[0].last_seen_ms, 40);
}

// A device with neither an address nor a number is known by its place on this computer, so that a port
// that every look lists again stays one device, and two ports stay two.
#[test]
fn a_port_without_a_number_is_known_by_its_place() {
    let place = |name: &str| vec![DeviceKey::Local(format!("serial:{name}"))];
    let look = |seen| {
        found(vec![
            port("ttyUSB0", seen).keyed("ttyUSB0".to_owned(), place("ttyUSB0")),
            port("ttyUSB1", seen).keyed("ttyUSB1".to_owned(), place("ttyUSB1")),
        ])
    };

    let ids: Vec<String> = joined(look(1).iter().chain(&look(2)))
        .into_iter()
        .map(|device| device.id)
        .collect();

    assert_eq!(ids, ["dev:serial:ttyUSB0", "dev:serial:ttyUSB1"]);
}

// A runtime's answer carries no keys. Its devices keep their results apart by what they say, and are known
// again by their addresses.
#[test]
fn devices_read_from_an_answer_keep_their_results_apart() {
    let answered = |seen: u64| -> Vec<FoundDevice> {
        let one = |name: &str| {
            json!({
                "protocol": "trust_runtime", "source": "mdns", "confidence": "confirmed",
                "identity": { "kind": "trust_runtime", "name": name, "id": name },
                "params": {}, "last_seen_ms": seen,
            })
        };
        serde_json::from_value(json!([{
            "id": "dev:ip:192.168.1.30", "addresses": ["192.168.1.30"], "last_seen_ms": seen,
            "finds": [one("filling"), one("capping")],
        }]))
        .expect("devices")
    };

    let all = joined(answered(1).iter().chain(&answered(2)));

    assert_eq!(all.len(), 1);
    assert_eq!(all[0].finds.len(), 2);
}
