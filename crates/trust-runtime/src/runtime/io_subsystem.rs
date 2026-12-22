//! The I/O drivers of a computer's program (specification 44 §8.8): their health, the safe
//! outputs of a stop or a fault, and their links (specification 42): each `io.toml` driver's link
//! name, whether the program switched the link off, how long its last read and write took, and a
//! test read.

use std::sync::{Arc, Mutex};

use smol_str::SmolStr;

use crate::error::RuntimeError;
use crate::io::{IoDriver, IoDriverHealth, IoDriverStatus};

pub(super) struct IoDriverEntry {
    pub(super) name: SmolStr,
    /// The name of its link, for a driver of `io.toml` (specification 42, §2).
    pub(super) link: Option<SmolStr>,
    pub(super) driver: Box<dyn IoDriver>,
    /// The number of its settings in `io.toml` (`IoDriverConfig::settings_number`).
    pub(super) settings: Option<u64>,
    /// Switched off from the program (specification 42, §4 item 6): neither read nor written.
    pub(super) enabled: bool,
    /// How long its last read and its last write took (§4).
    pub(super) read_time: std::time::Duration,
    pub(super) write_time: std::time::Duration,
}

impl IoDriverEntry {
    /// The driver `driver` named `name`, of the link `link` for a driver of `io.toml`, switched
    /// on, before its first read and write.
    pub(super) fn new(name: SmolStr, link: Option<SmolStr>, driver: Box<dyn IoDriver>) -> Self {
        Self {
            name,
            link,
            driver,
            settings: None,
            enabled: true,
            read_time: std::time::Duration::ZERO,
            write_time: std::time::Duration::ZERO,
        }
    }

    /// What the driver reports about itself.
    pub(super) fn status(&self) -> IoDriverStatus {
        IoDriverStatus {
            name: self.name.clone(),
            health: self.driver.health(),
            idle: self.driver.is_idle(),
            settings: self.settings,
        }
    }
}

/// A linked driver as its link reports it now (specification 42, §3 item 1, §4): what the
/// `Comm.Link` blocks show and what the HMI marks the values of a link without data by (§5 item 4).
pub(crate) struct LinkIo<'a> {
    pub(crate) link: &'a SmolStr,
    pub(crate) health: IoDriverHealth,
    pub(crate) enabled: bool,
    /// Its last read and write together.
    pub(crate) response: std::time::Duration,
    /// The protocol's own state in words, when the driver gives it.
    pub(crate) detail: Option<SmolStr>,
    /// The bytes of the input image it fills (specification 42, §5 item 4).
    pub(crate) input_bytes: Vec<std::ops::Range<usize>>,
}

/// Reads the inputs of every driver into `inputs`, in their order, and times each read; a link
/// switched off from the program is not read (specification 42, §4 item 6). The first failure ends
/// the read.
pub(super) fn read_inputs(
    drivers: &mut [IoDriverEntry],
    inputs: &mut [u8],
    now: crate::value::Duration,
) -> Result<(), RuntimeError> {
    for entry in drivers.iter_mut().filter(|entry| entry.enabled) {
        let started = std::time::Instant::now();
        entry.driver.read_inputs_at(inputs, now)?;
        entry.read_time = started.elapsed();
    }
    Ok(())
}

/// Drives the outputs of every driver from `outputs`, in their order, and times each write; a link
/// switched off from the program is not written (specification 42, §4 item 6). The first failure
/// ends the write.
pub(super) fn write_outputs(
    drivers: &mut [IoDriverEntry],
    outputs: &[u8],
) -> Result<(), RuntimeError> {
    for entry in drivers.iter_mut().filter(|entry| entry.enabled) {
        let started = std::time::Instant::now();
        entry.driver.write_outputs(outputs)?;
        entry.write_time = started.elapsed();
    }
    Ok(())
}

/// Whether every driver is an in-process simulator with no physical I/O side effects, so that the
/// target is simulated while simulation is enabled (specification 35, A2.4).
pub(super) fn all_drivers_simulated(drivers: &[IoDriverEntry]) -> bool {
    drivers.iter().all(|entry| entry.driver.is_simulated())
}

/// Each linked driver as its link reports it, with the input bytes it fills while the output image
/// the drivers get is `outputs` bytes long.
pub(super) fn link_ios(
    drivers: &[IoDriverEntry],
    outputs: usize,
) -> impl Iterator<Item = LinkIo<'_>> + '_ {
    drivers.iter().filter_map(move |entry| {
        entry.link.as_ref().map(|link| LinkIo {
            link,
            health: entry.driver.health(),
            enabled: entry.enabled,
            response: entry.read_time + entry.write_time,
            detail: entry.driver.detail(),
            input_bytes: entry.driver.input_bytes_with_outputs(outputs),
        })
    })
}

