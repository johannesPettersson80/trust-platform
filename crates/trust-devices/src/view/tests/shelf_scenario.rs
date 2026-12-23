//! The golden views of what stands around this computer (specification 25 §2 and §5.2): the shelf that
//! opens by itself, one that fills while the user searches, and the end of a search with its options.

use serde_json::json;
use trust_runtime::search::{FoundDevice, SearchState, SourceId, SourceProgress, SourceState};

use super::fixtures::{
    answered, endpoint, gathered, host, open_project, report, request, runtime, status, NOW_MS,
};
use crate::found::samples::{
    computer, controller, device, modbus, mqtt, opcua, runtime as found_runtime, runtime_on_chip,
    usb, ESP32_C6, FTDI, STM32_BOOT_LOADER,
};
use crate::found::{Around, Asked, Origin, Status};
use crate::request::{RunMode, ViewOptions};
use crate::targets::TargetOrigin;
use crate::view::project_around;
use crate::view::types::DevicesView;

const FILLING: &str = "tls://192.168.1.30:9901";

/// What this computer sees by itself: a runtime that announces itself, a chip on a USB cable, a board
/// whose cable is a network, and an adapter, which is no news.
fn here() -> Vec<FoundDevice> {
    vec![
        device(
            "dev:ip:192.168.1.40",
            &["192.168.1.40"],
            &[found_runtime(
                "Press line",
                "rt-press",
                Some("tls://192.168.1.40:9901"),
            )],
        ),
        device(
            "dev:ip:192.168.1.41",
            &["192.168.1.41"],
            &[runtime_on_chip(
                "Sensor hub",
                "rt-hub",
                "tcp://192.168.1.41:9901",
            )],
        ),
        device(
            "dev:usb:c6",
            &[],
            &[usb(
                "chip_controller",
                ESP32_C6,
                "USB JTAG/serial",
                &["/dev/ttyACM0"],
            )],
        ),
        device(
            "dev:ip:192.168.7.2",
            &["192.168.7.2"],
            &[computer(
                "BeagleBoneBlack",
                "192.168.7.2",
                "usb_network",
                None,
            )],
        ),
        device(
            "dev:usb:ftdi",
            &[],
            &[usb(
                "serial_adapter",
                FTDI,
                "FT232R USB UART",
                &["/dev/ttyUSB0"],
            )],
        ),
    ]
}

/// What a search finds besides.
fn found() -> Vec<FoundDevice> {
    let boiler = "opc.tcp://192.168.1.23:4840";
    vec![
        device(
            "dev:ip:192.168.1.12",
            &["192.168.1.12"],
            &[computer(
                "raspberrypi",
                "192.168.1.12",
                "mdns",
                Some("SSH-2.0-OpenSSH_9.2p1 Raspbian-2"),
            )],
        ),
        device(
            "dev:ip:192.168.1.23",
            &["192.168.1.23"],
            &[opcua(
                boiler,
                "Boiler house",
                "basic256_sha256",
                "sign_and_encrypt",
            )],
        ),
        device(
            "dev:ip:192.168.1.24",
            &["192.168.1.24"],
            &[controller(
                "CX-23A5B7",
                "5.35.165.183.1.1",
                "192.168.1.24",
                &[],
            )],
        ),
        device(
            "dev:ip:192.168.1.26",
            &["192.168.1.26"],
            &[modbus("192.168.1.26:502", 1), modbus("192.168.1.26:502", 5)],
        ),
        device(
            "dev:ip:192.168.1.25",
            &["192.168.1.25"],
            &[mqtt("192.168.1.25:1883")],
        ),
        device(
            "dev:usb:dfu",
            &[],
            &[usb(
                "boot_loader",
                STM32_BOOT_LOADER,
                "STM32 boot loader (DFU)",
                &[],
            )],
        ),
    ]
}

fn view(around: Around, options: ViewOptions) -> DevicesView {
    let mut facts = host(RunMode::Simulate, "");
    facts.settings.additional_endpoints = vec![FILLING.to_owned()];
    let mut gateway = endpoint("Filling", "modbus_tcp", "Level gateway", "connected");
    gateway["params"] = json!({ "address": "192.168.1.26:502", "unit_id": 1 });
    let mut lost = endpoint("Filling", "modbus_tcp", "Dryer", "error");
    lost["id"] = json!("endpoint:Filling:modbus_tcp:1");
    lost["params"] = json!({ "address": "192.168.1.27:502", "unit_id": 1 });
    lost["detail"] = json!("modbus input refresh pending");
    let mut broker = endpoint("Filling", "mqtt", "Plant broker", "connected");
    broker["params"] = json!({ "broker": "192.168.1.25:1883" });
    let filling = answered(
        TargetOrigin::Configured,
        FILLING,
        None,
        status("running", "admin"),
        report(
            "host:raspberrypi",
            "raspberrypi",
            &["192.168.1.30"],
            vec![runtime(
                "Filling",
                "Filling",
                "connected",
                vec![gateway, lost, broker],
            )],
        ),
    );
    let mut request = request(facts);
    request.view = options;
    project_around(
        &gathered(open_project(), vec![filling]),
        &request,
        Some("host:desk"),
        NOW_MS,
        &Around {
            here: here(),
            own: vec!["192.168.1.10".parse().expect("an address")],
            ..around
        },
    )
}

/// Nobody has searched: only what the user wants to know of is there.
pub(super) fn by_itself() -> DevicesView {
    view(Around::default(), ViewOptions::default())
}

/// The first finds of a search that runs.
pub(super) fn while_searching() -> DevicesView {
    let mut first = found();
    first.truncate(2);
    let asked = Asked {
        status: Status {
            elapsed_ms: 3_600,
            deadline_ms: 10_000,
            devices: first,
            ..Status::default()
        },
        ..Asked::default()
    };
    view(
        Around {
            asked: Some(asked),
            ..Around::default()
        },
        ViewOptions::default(),
    )
}

/// The end of a search, with its options and the comparison with the project.
pub(super) fn after_a_search() -> DevicesView {
    let ran = |id: SourceId, count: u32| SourceProgress {
        id,
        state: SourceState::Found,
        count: Some(count),
        reason: None,
        warnings: Vec::new(),
    };
    let skipped = |id: SourceId, reason: &str| SourceProgress {
        id,
        state: SourceState::Skipped,
        count: None,
        reason: Some(reason.to_owned()),
        warnings: Vec::new(),
    };
    let status = Status {
        state: SearchState::Done,
        elapsed_ms: 10_000,
        deadline_ms: 10_000,
        sources: vec![
            ran(SourceId::TrustRuntime, 2),
            ran(SourceId::Ads, 1),
            ran(SourceId::ModbusTcp, 2),
            ran(SourceId::Mqtt, 1),
            ran(SourceId::Opcua, 1),
            skipped(
                SourceId::Ethercat,
                "Only a runtime reaches an EtherCAT bus.",
            ),
            ran(SourceId::Usb, 3),
            ran(SourceId::Computer, 2),
        ],
        devices: found(),
        unknown: false,
    };
    let mut around = Around {
        asked: Some(Asked {
            origin: Origin::Here,
            status,
            ..Asked::default()
        }),
        ..Around::default()
    };
    around.choices.compare = true;
    view(
        around,
        ViewOptions {
            search_options: true,
            ..ViewOptions::default()
        },
    )
}
