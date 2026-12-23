//! What an exchange says of the chain (specification 11, the EtherCAT driver).

use super::*;

/// The coupler, a digital input terminal, a digital output terminal and one with both.
fn chain() -> Vec<ChainDevice> {
    [
        ("EK1100", false, false),
        ("EL1008", true, false),
        ("EL2008", false, true),
        ("EL1859", true, true),
    ]
    .map(|(name, has_inputs, has_outputs)| ChainDevice {
        name: name.into(),
        has_inputs,
        has_outputs,
    })
    .into()
}

const OP: [SubDeviceState; 4] = [SubDeviceState::Op; 4];

/// The chain with `state` at `slot` and a full working counter.
fn with(slot: usize, state: SubDeviceState) -> Result<(), RuntimeError> {
    let mut states = OP;
    states[slot] = state;
    check_exchange(&chain(), &states, 6)
}

fn refusal(result: Result<(), RuntimeError>) -> String {
    result.expect_err("a failed exchange").to_string()
}

#[test]
fn discovery_checks_the_layout_before_the_first_exchange() {
    // Specification 11 keeps discovery separate from the first exchange. Catch a transport error
    // hiding an empty chain during discovery or faulting both paths on the first read under warn.
    let params = toml::from_str("adapter = 'mock'\non_error = 'warn'").expect("parameters");
    let mut driver = EthercatIoDriver::from_params(&params).expect("a driver");
    let (_, _, pdu_loop) = adapter_pdu_storage("ethercat-first-exchange")
        .try_split()
        .expect("an offline bus");
    let mut bus = EthercrabBus {
        runtime: tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime"),
        maindevice: Arc::new(MainDevice::new(
            pdu_loop,
            Timeouts::default(),
            MainDeviceConfig::default(),
        )),
        group: EthercrabGroup::default(),
        devices: Vec::new(),
        transport_error: Arc::new(Mutex::new(Some("transport stopped".into()))),
    };
    assert_eq!(
        bus.discover(&driver.config),
        Err(RuntimeError::IoDriver(
            "ethercat discovery found no subdevices".into()
        ))
    );

    // Use the mock's valid layout, then let the same offline transport fail the first read.
    driver.ensure_discovered().expect("the configured layout");
    driver.bus = Box::new(bus);
    let mut image = [0xA5];
    assert_eq!(driver.read_inputs(&mut image), Ok(()));
    assert_eq!(image, [0xA5]);
    assert_eq!(
        driver.health(),
        IoDriverHealth::Degraded {
            error: "ethercat read: i/o driver error 'transport stopped'".into()
        }
    );
    assert_eq!(driver.output_health(), IoDriverHealth::Ok);
}

#[test]
fn an_exchange_with_the_whole_chain_succeeds() {
    // Specification 11: the inputs count 1, the outputs 2, so this chain's counter is 0 + 1 + 2 + 3 = 6,
    // and 7 when the frames' border lies in a terminal's inputs. Catches a coupler that is expected to
    // exchange data, and a chain refused for process data in two frames.
    assert_eq!(check_exchange(&chain(), &OP, 6), Ok(()));
    assert_eq!(check_exchange(&chain(), &OP, 7), Ok(()));
}

#[test]
fn a_terminal_that_left_the_bus_fails_the_exchange() {
    // Specification 11 (checklist G938): a terminal without power gives no state, and the counter lacks
    // what it gave. Catches the exchange that succeeded with its last inputs, and one that is judged by the
    // states of the group together, which are all OP without the one that is missing.
    let gone = refusal(with(1, SubDeviceState::None));
    assert!(gone.contains("EL1008@1 does not answer"), "{gone}");
    let gone = refusal(check_exchange(&chain(), &OP[..3], 3));
    assert!(gone.contains("EL1859@3 does not answer"), "{gone}");
}

#[test]
fn a_terminal_outside_op_fails_the_exchange() {
    // Specification 11: an output terminal whose watchdog ran out is in SAFE-OP and switches nothing.
    // Catches outputs that are reported as written there, and a coupler that is left out of the check.
    let held = refusal(with(2, SubDeviceState::SafeOp));
    assert!(
        held.contains("EL2008@2 is in the state Safe-Operational, not Operational"),
        "{held}"
    );
    let held = refusal(with(0, SubDeviceState::PreOp));
    assert!(
        held.contains("EK1100@0 is in the state Pre-Operational"),
        "{held}"
    );
}

#[test]
fn a_short_working_counter_fails_the_exchange() {
    // Specification 11: every terminal answers in OP, and one of them did not take its outputs (6 - 2) or
    // give its inputs (6 - 1). Catches a counter that nobody reads.
    for counted in [4, 5] {
        let short = refusal(check_exchange(&chain(), &OP, counted));
        assert!(
            short.contains(&format!(
                "the working counter is {counted}, and the chain's is 6"
            )),
            "{short}"
        );
    }
}
