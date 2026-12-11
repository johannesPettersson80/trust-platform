#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ethercat_config_defaults_cover_ek1100_elx008() {
        let config = EthercatConfig::from_params(&toml::Value::Table(toml::map::Map::new()))
            .expect("default config");
        assert_eq!(config.adapter.as_str(), "mock");
        assert_eq!(config.expected_input_bytes, 1);
        assert_eq!(config.expected_output_bytes, 1);
        assert!(config
            .modules
            .iter()
            .any(|module| module.model.as_str() == "EK1100"));
    }

    #[test]
    fn ethercat_config_accepts_hardware_adapter_name() {
        let params: toml::Value = toml::from_str("adapter = 'eth0'").expect("parse params");
        let config = EthercatConfig::from_params(&params).expect("hardware adapter should parse");
        assert_eq!(config.adapter.as_str(), "eth0");
    }

    /// An unknown key at the root or in a module is refused with its place and the keys that its
    /// table takes, and `selected_channels`, which Devices & Connections writes, is taken
    /// (specification 11 §6.5; specification 25 §5.2). Each list is the constant's, written out
    /// by hand. Catches a misspelt setting dropped without a word, such as `timeout` for
    /// `timeout_ms`, which leaves the default of 250 ms, or a module's `channel` for `channels`,
    /// which leaves 8 channels; the wrong module named; and a project that the panel wrote refused.
    #[test]
    fn ethercat_config_refuses_unknown_keys_and_takes_the_panels_channels() {
        for (text, expected) in [
            (
                "timeout = 100",
                "io.params.timeout: unknown key; the ethercat driver takes adapter, cycle_warn_ms, \
                 mock_fail_read, mock_fail_write, mock_inputs, mock_latency_ms, modules, on_error, \
                 selected_channels and timeout_ms",
            ),
            (
                "[[modules]]\nmodel = \"EK1100\"\n[[modules]]\nmodel = \"EL1004\"\nchannel = 4\n",
                "io.params.modules[1].channel: unknown key; an ethercat module takes channels, \
                 model and slot",
            ),
        ] {
            let params: toml::Value = toml::from_str(text).expect("parse params");
            assert_eq!(
                EthercatConfig::from_params(&params).map(|_| ()),
                Err(RuntimeError::InvalidConfig(expected.into())),
                "{text}"
            );
        }
        let params: toml::Value = toml::from_str(
            r#"
adapter = "mock"
timeout_ms = 100
cycle_warn_ms = 10
on_error = "warn"
mock_inputs = ["0F"]
mock_latency_ms = 1
mock_fail_read = false
mock_fail_write = false
selected_channels = ["ethercat.slot1.channel0"]
[[modules]]
model = "EK1100"
slot = 0
channels = 1
[[modules]]
model = "EL1004"
slot = 1
channels = 4
"#,
        )
        .expect("parse params");
        let config = EthercatConfig::from_params(&params).expect("every key that the driver takes");
        assert_eq!(config.timeout, StdDuration::from_millis(100));
        assert_eq!(config.cycle_warn, StdDuration::from_millis(10));
        assert_eq!(config.mock_latency, StdDuration::from_millis(1));
        assert_eq!(config.expected_input_bytes, 1);
        assert_eq!(config.mock_inputs, [vec![0x0F]]);
    }

    #[test]
    fn ethercat_driver_mock_reads_and_writes_images() {
        let params: toml::Value = toml::from_str(
            r#"
adapter = "mock"
timeout_ms = 250
cycle_warn_ms = 250
mock_inputs = ["01", "00"]
[[modules]]
model = "EK1100"
slot = 0
[[modules]]
model = "EL1008"
slot = 1
channels = 8
[[modules]]
model = "EL2008"
slot = 2
channels = 8
"#,
        )
        .expect("parse params");
        let mut driver = EthercatIoDriver::from_params(&params).expect("driver");
        let mut inputs = [0u8; 1];
        driver.read_inputs(&mut inputs).expect("read");
        assert_eq!(inputs, [0x01]);
        driver.write_outputs(&[0xAA]).expect("write");
        let health = driver.health();
        assert!(
            matches!(health, IoDriverHealth::Ok),
            "mock image exchange unexpectedly changed health: {health:?}"
        );
    }

    /// The simulated bus's reads take the frames of `mock_inputs` in turn and start again after
    /// the last, an empty frame among them, which reads every input 0 (specification 11 §6.5).
    /// With the frames `01`, an empty one and `02`, five reads give 01, 00, 02, 01 and 00. Wrong
    /// behaviour caught: an empty frame read once and then dropped from the turn, which gave 01,
    /// 00, 02, 01 and 02.
    #[test]
    fn the_mock_buss_reads_take_every_frame_in_turn_an_empty_one_among_them() {
        let mut driver = mock_driver(250, "fault", r#"mock_inputs = ["01", "", "02"]"#);
        let mut inputs = [0xFF_u8; 1];
        let mut read = Vec::new();
        for _ in 0..5 {
            driver.read_inputs(&mut inputs).expect("the mock bus reads");
            read.push(inputs[0]);
        }
        assert_eq!(read, [0x01, 0x00, 0x02, 0x01, 0x00]);
    }

    /// A frame of `mock_inputs` is hex text, two digits a byte with white space allowed
    /// (specification 11 §6.5): `"0a FF"` gives the bytes 0x0A and 0xFF, and an empty text gives
    /// none. A frame with a character that is not a hex digit, such as `é` or `+`, or with an odd
    /// number of digits is refused with its place. Wrong behaviour caught: the driver cut the text
    /// by byte, so it panicked on `"aé1"`, whose `é` takes two bytes, when it read its
    /// parameters, at the runtime's start or in a check of the project, and refused `"aé"` for an
    /// odd number of digits; and it took `"+1"` as the byte 1.
    #[test]
    fn a_mock_frame_is_hex_text_and_other_text_is_refused_with_its_place() {
        let frames = |text: &str| {
            let params: toml::Value =
                toml::from_str(&format!("mock_inputs = [\"01\", {text}]")).expect("parse params");
            EthercatConfig::from_params(&params).map(|config| config.mock_inputs)
        };
        assert_eq!(frames(r#""0a FF""#), Ok(vec![vec![0x01], vec![0x0A, 0xFF]]));
        assert_eq!(frames(r#""""#), Ok(vec![vec![0x01], Vec::new()]));
        for (text, reason) in [
            (r#""aé""#, "invalid hex digit"),
            (r#""+1""#, "invalid hex digit"),
            (r#""aé1""#, "expected even number of hex characters"),
            (r#""012""#, "expected even number of hex characters"),
        ] {
            assert_eq!(
                frames(text),
                Err(RuntimeError::InvalidConfig(
                    format!("io.params.mock_inputs[1] invalid hex payload: {reason}").into()
                )),
                "{text}"
            );
        }
    }

    #[test]
    fn ethercat_driver_fault_policy_propagates_driver_failure() {
        let params: toml::Value = toml::from_str(
            r#"
adapter = "mock"
mock_fail_read = true
on_error = "fault"
[[modules]]
model = "EK1100"
slot = 0
[[modules]]
model = "EL1008"
slot = 1
[[modules]]
model = "EL2008"
slot = 2
"#,
        )
        .expect("parse params");
        let mut driver = EthercatIoDriver::from_params(&params).expect("driver");
        let mut inputs = [0u8; 1];
        let err = driver
            .read_inputs(&mut inputs)
            .expect_err("fault policy should fail cycle");
        assert!(err.to_string().contains("ethercat read"));
        assert!(matches!(driver.health(), IoDriverHealth::Faulted { .. }));
    }

    #[test]
    fn ethercat_driver_warn_policy_degrades_and_reports_error() {
        let params: toml::Value = toml::from_str(
            r#"
adapter = "mock"
mock_fail_write = true
on_error = "warn"
[[modules]]
model = "EK1100"
slot = 0
[[modules]]
model = "EL1008"
slot = 1
[[modules]]
model = "EL2008"
slot = 2
"#,
        )
        .expect("parse params");
        let mut driver = EthercatIoDriver::from_params(&params).expect("driver");
        let mut inputs = [0u8; 1];
        driver.read_inputs(&mut inputs).expect("read");
        driver
            .write_outputs(&[0x01])
            .expect("warn policy should degrade without failing the cycle");
        let IoDriverHealth::Degraded { error } = driver.health() else {
            panic!("warn policy should degrade health after write failure");
        };
        assert!(error.contains("mock ethercat write failure"));
    }

    #[cfg(all(feature = "ethercat-wire", unix))]
    #[test]
    fn ethercat_hardware_open_failure_faults_without_blocking_startup() {
        let params: toml::Value = toml::from_str(
            r#"
adapter = "definitely-missing-adapter"
on_error = "warn"
"#,
        )
        .expect("parse params");
        let mut driver = EthercatIoDriver::from_params(&params)
            .expect("driver creation should not fail when hardware is missing");
        let mut inputs = [0u8; 1];
        driver
            .read_inputs(&mut inputs)
            .expect_err("warn policy should report missing hardware");
        assert!(matches!(driver.health(), IoDriverHealth::Faulted { .. }));
    }

    /// The example's chain on the mock bus with `timeout_ms = 250`, `cycle_warn_ms = 5` and
    /// `on_error`, discovered, whose exchanges a test times by hand.
    fn discovered_mock(on_error: &str, extra: &str) -> EthercatIoDriver {
        discovered_mock_with_timeout(250, on_error, extra)
    }

    /// The example's chain on the mock bus with `timeout_ms`, `cycle_warn_ms = 5`, `on_error` and
    /// the keys `extra`, discovered.
    fn discovered_mock_with_timeout(
        timeout_ms: u64,
        on_error: &str,
        extra: &str,
    ) -> EthercatIoDriver {
        let mut driver = mock_driver(timeout_ms, on_error, extra);
        driver
            .ensure_discovered()
            .expect("the mock bus has the declared chain");
        driver
    }

    /// The example's chain on the mock bus with `timeout_ms`, `cycle_warn_ms = 5`, `on_error` and
    /// the keys `extra`, not yet discovered.
    fn mock_driver(timeout_ms: u64, on_error: &str, extra: &str) -> EthercatIoDriver {
        let params: toml::Value = toml::from_str(&format!(
            r#"
adapter = "mock"
timeout_ms = {timeout_ms}
cycle_warn_ms = 5
on_error = "{on_error}"
{extra}
[[modules]]
model = "EK1100"
slot = 0
[[modules]]
model = "EL1008"
slot = 1
channels = 8
[[modules]]
model = "EL2008"
slot = 2
channels = 8
"#
        ))
        .expect("parse params");
        EthercatIoDriver::from_params(&params).expect("driver")
    }

    #[test]
    fn a_slow_read_warns_until_a_read_within_the_warning_time_and_never_unconfirms_the_outputs() {
        // Specification 11, the EtherCAT driver: a read that the bus completes in 7 ms, past
        // `cycle_warn_ms = 5` and within `timeout_ms = 250`, delivered; its cycle-time warning
        // degrades the driver's health with the time, and the next read within 5 ms ends it. A
        // read concerns the input path alone, so the output path that a safe-state handoff
        // depends on stays `Ok` (safe-state handoff confirmation). Catches the warning that stayed
        // for good (until 2 December 2026 the recovery branch set `Ok` only on an `Ok` health) and
        // a read's warning that left the safe state of a stop unconfirmed (W56).
        let mut driver = discovered_mock("fault", "");
        driver
            .enforce_timing(Exchange::Read, StdDuration::from_millis(7))
            .expect("a read within its timeout is no failure");
        assert_eq!(
            driver.health(),
            IoDriverHealth::Degraded {
                error: "ethercat read cycle 7.000ms exceeded 5.000ms".into()
            }
        );
        assert_eq!(driver.output_health(), IoDriverHealth::Ok);
        driver
            .enforce_timing(Exchange::Read, StdDuration::from_millis(1))
            .expect("a read within the warning time");
        assert_eq!(driver.health(), IoDriverHealth::Ok);
    }

    #[test]
    fn a_slow_write_within_its_timeout_delivered_its_outputs() {
        // Specification 11, the EtherCAT driver: a write that the bus completes in 7 ms, past
        // `cycle_warn_ms = 5` and within `timeout_ms = 250`, delivered its outputs. Its warning is
        // telemetry in the driver's health and leaves the output path `Ok`, so a safe-state
        // handoff that ends so is confirmed; the next write within 5 ms ends the warning. Catches
        // a cycle-time warning that unconfirms a delivered safe state, which ended a stop on a
        // busy computer in `Faulted` with exit status 1 (W56).
        let mut driver = discovered_mock("fault", "");
        driver
            .enforce_timing(Exchange::Write, StdDuration::from_millis(7))
            .expect("a write within its timeout is no failure");
        assert_eq!(
            driver.health(),
            IoDriverHealth::Degraded {
                error: "ethercat write cycle 7.000ms exceeded 5.000ms".into()
            }
        );
        assert_eq!(driver.output_health(), IoDriverHealth::Ok);
        driver
            .enforce_timing(Exchange::Write, StdDuration::from_millis(1))
            .expect("a write within the warning time");
        assert_eq!(driver.health(), IoDriverHealth::Ok);
    }

    #[test]
    fn a_write_past_its_timeout_leaves_the_output_path_unconfirmed_under_warn() {
        // Specification 11: a write that takes 300 ms, past `timeout_ms = 250`, failed. Under
        // `on_error = "warn"` the call returns and the output path is degraded with the timeout,
        // so a safe-state handoff that ends so is unconfirmed, even though the call returned
        // (safe-state handoff confirmation). Catches a fix that took every completed write for a
        // delivered one.
        let mut driver = discovered_mock("warn", "");
        driver
            .enforce_timing(Exchange::Write, StdDuration::from_millis(300))
            .expect("warn lets the scan go on");
        let IoDriverHealth::Degraded { error } = driver.output_health() else {
            panic!("the timed-out write degrades the output path");
        };
        assert!(
            error.contains("ethercat write timeout 300.000ms exceeded 250.000ms"),
            "{error}"
        );
    }

    #[test]
    fn a_failed_read_under_warn_degrades_the_driver_but_not_its_output_path() {
        // Specification 11, safe-state handoff confirmation: input-path conditions degrade the
        // driver's health but not the output path. With `mock_fail_read = true` and
        // `on_error = "warn"` every read fails and returns; the health is degraded with the
        // failure, the output path stays `Ok`. Catches a read's failure that unconfirms the safe
        // state, as the shared health did until 2 December 2026.
        let mut driver = discovered_mock("warn", "mock_fail_read = true");
        let mut inputs = [0u8; 1];
        driver
            .read_inputs(&mut inputs)
            .expect("warn lets the scan go on");
        let IoDriverHealth::Degraded { error } = driver.health() else {
            panic!("the failed read degrades the driver");
        };
        assert!(error.contains("mock ethercat read failure"), "{error}");
        assert_eq!(driver.output_health(), IoDriverHealth::Ok);
    }

    #[test]
    fn a_failed_write_leaves_the_output_path_unconfirmed_under_every_policy() {
        // Specification 11, the EtherCAT driver and safe-state handoff confirmation: a write that
        // the bus fails concerns the output path. Under `fault` the call fails and the output path
        // is faulted; under `warn` and `ignore` the call returns and the output path is degraded,
        // so a safe-state handoff that ends so is unconfirmed although the call returned. Catches
        // a write's failure put on the input path, which leaves the output path `Ok` and a failed
        // safe state confirmed.
        for policy in ["fault", "warn", "ignore"] {
            let mut driver = discovered_mock(policy, "mock_fail_write = true");
            let written = driver.write_outputs(&[0x01]);
            let failure = "ethercat write: i/o driver error 'mock ethercat write failure'";
            match policy {
                "fault" => {
                    assert!(written.is_err(), "{policy}: the call fails");
                    assert_eq!(
                        driver.output_health(),
                        IoDriverHealth::Faulted {
                            error: failure.into()
                        },
                        "{policy}"
                    );
                }
                _ => {
                    assert_eq!(written, Ok(()), "{policy}: the scan goes on");
                    assert_eq!(
                        driver.output_health(),
                        IoDriverHealth::Degraded {
                            error: failure.into()
                        },
                        "{policy}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_slow_write_on_the_bus_warns_and_leaves_the_output_path_ok() {
        // Specification 11, the EtherCAT driver: the mock bus takes 20 ms or more for each
        // exchange (`mock_latency_ms = 20`), past `cycle_warn_ms = 5` and within `timeout_ms`, here
        // 5000 so that no stall of a loaded test machine reaches it. The write completed: the
        // output path stays `Ok` and the health carries the write's warning. Catches a write
        // timed as a read, whose warning names the read.
        let mut driver = discovered_mock_with_timeout(5000, "fault", "mock_latency_ms = 20");
        assert_eq!(driver.write_outputs(&[0x01]), Ok(()));
        assert_eq!(driver.output_health(), IoDriverHealth::Ok);
        let IoDriverHealth::Degraded { error } = driver.health() else {
            panic!("the slow write warns");
        };
        assert!(error.starts_with("ethercat write cycle "), "{error}");
    }

    #[test]
    fn a_write_past_its_timeout_on_the_bus_leaves_the_output_path_unconfirmed() {
        // Specification 11: the mock bus takes 20 ms or more for the write, past `timeout_ms = 10`,
        // so the write failed. Under `warn` the call returns and the output path is degraded with
        // the timeout, so a safe-state handoff that ends so is unconfirmed. Catches a write timed
        // as a read, which puts the timeout on the input path and confirms a failed safe state.
        let mut driver = discovered_mock_with_timeout(10, "warn", "mock_latency_ms = 20");
        assert_eq!(driver.write_outputs(&[0x01]), Ok(()));
        let IoDriverHealth::Degraded { error } = driver.output_health() else {
            panic!("the timed-out write degrades the output path");
        };
        assert!(
            error.starts_with("ethercat write: i/o driver error 'ethercat write timeout "),
            "{error}"
        );
    }

    #[test]
    fn a_read_never_ends_a_writes_warning_nor_a_write_a_reads() {
        // Specification 11, the EtherCAT driver: the next read or write of the same kind within
        // `cycle_warn_ms` ends a warning, so an exchange of the other kind leaves it. A write of
        // 7 ms warns; a read of 1 ms leaves the warning; a read of 9 ms warns too, and the write's
        // warning, the output path's, is the one reported; a write of 1 ms ends it, and the read's
        // remains. Catches one warning shared by both kinds and a warning ended by the other kind.
        let mut driver = discovered_mock("fault", "");
        let warning = |kind: &str, ms: u32| IoDriverHealth::Degraded {
            error: format!("ethercat {kind} cycle {ms}.000ms exceeded 5.000ms").into(),
        };
        let time = |driver: &mut EthercatIoDriver, exchange, ms| {
            driver
                .enforce_timing(exchange, StdDuration::from_millis(ms))
                .expect("within its timeout");
        };
        time(&mut driver, Exchange::Write, 7);
        time(&mut driver, Exchange::Read, 1);
        assert_eq!(driver.health(), warning("write", 7), "a quick read");
        time(&mut driver, Exchange::Read, 9);
        assert_eq!(driver.health(), warning("write", 7), "both warn");
        time(&mut driver, Exchange::Write, 1);
        assert_eq!(driver.health(), warning("read", 9), "a quick write");
        assert_eq!(driver.output_health(), IoDriverHealth::Ok);
    }

    #[test]
    fn the_output_paths_condition_wins_a_tie_in_the_drivers_health() {
        // Specification 11, the EtherCAT driver: the driver's health is the most severe of its
        // input path, its output path and its warnings, the output path's on a tie. With every
        // read and every write failing under `warn`, both paths are degraded and the health
        // names the write's failure. Catches the input path first in the order, and a tie that
        // the later condition wins.
        let mut driver = discovered_mock("warn", "mock_fail_read = true\nmock_fail_write = true");
        let mut inputs = [0u8; 1];
        assert_eq!(driver.read_inputs(&mut inputs), Ok(()));
        assert_eq!(driver.write_outputs(&[0x01]), Ok(()));
        assert_eq!(
            driver.health(),
            IoDriverHealth::Degraded {
                error: "ethercat write: i/o driver error 'mock ethercat write failure'".into()
            }
        );
    }

    /// What a test sees of a [`BusDouble`]: whether its exchanges fail, and how many discoveries
    /// and exchanges it served.
    #[derive(Clone, Default)]
    struct DoubleState {
        failing: std::sync::Arc<std::sync::atomic::AtomicBool>,
        discoveries: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        exchanges: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    /// A bus whose discovery finds the configured chain with `extra_input` more input bytes, and
    /// whose exchanges fail while its state says so.
    struct BusDouble {
        extra_input: usize,
        state: DoubleState,
    }

    impl BusDouble {
        fn exchange(&mut self) -> Result<(), RuntimeError> {
            use std::sync::atomic::Ordering;
            self.state.exchanges.fetch_add(1, Ordering::SeqCst);
            if self.state.failing.load(Ordering::SeqCst) {
                return Err(RuntimeError::IoDriver("bus double failure".into()));
            }
            Ok(())
        }
    }

    impl EthercatBus for BusDouble {
        fn discover(&mut self, config: &EthercatConfig) -> Result<EthercatDiscovery, RuntimeError> {
            self.state
                .discoveries
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(EthercatDiscovery {
                subdevices: Vec::new(),
                input_bytes: config.expected_input_bytes + self.extra_input,
                output_bytes: config.expected_output_bytes,
            })
        }

        fn read_inputs(&mut self, bytes: usize) -> Result<Vec<u8>, RuntimeError> {
            self.exchange().map(|()| vec![0; bytes])
        }

        fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
            self.exchange()
        }
    }

    /// The example's chain under `on_error` on a [`BusDouble`] whose chain has `extra_input`
    /// more input bytes than the configuration's, not yet discovered.
    fn driver_on_double(on_error: &str, extra_input: usize) -> (EthercatIoDriver, DoubleState) {
        let mut driver = mock_driver(250, on_error, "");
        let state = DoubleState::default();
        driver.bus = Box::new(BusDouble {
            extra_input,
            state: state.clone(),
        });
        (driver, state)
    }

    #[test]
    fn a_layout_mismatch_refuses_every_later_exchange_the_safe_states_write_among_them() {
        // Specification 11, the EtherCAT driver: a discovered process-image size mismatch is
        // always faulted, and the driver refuses every later read and write with that fault, a
        // safe state's write among them, without exchanging with the bus or discovering it again.
        // The chain on the bus has 2 input bytes where the configured EK1100, EL1008 and EL2008
        // have 1, under `on_error = "warn"`, which lets other failures pass. Catches the exchange
        // on the mismatched layout after the first refusal (G387: the fault's safe state was
        // written onto the mismatched chain), a discovery at every exchange, and a refusal that
        // `warn` lets pass.
        use std::sync::atomic::Ordering;
        let (mut driver, double) = driver_on_double("warn", 1);
        let fault = "ethercat discovered [] on adapter 'mock' (I=2B O=1B); config expects I=1B O=1B";
        let mut inputs = [0u8; 1];
        for read in 1..=2 {
            let refused = driver.read_inputs(&mut inputs).expect_err("the read is refused");
            assert_eq!(refused, RuntimeError::IoAddress(fault.into()), "read {read}");
        }
        let refused = driver
            .write_outputs(&[0x01])
            .expect_err("the safe state's write is refused");
        assert_eq!(refused, RuntimeError::IoAddress(fault.into()));
        assert_eq!(
            driver.output_health(),
            IoDriverHealth::Faulted {
                error: fault.into()
            },
            "the safe state is unconfirmed"
        );
        assert_eq!(double.discoveries.load(Ordering::SeqCst), 1, "one discovery");
        assert_eq!(double.exchanges.load(Ordering::SeqCst), 0, "no exchange");
    }

    #[test]
    fn a_failure_ends_at_the_next_exchange_of_its_kind_that_completes() {
        // Specification 11, the EtherCAT driver: under `warn` a failed read degrades the input
        // path and a failed write the output path, each until the next read or write of its kind
        // completes within `timeout_ms`, which restores its path, as a Modbus write and a sysfs
        // handoff do; an exchange of the other kind leaves it. Catches a failure that never ends
        // (G387: one failed write left every later safe state unconfirmed until the driver was
        // built again) and a path restored by the other kind's exchange.
        use std::sync::atomic::Ordering;
        let (mut driver, double) = driver_on_double("warn", 0);
        let mut inputs = [0u8; 1];
        double.failing.store(true, Ordering::SeqCst);
        assert_eq!(driver.read_inputs(&mut inputs), Ok(()));
        assert_eq!(driver.write_outputs(&[0x01]), Ok(()));
        assert!(
            matches!(driver.output_health(), IoDriverHealth::Degraded { .. }),
            "the failed write"
        );
        double.failing.store(false, Ordering::SeqCst);
        assert_eq!(driver.write_outputs(&[0x01]), Ok(()));
        assert_eq!(
            driver.output_health(),
            IoDriverHealth::Ok,
            "the completed write ends the write's failure"
        );
        assert_eq!(
            driver.health(),
            IoDriverHealth::Degraded {
                error: "ethercat read: i/o driver error 'bus double failure'".into()
            },
            "the completed write leaves the read's failure"
        );
        assert_eq!(driver.read_inputs(&mut inputs), Ok(()));
        assert_eq!(
            driver.health(),
            IoDriverHealth::Ok,
            "the completed read ends the read's failure"
        );
        assert_eq!(double.discoveries.load(Ordering::SeqCst), 1, "one discovery");
    }
}