/// Each driver whose link is not switched off, by its link or else its name, with the bytes of the
/// input image it declares while the output image the drivers get is `outputs` bytes long
/// (specification 42, §5 item 4), in their order.
pub(super) fn declared_inputs(
    drivers: &[IoDriverEntry],
    outputs: usize,
) -> Vec<(SmolStr, Vec<std::ops::Range<usize>>)> {
    drivers
        .iter()
        .filter(|entry| entry.enabled)
        .map(|entry| {
            let name = entry.link.clone().unwrap_or_else(|| entry.name.clone());
            (name, entry.driver.input_bytes_with_outputs(outputs))
        })
        .collect()
}

/// Switches a linked driver off or on (specification 42, §4 item 6).
pub(super) fn set_link_enabled(drivers: &mut [IoDriverEntry], link: &str, enabled: bool) {
    for entry in drivers {
        if entry.link.as_deref() == Some(link) {
            entry.enabled = enabled;
        }
    }
}

/// Tests a linked driver (specification 42, §4 item 7): one read into a spare image of `size`
/// bytes, which the process image does not take; nothing when no driver has that link.
pub(super) fn test_link(
    drivers: &mut [IoDriverEntry],
    link: &str,
    size: usize,
) -> Option<Result<std::time::Duration, String>> {
    let entry = drivers
        .iter_mut()
        .find(|entry| entry.link.as_deref() == Some(link))?;
    let mut spare = vec![0u8; size];
    let started = std::time::Instant::now();
    Some(
        entry
            .driver
            .read_inputs(&mut spare)
            .map(|()| started.elapsed())
            .map_err(|error| error.to_string()),
    )
}

/// Publishes the health of `drivers` into `sink` without waiting for a reader (spec 34 HOST-05).
/// While a reader holds the sink nothing is published; the next call that acquires it publishes the
/// health current then, so readers may see a snapshot one cycle late.
pub(super) fn publish_health(
    drivers: &[IoDriverEntry],
    sink: Option<&Arc<Mutex<Vec<IoDriverStatus>>>>,
) {
    let Some(sink) = sink else {
        return;
    };
    let Ok(mut guard) = sink.try_lock() else {
        return;
    };
    guard.clear();
    guard.extend(drivers.iter().map(IoDriverEntry::status));
}

/// Drives every driver's outputs from `outputs`, the safe output image, attempting all of them and
/// reporting the first failure. Each driver hands all of it over at once (specification 11,
/// safe-state handoff confirmation).
pub(super) fn write_safe_outputs(
    drivers: &mut [IoDriverEntry],
    outputs: &[u8],
) -> Result<(), RuntimeError> {
    write_every_driver(drivers, outputs, "safe-state output", |driver, outputs| {
        driver.write_safe_outputs(outputs)
    })
}

/// Hands every driver `outputs` by its plain write, as identify does at an edge of its blink while
/// no scan runs (specification 11, "Identify"), attempting all of them and reporting the first
/// failure: the blink is no safe state, so a CAN transmit goes out when it is due.
pub(super) fn republish_outputs(
    drivers: &mut [IoDriverEntry],
    outputs: &[u8],
) -> Result<(), RuntimeError> {
    write_every_driver(drivers, outputs, "output", |driver, outputs| {
        driver.write_outputs(outputs)
    })
}

