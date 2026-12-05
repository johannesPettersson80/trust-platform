//! The Modbus TCP I/O driver against a test server: register functions, point maps, error policies
//! and the safe-state handoff. The computer's driver runs the shared exchange of
//! `trust_runtime_services::io_drivers::modbus` (specification 11 §6.5), whose rules its own tests
//! prove; these tests prove the computer's transport and scan side over real connections,
//! `modbus_driver/bounds.rs` the scan side's deadlines, and `modbus_driver/wiring.rs` the wiring
//! that the shared exchange added.
//!
//! The safe-state tests run a program and need the toolchain of specification 44 §4.6 at
//! `TRUST_TOOLCHAIN`.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration as StdDuration, Instant};

#[path = "support/modbus.rs"]
mod modbus_support;

#[path = "modbus_driver/wiring.rs"]
mod wiring;

#[path = "modbus_driver/bounds.rs"]
mod bounds;

use modbus_support::{
    start_delayed_modbus_server, start_modbus_server, ModbusTestState, EVERY_REQUEST,
};
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::io::{IoAddress, IoDriver, IoSafeState, ModbusTcpDriver};
use trust_runtime::value::Value;
use trust_runtime::CompiledRuntime;

/// The most a read, a write, a safe-state handoff or a drop may take on the scan side while the
/// worker waits on [`SLOW_SERVER`]: the scan's own 40 ms deadline (specification 11, "Modbus
/// default-fault and deadline integrity") and the wake delay of a loaded computer, far below the
/// server's answer, so that a scan side that waits for the server fails.
const MODBUS_CI_SCAN_BOUND: StdDuration = StdDuration::from_millis(500);
/// How long the slow server of the bound tests takes to answer; the drivers wait 2 s for it.
const SLOW_SERVER: StdDuration = StdDuration::from_secs(1);

/// A program with an output word at `%QW0`, so the output image has the two bytes the safe state
/// writes.
const OUTPUT_WORD: &str = "
VAR_GLOBAL
    word_out AT %QW0 : WORD;
END_VAR

PROGRAM Main
END_PROGRAM
";

/// A runtime of [`OUTPUT_WORD`] whose safe state writes `0x1234` to `%QW0`, through a Modbus
/// driver to the test server at `addr`.
fn safe_state_runtime(addr: SocketAddr) -> CompiledRuntime {
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\ninput_start = 0\noutput_start = 0\ntimeout_ms = 2000\non_error = \"warn\"\n"
    ))
    .expect("params");
    let mut runtime = TestHarness::from_source(OUTPUT_WORD)
        .expect("the output word program compiles")
        .into_runtime();
    let mut safe_state = IoSafeState::default();
    safe_state.outputs.push((
        IoAddress::parse("%QW0").expect("safe-state output word"),
        Value::Word(0x1234),
    ));
    runtime.set_io_safe_state(safe_state);
    runtime.add_io_driver(
        "modbus-safe-state",
        Box::new(ModbusTcpDriver::from_params(&params).expect("driver")),
    );
    runtime
}

/// Waits up to 500 ms for the server's first holding register to hold `0x3412`, the safe state's
/// word on the wire; `what` says what a timeout means.
fn await_safe_state_word(state: &Mutex<ModbusTestState>, what: &str) {
    // The slow server answers after a second; the write reaches it within its timeout.
    let deadline = Instant::now() + StdDuration::from_secs(5);
    loop {
        let value = state
            .lock()
            .expect("modbus state lock")
            .holding_registers
            .first()
            .copied()
            .unwrap_or(0);
        if value == 0x3412 {
            return;
        }
        assert!(Instant::now() < deadline, "{what}, got 0x{value:04x}");
        thread::sleep(StdDuration::from_millis(5));
    }
}

#[test]
fn modbus_driver_reads_and_writes_default_register_functions() {
    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0x1122, 0x3344, 0, 0],
        vec![0u16; 4],
    )));
    let addr = start_modbus_server(Arc::clone(&state), 2);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\ninput_start = 0\noutput_start = 0\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 4];
    driver.read_inputs(&mut inputs).expect("read inputs");
    assert_eq!(inputs, vec![0x11, 0x22, 0x33, 0x44]);

    let outputs = vec![0xAA, 0xBB, 0xCC, 0xDD];
    driver.write_outputs(&outputs).expect("write outputs");
    let guard = state.lock().expect("modbus state lock");
    assert_eq!(guard.holding_registers[0], 0xAABB);
    assert_eq!(guard.holding_registers[1], 0xCCDD);
    assert_eq!(guard.functions, vec![0x04, 0x10]);
}