/// Hands every driver, a switched-off link's too, `outputs` by `write`, attempting all of them,
/// and reports the first failure, named by `what` the outputs are: a failed write, or an output
/// path that is not healthy after it.
fn write_every_driver(
    drivers: &mut [IoDriverEntry],
    outputs: &[u8],
    what: &str,
    write: impl Fn(&mut dyn IoDriver, &[u8]) -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    let mut first_failure = None;
    for entry in drivers {
        let failure = match write(entry.driver.as_mut(), outputs) {
            Err(error) => Some(RuntimeError::IoDriver(
                format!("{what} write failed for driver '{}': {error}", entry.name).into(),
            )),
            Ok(()) => match entry.driver.output_health() {
                IoDriverHealth::Ok => None,
                IoDriverHealth::Degraded { error } | IoDriverHealth::Faulted { error } => {
                    Some(RuntimeError::IoDriver(
                        format!("{what} unconfirmed for driver '{}': {error}", entry.name).into(),
                    ))
                }
            },
        };
        if first_failure.is_none() {
            first_failure = failure;
        }
    }
    match first_failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Gives every driver its turn to hold `outputs`, the image the drivers got last, while the safe
/// state of a stop or a fault is in force and no scan runs (specification 11 §6.5); a failure is
/// the driver's health. A driver whose link the program switched off gets no turn, as it gets no
/// scan's write (specification 42, §4 item 6).
pub(super) fn hold_safe_outputs(drivers: &mut [IoDriverEntry], outputs: &[u8]) {
    for entry in drivers.iter_mut().filter(|entry| entry.enabled) {
        entry.driver.hold_safe_outputs(outputs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, driver: impl IoDriver + 'static) -> IoDriverEntry {
        IoDriverEntry::new(name.into(), None, Box::new(driver))
    }

    /// The safe output image of `%QX0.2 := TRUE` in a one-byte output image: bit 2 set.
    const SAFE_IMAGE: [u8; 1] = [0b0000_0100];

    #[test]
    fn io_subsystem_health_snapshot_replaces_stale_entries_in_driver_order() {
        let sink = Arc::new(Mutex::new(vec![IoDriverStatus::new(
            "Stale",
            IoDriverHealth::Faulted {
                error: "old".into(),
            },
        )]));
        let drivers = vec![
            entry(
                "First",
                FakeDriver::new(
                    IoDriverHealth::Degraded {
                        error: "warming".into(),
                    },
                    false,
                ),
            ),
            entry("Second", FakeDriver::new(IoDriverHealth::Ok, false)),
        ];

        publish_health(&drivers, Some(&sink));

        let health = sink.lock().unwrap();
        assert_eq!(health.len(), 2);
        assert_eq!(health[0].name, "First");
        assert_eq!(
            health[0].health,
            IoDriverHealth::Degraded {
                error: "warming".into()
            }
        );
        assert_eq!(health[1].name, "Second");
        assert_eq!(health[1].health, IoDriverHealth::Ok);
    }

    #[test]
    fn io_subsystem_safe_state_attempts_every_driver_and_returns_first_failure() {
        let first_writes = Arc::new(Mutex::new(Vec::new()));
        let second_writes = Arc::new(Mutex::new(Vec::new()));
        let mut drivers = vec![
            entry(
                "First",
                FakeDriver {
                    health: IoDriverHealth::Ok,
                    fail_write: true,
                    writes: first_writes.clone(),
                },
            ),
            entry(
                "Second",
                FakeDriver {
                    health: IoDriverHealth::Ok,
                    fail_write: false,
                    writes: second_writes.clone(),
                },
            ),
        ];

        let error = write_safe_outputs(&mut drivers, &SAFE_IMAGE)
            .expect_err("first driver failure must be reported");

        assert!(error.to_string().contains("driver 'First'"), "{error}");
        assert_eq!(first_writes.lock().unwrap().as_slice(), &[vec![4]]);
        assert_eq!(second_writes.lock().unwrap().as_slice(), &[vec![4]]);
    }

    #[test]
    fn safe_state_is_confirmed_by_output_path_health_when_reported_health_is_degraded() {
        let writes = Arc::new(Mutex::new(Vec::new()));
        let sink: Arc<Mutex<Vec<IoDriverStatus>>> = Arc::new(Mutex::new(Vec::new()));
        let overflow = IoDriverHealth::Degraded {
            error: "incoming queue overflow: 1 messages dropped".into(),
        };
        let mut drivers = vec![entry(
            "Mqtt",
            SplitHealthDriver {
                health: overflow.clone(),
                output_health: IoDriverHealth::Ok,
                writes: writes.clone(),
            },
        )];

        write_safe_outputs(&mut drivers, &SAFE_IMAGE)
            .expect("output-path health is Ok, so the safe state is confirmed");
        publish_health(&drivers, Some(&sink));

        assert_eq!(writes.lock().unwrap().as_slice(), &[vec![4]]);
        // Ordinary health reporting still shows the degraded driver.
        assert_eq!(sink.lock().unwrap()[0].health, overflow);
    }

    #[test]
    fn safe_state_is_unconfirmed_by_output_path_health_alone() {
        let mut drivers = vec![entry(
            "Output",
            SplitHealthDriver {
                health: IoDriverHealth::Ok,
                output_health: IoDriverHealth::Degraded {
                    error: "mqtt output handoff pending".into(),
                },
                writes: Arc::new(Mutex::new(Vec::new())),
            },
        )];

        let error = write_safe_outputs(&mut drivers, &SAFE_IMAGE)
            .expect_err("a degraded output path leaves the safe state unconfirmed");

        assert!(
            error
                .to_string()
                .contains("unconfirmed for driver 'Output'"),
            "{error}"
        );
    }

    #[test]
    fn safe_state_stays_unconfirmed_when_reported_health_is_degraded_for_another_reason() {
        let mut drivers = vec![entry(
            "Mqtt",
            FakeDriver::new(
                IoDriverHealth::Degraded {
                    error: "mqtt disconnected: broker closed".into(),
                },
                false,
            ),
        )];

        let error = write_safe_outputs(&mut drivers, &SAFE_IMAGE)
            .expect_err("a degraded connection leaves the safe state unconfirmed");

        assert!(
            error.to_string().contains("unconfirmed for driver 'Mqtt'"),
            "{error}"
        );
    }

    /// Specification 11 §6.5, the safe-state handoff confirmation and "Identify", with specification
    /// 42, §4 item 6: the safe state reaches every driver, a switched-off link's too, through its
    /// safe-state write, which hands all of it over at once; the waits' turns reach each driver
    /// whose link is on through its hold; identify's image reaches every driver through its plain
    /// write. Catches the plain write in place of the safe-state write, which leaves a CAN frame
    /// that is not due for its next period; a turn for a link the program switched off, which
    /// would start sending to a device that got nothing while the program ran; and identify's blink
    /// sent as a safe state, which would send every CAN transmit at each edge.
    #[test]
    fn the_safe_state_its_turns_and_identify_reach_the_drivers_by_their_own_calls() {
        let first = CallsDriver::default();
        let switched_off = CallsDriver::default();
        let mut drivers = vec![
            linked("can", "can:0", first.clone()),
            linked("modbus-tcp", "modbus_tcp:1", switched_off.clone()),
        ];
        set_link_enabled(&mut drivers, "modbus_tcp:1", false);

        write_safe_outputs(&mut drivers, &SAFE_IMAGE).expect("both drivers confirm");
        hold_safe_outputs(&mut drivers, &SAFE_IMAGE);
        republish_outputs(&mut drivers, &[0x80]).expect("both drivers take identify's image");

        assert_eq!(
            first.calls(),
            [("safe", vec![4]), ("hold", vec![4]), ("write", vec![0x80])]
        );
        assert_eq!(
            switched_off.calls(),
            [("safe", vec![4]), ("write", vec![0x80])]
        );
    }

    /// Specification 11, "Identify" and §6.5, through the process I/O of a compiled program:
    /// identify hands the drivers its image by their plain write, as a scan does, and the waits'
    /// turns hold the image the drivers got last, the safe image or identify's after it. The safe
    /// state `0x00` goes out by the safe-state write and a turn holds it; identify's `0x80` then
    /// goes out by the plain write, and the next turn holds `0x80`. Catches identify's image sent
    /// as a safe state, which would send every CAN transmit at each edge of the blink, and turns
    /// that hold the safe image over identify's.
    #[test]
    fn the_process_io_hands_identify_by_the_plain_write_and_the_turns_hold_it() {
        use trust_runtime_services::runner::ProcessIo as _;

        let driver = CallsDriver::default();
        let mut io = super::super::compiled::HostIo::default();
        io.add_driver("calls", Box::new(driver.clone()));

        io.write_safe_outputs(&[0x00])
            .expect("the safe state is confirmed");
        io.hold_safe_outputs();
        io.republish_outputs(&[0x80], None);
        io.hold_safe_outputs();

        assert_eq!(
            driver.calls(),
            [
                ("safe", vec![0x00]),
                ("hold", vec![0x00]),
                ("write", vec![0x80]),
                ("hold", vec![0x80])
            ]
        );
    }

    /// Specification 42, §4 item 6: a link switched off from the program is neither read nor
    /// written, while the other drivers still are; switched on again, it is read and written again.
    /// Catches a switch that stops every driver, or one that stops the reads but not the writes.
    #[test]
    fn a_link_switched_off_is_neither_read_nor_written() {
        let field = CountingDriver::default();
        let other = CountingDriver::default();
        let mut drivers = vec![
            linked("modbus-tcp", "modbus_tcp:0", field.clone()),
            linked("simulated", "simulated:1", other.clone()),
        ];
        let mut inputs = [0u8; 2];
        set_link_enabled(&mut drivers, "modbus_tcp:0", false);
        read_inputs(&mut drivers, &mut inputs, crate::value::Duration::ZERO).unwrap();
        write_outputs(&mut drivers, &[0]).unwrap();
        assert_eq!(field.counts(), (0, 0), "the switched-off driver rests");
        assert_eq!(
            other.counts(),
            (1, 1),
            "the other driver is read and written"
        );
        let facts: Vec<(SmolStr, bool)> = link_ios(&drivers, 1)
            .map(|io| (io.link.clone(), io.enabled))
            .collect();
        assert_eq!(
            facts,
            [
                (SmolStr::new("modbus_tcp:0"), false),
                (SmolStr::new("simulated:1"), true)
            ]
        );
        set_link_enabled(&mut drivers, "modbus_tcp:0", true);
        read_inputs(&mut drivers, &mut inputs, crate::value::Duration::ZERO).unwrap();
        write_outputs(&mut drivers, &[0]).unwrap();
        assert_eq!(field.counts(), (1, 1), "switched on again");
    }

    /// Specification 42, §4 item 7: a test reads its link's driver once, into a spare image of the
    /// size it is given, which the process image does not take, and gives the driver's error when
    /// the read fails; a link that no driver has gives nothing. Catches a test that reads into the
    /// process image, reads another link's driver, writes, or hides the error.
    #[test]
    fn a_test_reads_its_driver_once_into_a_spare_image() {
        let field = CountingDriver::default();
        let refusing = CountingDriver {
            refuse: Some("no answer from 10.0.0.5"),
            ..CountingDriver::default()
        };
        let mut drivers = vec![
            linked("modbus-tcp", "modbus_tcp:0", field.clone()),
            linked("mqtt", "mqtt:1", refusing.clone()),
        ];
        assert!(matches!(
            test_link(&mut drivers, "modbus_tcp:0", 4),
            Some(Ok(_))
        ));
        assert_eq!(field.counts(), (1, 0), "one read and no write");
        assert_eq!(field.state.lock().unwrap().read_len, 4, "a spare image");
        assert_eq!(refusing.counts(), (0, 0), "another link's driver rests");
        match test_link(&mut drivers, "mqtt:1", 4) {
            Some(Err(error)) => assert!(error.contains("no answer from 10.0.0.5"), "{error}"),
            other => panic!("the driver's error: {other:?}"),
        }
        assert!(test_link(&mut drivers, "mqtt:7", 4).is_none());
    }

    /// Specification 35, A2.4: the I/O is simulated when all attached I/O is, which no driver at
    /// all satisfies too; one physical driver among simulated ones makes it physical. Catches a
    /// rule that reads only the first driver.
    #[test]
    fn the_io_is_simulated_only_when_every_driver_is() {
        let simulated = || CountingDriver {
            simulated: true,
            ..CountingDriver::default()
        };
        assert!(all_drivers_simulated(&[]));
        let mut drivers = vec![
            entry("simulated", simulated()),
            entry("loopback", simulated()),
        ];
        assert!(all_drivers_simulated(&drivers));
        drivers.push(entry("modbus-tcp", CountingDriver::default()));
        assert!(!all_drivers_simulated(&drivers));
    }

    fn linked(name: &str, link: &str, driver: impl IoDriver + 'static) -> IoDriverEntry {
        IoDriverEntry::new(name.into(), Some(link.into()), Box::new(driver))
    }

    #[test]
    fn a_loopback_declares_the_input_bytes_its_copy_of_the_outputs_reaches() {
        // Specification 42, §5 item 4, and specification 11 §6.5: the loopback driver copies the
        // output image the drivers get over the input image, from byte 0 as far as both reach.
        // Composed before a driver whose configuration fills input byte 1 of a 2-byte image,
        // with a 1-byte output image it fills byte 0 alone: each link reports its own byte, the
        // two share none, and nothing overlaps. With a 2-byte output image its copy reaches byte
        // 1, and the overlap names that byte. Catches a loopback that declares the whole input
        // image, which warns of, and marks stale, a byte it never writes.
        let drivers = vec![
            linked(
                "loopback",
                "loopback:0",
                crate::io::LoopbackIoDriver::default(),
            ),
            linked("mqtt", "mqtt:1", DeclaringDriver(only(1..2))),
        ];
        let links: Vec<(SmolStr, Vec<std::ops::Range<usize>>)> = link_ios(&drivers, 1)
            .map(|io| (io.link.clone(), io.input_bytes))
            .collect();
        assert_eq!(
            links,
            [
                (SmolStr::new("loopback:0"), only(0..1)),
                (SmolStr::new("mqtt:1"), only(1..2))
            ],
            "each link reports the bytes it fills"
        );
        assert_eq!(
            crate::io::input_overlaps(&declared_inputs(&drivers, 1), 2),
            Vec::new(),
            "the 1-byte copy stops before byte 1"
        );
        assert_eq!(
            crate::io::input_overlaps(&declared_inputs(&drivers, 2), 2),
            vec![crate::io::InputOverlap {
                earlier: "loopback:0".into(),
                later: "mqtt:1".into(),
                bytes: 1..2,
            }],
            "the 2-byte copy reaches byte 1"
        );
    }

    /// The one range `range`, as a driver declares it.
    fn only(range: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
        std::iter::once(range).collect()
    }

    /// A driver whose configuration fills the input bytes it holds.
    struct DeclaringDriver(Vec<std::ops::Range<usize>>);

    impl IoDriver for DeclaringDriver {
        fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn input_bytes(&self) -> Vec<std::ops::Range<usize>> {
            self.0.clone()
        }
    }

    /// What a [`CountingDriver`] was asked.
    #[derive(Default)]
    struct Counted {
        reads: usize,
        writes: usize,
        /// The length of the image of the last read.
        read_len: usize,
    }

    /// A driver that counts its reads and writes, fills the image it reads, and refuses its reads
    /// with `refuse`.
    #[derive(Clone, Default)]
    struct CountingDriver {
        state: Arc<Mutex<Counted>>,
        refuse: Option<&'static str>,
        simulated: bool,
    }

    impl CountingDriver {
        fn counts(&self) -> (usize, usize) {
            let state = self.state.lock().unwrap();
            (state.reads, state.writes)
        }
    }

    impl IoDriver for CountingDriver {
        fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
            let mut state = self.state.lock().unwrap();
            state.reads += 1;
            state.read_len = inputs.len();
            if let Some(error) = self.refuse {
                return Err(RuntimeError::IoDriver(error.into()));
            }
            inputs.fill(0xFF);
            Ok(())
        }

        fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
            self.state.lock().unwrap().writes += 1;
            Ok(())
        }

        fn is_simulated(&self) -> bool {
            self.simulated
        }
    }

    /// Each output call by its kind, `write`, `safe` or `hold`, with the image it was handed.
    type Calls = Arc<Mutex<Vec<(&'static str, Vec<u8>)>>>;

    /// A driver that records each output call.
    #[derive(Clone, Default)]
    struct CallsDriver(Calls);

    impl CallsDriver {
        fn calls(&self) -> Vec<(&'static str, Vec<u8>)> {
            self.0.lock().unwrap().clone()
        }

        fn record(&self, kind: &'static str, outputs: &[u8]) {
            self.0.lock().unwrap().push((kind, outputs.to_vec()));
        }
    }

    impl IoDriver for CallsDriver {
        fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
            self.record("write", outputs);
            Ok(())
        }

        fn write_safe_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
            self.record("safe", outputs);
            Ok(())
        }

        fn hold_safe_outputs(&mut self, outputs: &[u8]) {
            self.record("hold", outputs);
        }
    }

    /// Reports ordinary and output-path health separately, as an MQTT driver does after overflow.
    struct SplitHealthDriver {
        health: IoDriverHealth,
        output_health: IoDriverHealth,
        writes: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl IoDriver for SplitHealthDriver {
        fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
            self.writes.lock().unwrap().push(outputs.to_vec());
            Ok(())
        }

        fn health(&self) -> IoDriverHealth {
            self.health.clone()
        }

        fn output_health(&self) -> IoDriverHealth {
            self.output_health.clone()
        }
    }

    struct FakeDriver {
        health: IoDriverHealth,
        fail_write: bool,
        writes: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl FakeDriver {
        fn new(health: IoDriverHealth, fail_write: bool) -> Self {
            Self {
                health,
                fail_write,
                writes: Arc::new(Mutex::new(Vec::new())),
            }
        }
    }

    impl IoDriver for FakeDriver {
        fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
            self.writes.lock().unwrap().push(outputs.to_vec());
            if self.fail_write {
                Err(RuntimeError::IoDriver("write failed".into()))
            } else {
                Ok(())
            }
        }

        fn health(&self) -> IoDriverHealth {
            self.health.clone()
        }
    }
}