#[test]
fn modbus_raw_register_mode_uses_wire_big_endian_order() {
    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0x1234, 0xABCD],
        vec![0u16; 2],
    )));
    let addr = start_modbus_server(Arc::clone(&state), 2);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\ninput_start = 0\noutput_start = 0\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 4];

    driver.read_inputs(&mut inputs).expect("read raw registers");
    assert_eq!(
        inputs,
        vec![0x12, 0x34, 0xAB, 0xCD],
        "raw Modbus register reads must preserve big-endian wire byte order"
    );

    driver
        .write_outputs(&[0x55, 0xAA, 0xC0, 0xDE])
        .expect("write raw registers");
    let guard = state.lock().expect("modbus state lock");
    assert_eq!(guard.holding_registers[0], 0x55AA);
    assert_eq!(guard.holding_registers[1], 0xC0DE);
    assert_eq!(guard.functions, vec![0x04, 0x10]);
}

#[test]
fn modbus_explicit_input_functions_cover_fc01_fc02_fc03() {
    let state = Arc::new(Mutex::new(ModbusTestState {
        coils: vec![true, false, true, true, false, false, false, true],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\ninput_start = 0\ninput_function = \"read_coils\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 1];
    driver.read_inputs(&mut inputs).expect("read coils");
    assert_eq!(inputs, vec![0x8D]);
    assert_eq!(
        state.lock().expect("modbus state lock").functions,
        vec![0x01]
    );

    let state = Arc::new(Mutex::new(ModbusTestState {
        discrete_inputs: vec![false, true, false, true, true, false, false, false],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\ninput_start = 0\ninput_function = \"read_discrete_inputs\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 1];
    driver
        .read_inputs(&mut inputs)
        .expect("read discrete inputs");
    assert_eq!(inputs, vec![0x1A]);
    assert_eq!(
        state.lock().expect("modbus state lock").functions,
        vec![0x02]
    );

    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0u16; 1],
        vec![0x5566],
    )));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\ninput_start = 0\ninput_function = \"read_holding_registers\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 2];
    driver
        .read_inputs(&mut inputs)
        .expect("read holding registers");
    assert_eq!(inputs, vec![0x55, 0x66]);
    assert_eq!(
        state.lock().expect("modbus state lock").functions,
        vec![0x03]
    );
}

#[test]
fn modbus_explicit_output_functions_cover_fc05_fc06_fc15_fc16() {
    let state = Arc::new(Mutex::new(ModbusTestState {
        coils: vec![false; 8],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\noutput_start = 2\noutput_function = \"write_single_coil\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    driver.write_outputs(&[0x01]).expect("write single coil");
    let guard = state.lock().expect("modbus state lock");
    assert!(guard.coils[2]);
    assert_eq!(guard.functions, vec![0x05]);
    drop(guard);

    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0u16; 1],
        vec![0u16; 3],
    )));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\noutput_start = 1\noutput_function = \"write_single_register\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    driver
        .write_outputs(&[0x12, 0x34])
        .expect("write single register");
    let guard = state.lock().expect("modbus state lock");
    assert_eq!(guard.holding_registers[1], 0x1234);
    assert_eq!(guard.functions, vec![0x06]);
    drop(guard);

    let state = Arc::new(Mutex::new(ModbusTestState {
        coils: vec![false; 12],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\noutput_start = 1\noutput_function = \"write_multiple_coils\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    driver
        .write_outputs(&[0b0000_0101])
        .expect("write multiple coils");
    let guard = state.lock().expect("modbus state lock");
    assert!(guard.coils[1]);
    assert!(!guard.coils[2]);
    assert!(guard.coils[3]);
    assert_eq!(guard.functions, vec![0x0F]);
    drop(guard);

    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0u16; 1],
        vec![0u16; 3],
    )));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\noutput_start = 0\noutput_function = \"write_multiple_registers\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    driver
        .write_outputs(&[0xAA, 0xBB, 0xCC])
        .expect("write multiple registers");
    let guard = state.lock().expect("modbus state lock");
    assert_eq!(guard.holding_registers[0], 0xAABB);
    assert_eq!(guard.holding_registers[1], 0xCC00);
    assert_eq!(guard.functions, vec![0x10]);
}

#[test]
fn modbus_point_map_reads_scaled_registers_and_coils() {
    let state = Arc::new(Mutex::new(ModbusTestState {
        coils: vec![false, false, true, false],
        holding_registers: vec![0xE803, 0x0000],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 2);
    let params: toml::Value = toml::from_str(&format!(
        r#"
address = "{addr}"
unit_id = 1

[[input_points]]
image_offset = 0
image_bit = 3
address = 2
function = "read_coils"
data_type = "bool"

[[input_points]]
image_offset = 1
address = 0
function = "read_holding_registers"
data_type = "u32"
scale = 0.5
offset = 1.0
byte_order = "little"
word_order = "little"
"#
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 5];

    driver.read_inputs(&mut inputs).expect("read mapped inputs");

    assert_eq!(inputs[0], 0b0000_1000);
    assert_eq!(&inputs[1..5], &501u32.to_le_bytes());
    assert_eq!(
        state.lock().expect("modbus state lock").functions,
        vec![0x01, 0x03]
    );
}

#[test]
fn modbus_nonfinite_mapped_read_preserves_complete_input_image() {
    let nan_bits = f32::NAN.to_bits();
    let state = Arc::new(Mutex::new(ModbusTestState {
        holding_registers: vec![
            42,
            (nan_bits >> 16) as u16,
            (nan_bits & u32::from(u16::MAX)) as u16,
        ],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 2);
    let params: toml::Value = toml::from_str(&format!(
        r#"
address = "{addr}"
unit_id = 1

[[input_points]]
image_offset = 0
address = 0
function = "read_holding_registers"
data_type = "u16"

[[input_points]]
image_offset = 2
address = 1
function = "read_holding_registers"
data_type = "f32"
byte_order = "big"
word_order = "big"
"#
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let before = vec![0xA5; 6];
    let mut inputs = before.clone();

    let err = driver
        .read_inputs(&mut inputs)
        .expect_err("non-finite mapped input must reject the complete read");

    assert!(
        err.to_string().contains("finite"),
        "expected finite-value diagnostic, got {err}"
    );
    assert_eq!(
        inputs, before,
        "a later non-finite point must not expose earlier points from the rejected read"
    );
}

#[test]
fn modbus_scaled_f32_read_rejects_declared_width_overflow_without_mutation() {
    let bits = f32::MAX.to_bits();
    let state = Arc::new(Mutex::new(ModbusTestState {
        holding_registers: vec![(bits >> 16) as u16, bits as u16],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        r#"
address = "{addr}"

[[input_points]]
image_offset = 0
address = 0
function = "read_holding_registers"
data_type = "f32"
scale = 2.0
"#
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = [0xA5; 4];

    let error = driver
        .read_inputs(&mut inputs)
        .expect_err("scaled F32 overflow must fail");
    assert!(error.to_string().contains("finite"));
    assert_eq!(inputs, [0xA5; 4]);
}

/// "A finite `f64` result that becomes non-finite at `f32` width is rejected before process-image
/// mutation or Modbus wire encoding": `f32::MAX` scaled back by 0.5 is beyond an `f32`. An infinity
/// in the output image is refused the same way, before any request: a non-finite `REAL` never
/// becomes a register payload (the case of the computer's former point-map unit test, moved onto
/// the shared exchange).
#[test]
fn modbus_inverse_scaled_f32_write_rejects_declared_width_overflow_before_send() {
    let state = Arc::new(Mutex::new(ModbusTestState {
        holding_registers: vec![0; 2],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 1);
    let params: toml::Value = toml::from_str(&format!(
        r#"
address = "{addr}"

[[output_points]]
image_offset = 0
address = 0
function = "write_multiple_registers"
data_type = "f32"
scale = 0.5
"#
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");

    for (image, refusal) in [
        (
            f32::MAX.to_le_bytes(),
            "modbus mapped F32 wire value must remain finite after narrowing",
        ),
        (
            f32::INFINITY.to_le_bytes(),
            "modbus mapped F32 process-image value must be finite",
        ),
    ] {
        let error = driver
            .write_outputs(&image)
            .expect_err("a non-finite F32 output must fail");
        assert_eq!(error, RuntimeError::IoDriver(refusal.into()));
    }
    let guard = state.lock().expect("modbus state lock");
    assert!(
        guard.functions.is_empty(),
        "failed preflight reached server"
    );
    assert_eq!(guard.holding_registers, vec![0; 2]);
}

#[test]
fn modbus_point_map_writes_scaled_registers_and_coils() {
    let state = Arc::new(Mutex::new(ModbusTestState {
        coils: vec![false; 8],
        holding_registers: vec![0u16; 4],
        ..ModbusTestState::default()
    }));
    let addr = start_modbus_server(Arc::clone(&state), 3);
    let params: toml::Value = toml::from_str(&format!(
        r#"
address = "{addr}"
unit_id = 1

[[output_points]]
image_offset = 0
image_bit = 1
address = 2
function = "write_multiple_coils"
data_type = "bool"

[[output_points]]
image_offset = 1
address = 0
function = "write_multiple_registers"
data_type = "u32"
scale = 0.5
offset = 1.0
byte_order = "little"
word_order = "little"

[[output_points]]
image_offset = 5
address = 3
function = "write_single_register"
data_type = "u16"
scale = 0.5
offset = 10.0
byte_order = "little"
"#
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut outputs = vec![0u8; 7];
    outputs[0] = 0b0000_0010;
    outputs[1..5].copy_from_slice(&501u32.to_le_bytes());
    outputs[5..7].copy_from_slice(&60u16.to_le_bytes());

    match driver.write_outputs(&outputs) {
        Ok(()) => {}
        Err(RuntimeError::IoTransport(message))
            if message.as_str() == "modbus output handoff pending" => {}
        Err(error) => panic!("write mapped outputs: {error}"),
    }

    let deadline = Instant::now() + StdDuration::from_secs(10);
    loop {
        let guard = state.lock().expect("modbus state lock");
        let written = guard.coils[2]
            && guard.holding_registers[0] == 0xE803
            && guard.holding_registers[1] == 0x0000
            && guard.holding_registers[3] == 0x6400
            && guard.functions == vec![0x0F, 0x10, 0x06];
        if written {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "mapped Modbus output handoff should eventually reach device, state={guard:?}"
        );
        drop(guard);
        thread::sleep(StdDuration::from_millis(5));
    }

    let guard = state.lock().expect("modbus state lock");
    assert!(guard.coils[2]);
    assert_eq!(guard.holding_registers[0], 0xE803);
    assert_eq!(guard.holding_registers[1], 0x0000);
    assert_eq!(guard.holding_registers[3], 0x6400);
    assert_eq!(guard.functions, vec![0x0F, 0x10, 0x06]);
}

#[test]
fn modbus_point_map_rejects_invalid_type_and_scaling_config() {
    let params: toml::Value = toml::from_str(
        r#"
address = "127.0.0.1:65000"

[[input_points]]
image_offset = 0
address = 0
function = "read_coils"
data_type = "u16"
"#,
    )
    .expect("params");
    let err = ModbusTcpDriver::from_params(&params).expect_err("coil map type must fail");
    assert!(
        err.to_string().contains("input_points"),
        "unexpected error: {err}"
    );

    let params: toml::Value = toml::from_str(
        r#"
address = "127.0.0.1:65000"

[[output_points]]
image_offset = 0
address = 0
function = "write_single_register"
data_type = "u16"
scale = 0.0
"#,
    )
    .expect("params");
    let err = ModbusTcpDriver::from_params(&params).expect_err("zero scale must fail");
    assert!(err.to_string().contains("scale"), "unexpected error: {err}");
}

/// "An unknown or direction-incompatible function is rejected during configuration", naming the
/// key. The refusal was the computer's own `io.params.input_function: unsupported Modbus function`;
/// it is now the shared rules' `modbus-tcp: <key>: <reason>`, as the driver's parameters are read by
/// the one implementation on every runtime (specification 11 §6.5, "The protocol is one
/// implementation on every runtime"; specification 34 §5.1.1, section 8: a chip and a computer
/// take a driver's keys with the same checks).
#[test]
fn modbus_rejects_unknown_function_config() {
    let params: toml::Value =
        toml::from_str("address = \"127.0.0.1:65000\"\ninput_function = \"read_magic\"\n")
            .expect("params");
    let err = ModbusTcpDriver::from_params(&params).expect_err("invalid function must fail");
    assert_eq!(
        err,
        RuntimeError::InvalidConfig(
            "modbus-tcp: input_function: must be read_coils, read_discrete_inputs, \
             read_holding_registers or read_input_registers, not \"read_magic\""
                .into()
        )
    );
}

#[test]
fn modbus_driver_warn_policy_degrades_without_transport_error() {
    // Nothing listens on port 1, below every operating system's ephemeral ports (checklist W36).
    let params: toml::Value = toml::from_str(
        "address = \"127.0.0.1:1\"\nunit_id = 1\ninput_start = 0\noutput_start = 0\non_error = \"warn\"\n",
    )
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 2];
    let result = driver.read_inputs(&mut inputs);
    assert!(
        result.is_ok(),
        "warn policy should degrade health without faulting the scan"
    );
    let health = driver.health();
    match health {
        trust_runtime::io::IoDriverHealth::Degraded { .. } => {}
        other => panic!("expected degraded health, got {other:?}"),
    }
}

#[test]
fn modbus_driver_ignore_policy_degrades_without_transport_error() {
    // Nothing listens on port 1, below every operating system's ephemeral ports (checklist W36).
    let params: toml::Value = toml::from_str(
        "address = \"127.0.0.1:1\"\nunit_id = 1\ninput_start = 0\noutput_start = 0\non_error = \"ignore\"\n",
    )
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 2];
    let result = driver.read_inputs(&mut inputs);
    assert!(
        result.is_ok(),
        "ignore policy should degrade health without faulting the scan"
    );
    let health = driver.health();
    match health {
        trust_runtime::io::IoDriverHealth::Degraded { .. } => {}
        other => panic!("expected degraded health, got {other:?}"),
    }
}

#[test]
fn modbus_driver_write_failure_follows_on_error_policy() {
    for (policy, should_error) in [("fault", true), ("warn", false), ("ignore", false)] {
        let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
            vec![0u16; 1],
            vec![],
        )));
        let addr = start_modbus_server(state, 1);
        let params: toml::Value = toml::from_str(&format!(
            "address = \"{addr}\"\nunit_id = 1\ninput_start = 0\noutput_start = 0\ntimeout_ms = 1000\non_error = \"{policy}\"\n"
        ))
        .expect("params");
        let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");

        let result = driver.write_outputs(&[0x12, 0x34]);

        if should_error && result.is_err() {
            // Fast platforms can observe the worker-completed fault in the scan wait.
        } else {
            assert!(
                result.is_ok(),
                "{policy} write handoff should be bounded while worker reports the Modbus exception"
            );
        }
        let health = wait_for_modbus_health(&driver, policy);
        match (policy, health) {
            ("fault", trust_runtime::io::IoDriverHealth::Faulted { .. }) => {}
            ("warn" | "ignore", trust_runtime::io::IoDriverHealth::Degraded { .. }) => {}
            (_, other) => panic!("unexpected {policy} health after write failure: {other:?}"),
        }
    }
}

fn wait_for_modbus_health(
    driver: &ModbusTcpDriver,
    policy: &str,
) -> trust_runtime::io::IoDriverHealth {
    let deadline = Instant::now() + StdDuration::from_secs(10);
    loop {
        let health = driver.health();
        let expected = matches!(
            (policy, &health),
            ("fault", trust_runtime::io::IoDriverHealth::Faulted { .. })
                | (
                    "warn" | "ignore",
                    trust_runtime::io::IoDriverHealth::Degraded { .. },
                )
        );
        if expected {
            return health;
        }
        assert!(
            Instant::now() < deadline,
            "{policy} Modbus write failure did not reach expected health state, last={health:?}"
        );
        thread::sleep(StdDuration::from_millis(5));
    }
}

#[test]
fn modbus_safe_state_handoff_succeeds_when_worker_confirms_delivery() {
    let delay = StdDuration::ZERO;
    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0u16; 1],
        vec![0u16; 1],
    )));
    let addr = start_delayed_modbus_server(Arc::clone(&state), delay);
    let mut runtime = safe_state_runtime(addr);

    let started = Instant::now();
    runtime
        .apply_io_safe_state()
        .expect("completed safe-state handoff should be confirmed");
    let elapsed = started.elapsed();

    assert!(
        elapsed < MODBUS_CI_SCAN_BOUND,
        "confirmed safe-state output handoff must remain bounded, elapsed={elapsed:?}"
    );

    await_safe_state_word(
        &state,
        "safe-state output should eventually reach the delayed Modbus device",
    );
}

#[test]
fn modbus_safe_state_handoff_reports_unconfirmed_worker_delivery() {
    let delay = SLOW_SERVER;
    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0u16; 1],
        vec![0u16; 1],
    )));
    let addr = start_delayed_modbus_server(Arc::clone(&state), delay);
    let mut runtime = safe_state_runtime(addr);

    let started = Instant::now();
    let error = runtime
        .apply_io_safe_state()
        .expect_err("pending worker delivery must not confirm physical safe state");
    let elapsed = started.elapsed();

    assert!(
        elapsed < MODBUS_CI_SCAN_BOUND,
        "unconfirmed safe-state handoff must return within the scan bound, elapsed={elapsed:?}"
    );
    assert!(
        error.to_string().contains("modbus-safe-state")
            && error.to_string().contains("unconfirmed"),
        "expected named unconfirmed Modbus safe-state error, got {error}"
    );

    await_safe_state_word(
        &state,
        "a later delivery must not erase the earlier unconfirmed result",
    );
}

/// The first input read whose refresh completed. A refresh that misses the worker's scan-side
/// deadline on a loaded system reads `modbus input refresh pending` (specification 11, "Modbus
/// default-fault and deadline integrity"), and a later read takes the server's answer: on
/// 12 November 2026 a Windows runner gave the pending error where a test expected the server's
/// exception. Reads for up to five seconds. Each read is a refresh of its own, a request on the
/// wire, so a test that reads with it gives its server [`EVERY_REQUEST`]: a server that answered
/// two requests had closed its connection by the write that followed such reads, on a Windows
/// runner (checklist W63).
fn read_settled(driver: &mut ModbusTcpDriver, inputs: &mut [u8]) -> Result<(), RuntimeError> {
    let pending = RuntimeError::IoTransport("modbus input refresh pending".into());
    let deadline = Instant::now() + StdDuration::from_secs(5);
    loop {
        let read = driver.read_inputs(inputs);
        if read.as_ref().err() != Some(&pending) || Instant::now() >= deadline {
            return read;
        }
        thread::sleep(StdDuration::from_millis(10));
    }
}

/// "A Modbus exception remains an `IoAddress` error", and "An exception response is the typed
/// exception error with its code and the specification's name for it": the server has one input
/// register, so the read of register 7 is refused with exception 2, ILLEGAL DATA ADDRESS (V1.1b3
/// §7). The text was the computer's `modbus exception code 2`; the shared exchange adds the name,
/// the function and the address, as the specification asks.
#[test]
fn modbus_exception_is_not_reported_as_generic_transport() {
    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0u16; 1],
        vec![0u16; 1],
    )));
    let addr = start_modbus_server(state, EVERY_REQUEST);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 1\ninput_start = 7\noutput_start = 0\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let mut inputs = vec![0u8; 2];

    let err =
        read_settled(&mut driver, &mut inputs).expect_err("Modbus exception must be observable");
    assert_eq!(
        err,
        RuntimeError::IoAddress(
            "modbus exception code 2 (ILLEGAL DATA ADDRESS): 0x04 Read Input Registers at \
             address 7"
                .into()
        )
    );
}

/// Specification 42, §4 item 9: after an exception reply the driver's own words name the server,
/// its unit and the exception by its name in the Modbus application protocol.
#[test]
fn modbus_detail_names_the_server_unit_and_its_last_exception() {
    let state = Arc::new(Mutex::new(ModbusTestState::with_registers(
        vec![0u16; 1],
        vec![],
    )));
    let addr = start_modbus_server(state, 1);
    let params: toml::Value = toml::from_str(&format!(
        "address = \"{addr}\"\nunit_id = 7\ninput_start = 0\noutput_start = 0\ntimeout_ms = 1000\non_error = \"warn\"\n"
    ))
    .expect("params");
    let mut driver = ModbusTcpDriver::from_params(&params).expect("driver");
    let _ = driver.write_outputs(&[0x12, 0x34]);
    let expected = format!("{addr} unit 7, exception 02 illegal data address");
    let deadline = Instant::now() + StdDuration::from_secs(10);
    loop {
        let detail = driver
            .detail()
            .map(|text| text.to_string())
            .unwrap_or_default();
        if detail == expected {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "detail {detail:?}, expected {expected:?}"
        );
        thread::sleep(StdDuration::from_millis(5));
    }
}
