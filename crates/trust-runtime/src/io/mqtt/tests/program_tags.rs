//! The tag mappings of a running program (specification 32 §5 and §6), with the broker stand-in as
//! the evidence of what a driver publishes: the value that a variable has before the first message,
//! the values that it accepts, an online change (specification 11 §6.7.1), two drivers beside each
//! other, and what a cycle trace keeps of a message (specification 48 RU-59). Each expected value is
//! worked out by hand from the specification. The tests build programs, so they need the toolchain
//! of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::trace::{encode, ChangeKind, ChangeSource, Trace};

use super::broker::{Broker, PATIENCE};
use super::{at, table};
use crate::config::{IoConfig, IoDriverConfig};
use crate::error::RuntimeError;
use crate::harness::TestHarness;
use crate::io::{IoAddress, IoDriverHealth, IoDriverStatus, IoSafeState};
use crate::retain::RetainStore;
use crate::runtime::{ended_trace, record_cycles, RetainSnapshot};
use crate::value::{Duration as PlcTime, Value};

/// Runs `Main` as `P1`, every 10 ms.
const CONFIG: &str = "
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// How many scans show that nothing comes: far more than a driver needs to give a value.
const QUIET_SCANS: usize = 20;

/// The program `Main` with the declarations `variables` and the statements `body`, after the types
/// `types`.
fn program(types: &str, variables: &str, body: &str) -> String {
    format!("{types}\nPROGRAM Main\nVAR\n{variables}\nEND_VAR\n{body}\nEND_PROGRAM\n{CONFIG}")
}

/// A program whose `mqtt` drivers exchange its variables with broker stand-ins.
struct Plc {
    harness: TestHarness,
    health: Arc<Mutex<Vec<IoDriverStatus>>>,
}

impl Plc {
    /// [`Self::start_with`] without a safe state.
    fn start(source: &str, drivers: &[(&Broker, &str)]) -> Self {
        Self::start_with(source, drivers, IoSafeState::default())
    }

    /// `source` with one `mqtt` driver for each of `drivers`, its broker and the keys of its
    /// parameters after `broker`, and the safe state `safe_state`. Each driver's session runs, and
    /// its topics are subscribed to.
    fn start_with(source: &str, drivers: &[(&Broker, &str)], safe_state: IoSafeState) -> Self {
        let mut harness = TestHarness::from_source(source).expect("the program builds");
        let health = Arc::new(Mutex::new(Vec::new()));
        let io = IoConfig {
            drivers: drivers
                .iter()
                .map(|(broker, rest)| IoDriverConfig {
                    name: "mqtt".into(),
                    enabled: true,
                    params: table(&at(broker, rest)),
                })
                .collect(),
            safe_state,
        };
        let runtime = harness.runtime_mut();
        runtime.set_io_health_sink(Some(Arc::clone(&health)));
        runtime.add_io_config(&io).expect("the drivers start");
        for (broker, rest) in drivers {
            let reads = rest.matches("\"read\"").count();
            broker.wait_for("the session with its subscriptions", |record| {
                record.connects.len() == 1 && record.subscriptions.len() == reads
            });
        }
        Self { harness, health }
    }

    /// One scan, 10 ms after the last, and its error.
    fn scan(&mut self) -> Result<(), RuntimeError> {
        self.harness.advance_time(PlcTime::from_millis(10));
        match self.harness.cycle().errors.into_iter().next() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// [`QUIET_SCANS`] scans, a millisecond apart, none of which faults.
    fn scan_quietly(&mut self) {
        for _ in 0..QUIET_SCANS {
            assert_eq!(self.scan(), Ok(()));
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Scans, a millisecond apart and without a fault, until `done` holds, at most [`PATIENCE`].
    fn scan_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            assert_eq!(self.scan(), Ok(()), "while waiting for {what}");
            if done(self) {
                return;
            }
            assert!(Instant::now() < deadline, "no {what} within {PATIENCE:?}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// The value of the variable `name` of the program instance `P1`.
    fn get(&self, name: &str) -> Value {
        self.harness
            .try_get_output(&format!("P1.{name}"))
            .unwrap_or_else(|error| panic!("P1.{name}: {error:?}"))
    }

    /// The number of the enumeration value that `name` holds.
    fn number(&self, name: &str) -> i64 {
        match self.get(name) {
            Value::Enum(value) => value.numeric_value(),
            other => panic!("P1.{name} holds {other:?}, no enumeration value"),
        }
    }

    /// The health of the only driver, as the last scan published it.
    fn health(&self) -> IoDriverHealth {
        self.health.lock().expect("the health")[0].health.clone()
    }

    /// A stop's safe state, which the running sessions confirm.
    fn stop(&mut self) {
        self.harness
            .runtime_mut()
            .apply_io_safe_state()
            .expect("the running sessions confirm the safe state");
    }

    /// The refusal of the online change to `source`.
    fn refused_change(&mut self, source: &str) -> String {
        self.harness
            .reload_source(source)
            .expect_err("the change is refused")
            .to_string()
    }
}

/// The mapping of the variable `name` of `P1` to `topic`, in `direction`.
fn mapping(name: &str, topic: &str, direction: &str) -> String {
    format!("  {{ tag = \"P1.{name}\", topic = \"{topic}\", direction = \"{direction}\" }},\n")
}

/// Parameters with `mappings` and the failure policy `on_error`.
fn mapped(on_error: &str, mappings: &[String]) -> String {
    format!(
        "on_error = \"{on_error}\"\nmappings = [\n{}]\n",
        mappings.concat()
    )
}

/// An enumeration without a member of the number 0.
const MODE: &str = "TYPE Mode : (Idle := 3, Run := 4); END_TYPE";

/// Specification 32 §5: until the first message of its topic a mapped variable keeps its own value.
/// `Speed` starts at 100, `Level`, an `INT (5..20)`, at 7 and `State`, whose enumeration has no
/// number 0, at `Run` = 4. With the session running and no message, every scan runs and they hold
/// 100, 7 and 4. `Count` counts each scan by itself, so that what the program writes into a mapped
/// variable stays too. A message for `Speed` alone, 250, then fills `Speed` and leaves the others.
/// Catches checklist G901: the variable set to the input image's 0 at the first scan, which gives a
/// speed of 0 and faults the PLC on the two types that have no 0, although no message ever came.
#[test]
fn a_mapped_variable_keeps_its_own_value_until_the_first_message() {
    let source = program(
        MODE,
        "Speed : INT := 100; Level : INT (5..20) := 7; State : Mode := Mode#Run; Count : INT;",
        "Count := Count + 1;",
    );
    let broker = Broker::start();
    let mut plc = Plc::start(
        &source,
        &[(
            &broker,
            &mapped(
                "fault",
                &[
                    mapping("Speed", "line/speed", "read"),
                    mapping("Level", "line/level", "read"),
                    mapping("State", "line/state", "read"),
                    mapping("Count", "line/count", "read"),
                ],
            ),
        )],
    );
    plc.scan_quietly();
    let scans = i16::try_from(QUIET_SCANS).expect("the scans");
    assert_eq!(plc.get("Speed"), Value::Int(100));
    assert_eq!(plc.get("Level"), Value::Int(7));
    assert_eq!(plc.number("State"), 4);
    assert_eq!(plc.get("Count"), Value::Int(scans));

    broker.deliver(&[("line/speed", b"250")]);
    plc.scan_until("the speed", |plc| plc.get("Speed") == Value::Int(250));
    assert_eq!(plc.get("Level"), Value::Int(7));
    assert_eq!(plc.number("State"), 4);
}

/// Specification 32 §8: an input keeps the value of its last accepted message until a new message
/// replaces it, so every scan starts with it, whatever the program wrote into the variable before.
/// `Seen` takes what a scan starts with, and the program then adds 5 to `Level`, which without a
/// message counts 5, 10, 15 and so never holds 11 or 43. After the message 11, `Seen` is 11 and
/// `Level` ends at 16 in every scan, and after the message 43 they are 43 and 48. Catches a variable
/// that its message fills once: 16, 21, 26 at the starts of the next scans.
#[test]
fn a_message_holds_its_variable_against_what_the_program_writes() {
    let source = program(
        "",
        "Level : INT; Seen : INT;",
        "Seen := Level; Level := Level + 5;",
    );
    let broker = Broker::start();
    let mut plc = Plc::start(
        &source,
        &[(
            &broker,
            &mapped("fault", &[mapping("Level", "line/level", "read")]),
        )],
    );
    for (message, value) in [(b"11", 11), (b"43", 43)] {
        broker.deliver(&[("line/level", message)]);
        plc.scan_until("the message", |plc| {
            plc.get("Seen") == Value::Int(value) && plc.get("Level") == Value::Int(value + 5)
        });
        for _ in 0..QUIET_SCANS {
            assert_eq!(plc.scan(), Ok(()));
            assert_eq!(plc.get("Seen"), Value::Int(value));
            assert_eq!(plc.get("Level"), Value::Int(value + 5));
        }
    }
}

/// Specification 32 §5: one variable may take a topic's messages and go out on another, as a setpoint
/// that the PLC reports back; each scan publishes what the program holds at its end. The program limits
/// `Setpoint` to 50, so its own 7 goes out as `7`, the message 20 as `20` and the message 55 as `50`.
/// Catches a published value that never leaves 0 because the variable has a place among the inputs
/// already, and the message sent back as it came, `55`.
#[test]
fn a_variable_that_is_read_and_written_goes_out_as_the_program_holds_it() {
    let source = program(
        "",
        "Setpoint : INT := 7;",
        "IF Setpoint > 50 THEN Setpoint := 50; END_IF;",
    );
    let broker = Broker::start();
    let mut plc = Plc::start(
        &source,
        &[(
            &broker,
            &mapped(
                "fault",
                &[
                    mapping("Setpoint", "line/setpoint/set", "read"),
                    mapping("Setpoint", "line/setpoint", "write"),
                ],
            ),
        )],
    );
    plc.scan_quietly();
    for (message, value, given) in [(b"20", 20, b"20"), (b"55", 50, b"50")] {
        broker.deliver(&[("line/setpoint/set", message)]);
        plc.scan_until("the message", |plc| {
            plc.get("Setpoint") == Value::Int(value)
        });
        broker.wait_for("the value", |record| {
            record.published("line/setpoint").last() == Some(&given.to_vec())
        });
    }
    let mut published = broker.record(|record| record.published("line/setpoint"));
    published.dedup();
    assert_eq!(published, [&b"7"[..], b"20", b"50"]);
}

/// Specification 32 §6 and §8: a number that the mapping's variable cannot hold does not convert, so
/// under `warn` the PLC runs on, the variable keeps the value last accepted and the driver's health
/// says why, with the topic. `Level` is an `INT (5..20)`: 12 is accepted, 4 is not, 20, the upper
/// bound, is. `State` accepts 3 and 4 alone, so 5 leaves it at `Run`. Catches checklist G885: the
/// 4 written into the subrange, which stopped the PLC in spite of `on_error = "warn"`.
#[test]
fn a_number_outside_the_variables_type_is_a_failed_conversion_and_no_fault_of_the_program() {
    let source = program(
        MODE,
        "Level : INT (5..20) := 7; State : Mode := Mode#Run;",
        "",
    );
    let broker = Broker::start();
    let mut plc = Plc::start(
        &source,
        &[(
            &broker,
            &mapped(
                "warn",
                &[
                    mapping("Level", "line/level", "read"),
                    mapping("State", "line/state", "read"),
                ],
            ),
        )],
    );
    broker.deliver(&[("line/level", b"12")]);
    plc.scan_until("the level", |plc| plc.get("Level") == Value::Int(12));

    let reason = |plc: &Plc| match plc.health() {
        IoDriverHealth::Ok => String::new(),
        IoDriverHealth::Degraded { error } | IoDriverHealth::Faulted { error } => error.to_string(),
    };
    broker.deliver(&[("line/level", b"4")]);
    plc.scan_until("the refusal of 4", |plc| {
        reason(plc).contains("mqtt value 4 is outside the variable's range 5..20")
    });
    assert!(
        reason(&plc).contains("line/level"),
        "the reason names the topic: {}",
        reason(&plc)
    );
    assert_eq!(plc.get("Level"), Value::Int(12));

    broker.deliver(&[("line/level", b"20")]);
    plc.scan_until("the upper bound", |plc| plc.get("Level") == Value::Int(20));
    broker.deliver(&[("line/state", b"5")]);
    plc.scan_until("the refusal of 5", |plc| {
        reason(plc).contains("mqtt value 5 is no value of the enumeration")
    });
    assert_eq!(plc.number("State"), 4);
    assert_eq!(plc.get("Level"), Value::Int(20));
}

/// Specification 11 §6.7.1: an online change whose program lacks a variable that a mapping names, or
/// gives it a type that MQTT does not carry, is refused with the start's words, and the running
/// program goes on with its exchange: it takes 250 and publishes twice that, 500. The same for a
/// variable that the driver publishes. Catches checklist G902: the change accepted, the next scan
/// stopped by `undefined variable 'P1.Speed'`, and a runtime that does not start again with the
/// changed program.
#[test]
fn an_online_change_without_a_mapped_variable_is_refused_and_the_program_goes_on() {
    let body = "Twice := Speed * 2;";
    let source = program("", "Speed : INT := 100; Twice : INT;", body);
    let broker = Broker::start();
    let mut plc = Plc::start(
        &source,
        &[(
            &broker,
            &mapped(
                "fault",
                &[
                    mapping("Speed", "line/speed", "read"),
                    mapping("Twice", "line/twice", "write"),
                ],
            ),
        )],
    );
    plc.scan_quietly();

    let refusals = [
        (
            program("", "Pace : INT := 100; Twice : INT;", "Twice := Pace * 2;"),
            "io.params.mappings[0].tag: 'P1.Speed' names no variable of a program instance",
        ),
        (
            program(
                "",
                "Speed : INT := 100; Double : INT;",
                "Double := Speed * 2;",
            ),
            "io.params.mappings[1].tag: 'P1.Twice' names no variable of a program instance",
        ),
    ];
    for (changed, reason) in refusals {
        let refusal = plc.refused_change(&changed);
        assert!(
            refusal.contains(&format!(
                "the changed program does not fit the runtime's links: {reason}"
            )),
            "{refusal}"
        );
    }
    // A message cannot fill a constant; one that is published may be a constant.
    let constant = plc.refused_change(&program(
        "",
        "Twice : INT; END_VAR VAR CONSTANT Speed : INT := 100;",
        "Twice := Speed * 2;",
    ));
    assert!(
        constant.contains(
            "the changed program does not fit the runtime's links: \
             io.params.mappings[0].tag: 'P1.Speed' is a constant, which a link cannot fill"
        ),
        "{constant}"
    );
    let retyped = plc.refused_change(&program(
        "",
        "Speed : STRING := '100'; Twice : INT;",
        "Twice := 2;",
    ));
    assert!(
        retyped.contains("the changed program does not fit the runtime's links: ")
            && retyped
                .contains("io.params.mappings[0].tag 'P1.Speed' is not a supported MQTT scalar"),
        "{retyped}"
    );

    broker.deliver(&[("line/speed", b"250")]);
    plc.scan_until("the speed", |plc| plc.get("Twice") == Value::Int(500));
    broker.wait_for("twice the speed", |record| {
        record.published("line/twice").contains(&b"500".to_vec())
    });
}

/// Specification 32 §5: with the commit of an online change the session goes on with the changed
/// program's points. `Speed` becomes a `DINT`, and the changed program notes it in `Seen` before it
/// sets it to 9 in each scan, so that `Seen` shows what the mapping gave. The 250 accepted for the
/// `INT` counts no more, since the point's data type changed, so `Seen` settles at the program's own
/// 9. Then 70000, which an `INT` does not hold, arrives, and the 100000 of `Total`, a `DINT` now, is
/// published whole. Catches the points of the old program kept until a restart, which refuse 70000
/// and publish the low half of the total, -31072, and the old type's 250 given again and again.
#[test]
fn an_online_change_of_a_mapped_variables_type_goes_on_with_the_new_type() {
    let broker = Broker::start();
    let mappings = [
        mapping("Speed", "line/speed", "read"),
        mapping("Total", "line/total", "write"),
    ];
    let mut plc = Plc::start(
        &program("", "Speed : INT := 100; Total : INT := 5;", ""),
        &[(&broker, &mapped("warn", &mappings))],
    );
    broker.deliver(&[("line/speed", b"250")]);
    plc.scan_until("the speed", |plc| plc.get("Speed") == Value::Int(250));

    plc.harness
        .reload_source(&program(
            "",
            "Speed : DINT; Total : DINT; Seen : DINT;",
            "Seen := Speed; Speed := 9; Total := 100000;",
        ))
        .expect("the change fits the mappings");
    plc.scan_quietly();
    assert_eq!(plc.get("Seen"), Value::DInt(9));
    broker.deliver(&[("line/speed", b"70000")]);
    plc.scan_until("the new speed", |plc| {
        plc.get("Seen") == Value::DInt(70_000)
    });
    broker.wait_for("the whole total", |record| {
        record.published("line/total").last() == Some(&b"100000".to_vec())
    });
    assert_eq!(
        broker.record(|record| (record.accepted, record.subscriptions.len())),
        (1, 1),
        "the session and its subscription go on"
    );
}

/// Specification 32 §5 and §6: after an online change a mapping accepts what its variable can hold in
/// the changed program. `Mode` gains `Purge` = 9 and `Level` the bounds 5..40: 9 and 33, refused
/// before the change, arrive after it. `Speed`, whose type stays, still has its last accepted
/// message, 250, after the change, as a variable of a link has. Catches the accepted values of the
/// old program kept, and a last value lost by a change that did not touch it.
#[test]
fn an_online_change_gives_a_mapping_the_values_of_the_changed_type() {
    let variables = |level: &str| {
        format!("Level : {level} := 7; State : Mode := Mode#Run; Speed : INT := 100;")
    };
    let broker = Broker::start();
    let mut plc = Plc::start(
        &program(MODE, &variables("INT (5..20)"), ""),
        &[(
            &broker,
            &mapped(
                "warn",
                &[
                    mapping("Level", "line/level", "read"),
                    mapping("State", "line/state", "read"),
                    mapping("Speed", "line/speed", "read"),
                ],
            ),
        )],
    );
    broker.deliver(&[("line/speed", b"250")]);
    plc.scan_until("the speed", |plc| plc.get("Speed") == Value::Int(250));
    broker.deliver(&[("line/state", b"9")]);
    plc.scan_until("the refusal of 9", |plc| {
        matches!(plc.health(), IoDriverHealth::Degraded { error }
            if error.contains("mqtt value 9 is no value of the enumeration"))
    });
    assert_eq!(plc.number("State"), 4);

    let changed = program(
        "TYPE Mode : (Idle := 3, Run := 4, Purge := 9); END_TYPE",
        &variables("INT (5..40)"),
        "",
    );
    plc.harness
        .reload_source(&changed)
        .expect("the change fits the mappings");
    plc.scan_quietly();
    assert_eq!(plc.get("Speed"), Value::Int(250));
    broker.deliver(&[("line/state", b"9"), ("line/level", b"33")]);
    plc.scan_until("the new values", |plc| {
        plc.number("State") == 9 && plc.get("Level") == Value::Int(33)
    });
}

/// Specification 32 §5: the tags lie past the process image of the program that runs. The changed
/// program declares an input byte at `%IB1` and an output byte at `%QB1`, so that its image is two
/// bytes longer in each direction, where the tags lay before. The change is taken, `Speed` takes
/// its messages and `Twice` is published, while `Panel` holds the 0 that no driver filled and the
/// 90 of `Lamps` reaches no topic. Catches the refusal of such a change ("the changed program's
/// process image has another size"), and tags left where the changed program's own image now lies.
#[test]
fn an_online_change_of_the_process_images_size_moves_the_tags() {
    let broker = Broker::start();
    let mut plc = Plc::start(
        &program(
            "",
            "Speed : INT := 100; Twice : INT;",
            "Twice := Speed * 2;",
        ),
        &[(
            &broker,
            &mapped(
                "fault",
                &[
                    mapping("Speed", "line/speed", "read"),
                    mapping("Twice", "line/twice", "write"),
                ],
            ),
        )],
    );
    plc.scan_quietly();
    plc.harness
        .reload_source(&program(
            "",
            "Speed : INT := 100; Twice : INT; Panel AT %IB1 : BYTE; Lamps AT %QB1 : BYTE;",
            "Twice := Speed * 2; Lamps := 90;",
        ))
        .expect("a changed program may have a larger process image");
    broker.deliver(&[("line/speed", b"2570")]);
    plc.scan_until("the speed", |plc| plc.get("Speed") == Value::Int(2570));
    assert_eq!(plc.get("Panel"), Value::Byte(0));
    assert_eq!(plc.get("Lamps"), Value::Byte(90));
    broker.wait_for("twice the speed", |record| {
        record.published("line/twice").last() == Some(&b"5140".to_vec())
    });
    let published = broker.record(|record| record.published("line/twice"));
    assert!(
        published
            .iter()
            .all(|value| value == b"200" || value == b"5140"),
        "only twice the speed was published: {published:?}"
    );
}

/// The mappings of the tests of a stop: the lamp first, so that every handoff publishes it before the
/// valve and the gate.
fn lamp_valve_and_gate() -> String {
    mapped(
        "fault",
        &[
            mapping("Lamp", "line/lamp", "write"),
            mapping("Valve", "line/valve", "write"),
            mapping("Gate", "line/gate", "write"),
        ],
    )
}

/// A safe state that names the lamp's output alone, `%QX0.0`, FALSE.
fn lamp_off() -> IoSafeState {
    IoSafeState {
        outputs: vec![(
            IoAddress::parse("%QX0.0").expect("an address"),
            Value::Bool(false),
        )],
    }
}

/// What `broker` was given for the valve and the gate with each lamp that is off: a program that
/// keeps the lamp on publishes `false` for it with a safe state alone.
fn given_with_the_safe_state(broker: &Broker) -> Vec<(Vec<u8>, Vec<u8>)> {
    broker.record(|record| {
        let given: Vec<_> = record
            .publishes
            .iter()
            .map(|publish| (publish.topic.as_str(), publish.payload.clone()))
            .collect();
        given
            .chunks(3)
            .filter(|handoff| handoff[0] == ("line/lamp", b"false".to_vec()))
            .map(|handoff| {
                assert_eq!((handoff[1].0, handoff[2].0), ("line/valve", "line/gate"));
                (handoff[1].1.clone(), handoff[2].1.clone())
            })
            .collect()
    })
}

/// Specification 11 §6.6 and 32 §5: a cycle that fails hands no output over, and the safe state keeps
/// what the driver took last for the outputs that it does not name. `Valve`, without an address, and
/// `Gate` at `%QX0.1` are FALSE in every good cycle. The fifth sets both TRUE and then divides by
/// zero; the safe state turns the lamp off alone, so the broker gets `false` for both beside it. An
/// online change then starts the program again, which keeps the variables' TRUE; `Gate` has no
/// address any more, and `Lamps` makes the output image longer. A stop before the first cycle of the
/// changed program gives `false` for both again. Catches a valve that a failed cycle opens: the
/// value of the failed cycle published by the safe state, and by the one after the change.
#[test]
fn no_safe_state_publishes_what_a_failed_cycle_wrote() {
    let lamp = "Lamp AT %QX0.0 : BOOL := TRUE; Valve : BOOL; Count : INT; Zero : INT;";
    let broker = Broker::start();
    let mut plc = Plc::start_with(
        &program(
            "",
            &format!("{lamp} Gate AT %QX0.1 : BOOL;"),
            "Count := Count + 1; Lamp := TRUE;
             IF Count = 5 THEN Valve := TRUE; Gate := TRUE; Count := Count / Zero; END_IF;",
        ),
        &[(&broker, &lamp_valve_and_gate())],
        lamp_off(),
    );
    for _ in 0..4 {
        assert_eq!(plc.scan(), Ok(()));
    }
    assert!(plc.scan().is_err(), "the fifth cycle divides by zero");
    plc.stop();
    broker.wait_for("the safe state", |record| {
        record.published("line/lamp").contains(&b"false".to_vec())
    });
    plc.harness
        .reload_source(&program(
            "",
            &format!("{lamp} Gate : BOOL; Lamps AT %QB3 : BYTE;"),
            "Lamp := TRUE;",
        ))
        .expect("the change fits the mappings");
    assert_eq!(plc.get("Valve"), Value::Bool(true));
    assert_eq!(plc.get("Gate"), Value::Bool(true));
    plc.stop();
    // The drop returns once the worker sent what it holds, and DISCONNECT (specification 32 §8).
    drop(plc);
    broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
    let closed = (b"false".to_vec(), b"false".to_vec());
    let given = given_with_the_safe_state(&broker);
    assert!(given.len() >= 2, "both stops published: {given:?}");
    assert!(given.iter().all(|given| *given == closed), "{given:?}");
}

/// A retain store on a full disk.
#[derive(Debug)]
struct FullDisk;

impl RetainStore for FullDisk {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        Ok(RetainSnapshot::default())
    }

    fn store(&self, _snapshot: &RetainSnapshot) -> Result<(), RuntimeError> {
        Err(RuntimeError::RetainStore("the disk is full".into()))
    }
}

/// Specification 11 §6.6 and 32 §5 for a cycle that fails after its program has run: a save of the
/// retained values failed, and the next cycle ends with that error before any output is driven. `Level`
/// counts the cycles, so the cycle that failed has its last number. The broker is given that number by
/// nobody: the safe state publishes the one before it beside the lamp that it turns off. Catches the
/// failed cycle's outputs published by the safe state.
#[test]
fn no_safe_state_publishes_the_outputs_of_a_cycle_that_a_failed_save_ended() {
    let broker = Broker::start();
    let mut plc = Plc::start_with(
        &program(
            "",
            "Lamp AT %QX0.0 : BOOL; Level : INT; END_VAR VAR RETAIN Kept : INT;",
            "Lamp := TRUE; Level := Level + 1; Kept := Level;",
        ),
        &[(
            &broker,
            &mapped(
                "fault",
                &[
                    mapping("Lamp", "line/lamp", "write"),
                    mapping("Level", "line/level", "write"),
                ],
            ),
        )],
        lamp_off(),
    );
    plc.harness
        .runtime_mut()
        .set_retain_store(Some(Box::new(FullDisk)), Some(PlcTime::from_millis(10)))
        .expect("the store is taken");
    let deadline = Instant::now() + PATIENCE;
    let error = loop {
        if let Err(error) = plc.scan() {
            break error;
        }
        assert!(Instant::now() < deadline, "no save failed");
        thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(error, RuntimeError::RetainStore("the disk is full".into()));
    let Value::Int(failed) = plc.get("Level") else {
        panic!("Level is an INT");
    };
    assert!(failed > 1, "a cycle ran before the save failed");
    plc.stop();
    // The drop returns once the worker sent what it holds, and DISCONNECT (specification 32 §8).
    drop(plc);
    broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
    let (lamps, levels) = broker.record(|record| {
        (
            record.published("line/lamp"),
            record.published("line/level"),
        )
    });
    assert_eq!(lamps.last(), Some(&b"false".to_vec()), "{lamps:?}");
    assert_eq!(
        levels.last(),
        Some(&(failed - 1).to_string().into_bytes()),
        "{levels:?}"
    );
    assert!(
        !levels.contains(&failed.to_string().into_bytes()),
        "{levels:?}"
    );
}

/// Specification 11 §6.7.1 and 32 §5: a stop right after an online change, before the changed
/// program's first cycle, keeps an output that the safe state does not name at the value that the
/// driver took last. `Valve` and `Gate` are TRUE before and after the change, and the safe state turns
/// the lamp off alone: the broker gets `true` for both beside it. Catches the tags' bytes started at 0
/// by the change, which published `false` and so closed the valve that nothing had told to close.
#[test]
fn a_stop_right_after_an_online_change_keeps_what_the_driver_took_last() {
    let variables = "Lamp AT %QX0.0 : BOOL; Valve : BOOL := TRUE; Gate : BOOL := TRUE;";
    let broker = Broker::start();
    let mut plc = Plc::start_with(
        &program("", variables, "Lamp := TRUE;"),
        &[(&broker, &lamp_valve_and_gate())],
        lamp_off(),
    );
    plc.scan_quietly();
    broker.wait_for("the outputs", |record| record.publishes.len() >= 3);
    plc.harness
        .reload_source(&program(
            "",
            &format!("{variables} Lamps AT %QB3 : BYTE;"),
            "Lamp := TRUE;",
        ))
        .expect("the change fits the mappings");
    plc.stop();
    drop(plc);
    broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
    let open = (b"true".to_vec(), b"true".to_vec());
    assert_eq!(given_with_the_safe_state(&broker), [open]);
}

/// Specification 32 §5 with 44 §5.6: a variable at a hierarchical address has a place of its own, so
/// its mapping fills that and no byte of the image. The message `true` for `Sensor` at `%IX1.2.3` sets
/// `Sensor`, and `Other` at `%IX1.3`, bit 3 of byte 1, stays FALSE. Catches the address taken for its
/// first and last number, which switched the other input and left the sensor's.
#[test]
fn a_mapping_of_a_hierarchical_address_fills_no_other_input() {
    let broker = Broker::start();
    let mut plc = Plc::start(
        &program(
            "",
            "Sensor AT %IX1.2.3 : BOOL; Other AT %IX1.3 : BOOL; Seen : BOOL;",
            "Seen := Sensor;",
        ),
        &[(
            &broker,
            &mapped("fault", &[mapping("Sensor", "line/sensor", "read")]),
        )],
    );
    broker.deliver(&[("line/sensor", b"true")]);
    plc.scan_until("the sensor", |plc| plc.get("Seen") == Value::Bool(true));
    assert_eq!(plc.get("Other"), Value::Bool(false));
}

/// Specification 32 §5: when the changed program's variable accepts the last message no more, it goes on
/// with the value that the change gave it, also at an input address. `State` at `%IW0` is `Run` = 1 by a
/// message. The changed program declares `Run` = 2 and no 1: the change keeps the value's name
/// (specification 44 §12.3), so `State` is `Run` = 2 in every cycle until the next message, 0, which
/// makes it `Idle`. `Other` at `%IW2`, which nothing fills, stays 0. Catches the message's 1 left in the
/// input bytes, which stopped the PLC at the first cycle after the change.
#[test]
fn a_direct_input_goes_on_with_the_changes_value_when_its_message_counts_no_more() {
    let source = |run: i32| {
        program(
            &format!("TYPE Mode : (Idle := 0, Run := {run}); END_TYPE"),
            "State AT %IW0 : Mode; Other AT %IW2 : INT;",
            "",
        )
    };
    let broker = Broker::start();
    let mut plc = Plc::start(
        &source(1),
        &[(
            &broker,
            &mapped("fault", &[mapping("State", "line/state", "read")]),
        )],
    );
    broker.deliver(&[("line/state", b"1")]);
    plc.scan_until("the state", |plc| plc.number("State") == 1);
    plc.harness
        .reload_source(&source(2))
        .expect("the change fits the mapping");
    plc.scan_quietly();
    assert_eq!(plc.number("State"), 2);
    assert_eq!(plc.get("Other"), Value::Int(0));
    broker.deliver(&[("line/state", b"0")]);
    plc.scan_until("the next message", |plc| plc.number("State") == 0);
}

/// Specification 32 §5: of two drivers whose mappings fill one variable the later one in `io.toml` gives
/// the value as soon as it has a message, and within a driver the newest message counts. `Speed` is
/// filled by `line/a` and `line/b` of the first broker and by `line/c` of the second. 11 from `a`, then 22
/// from `b`, then 33 from `a` arrive in turn; then 44 from `c`, which stays in every cycle, also when the
/// first broker gives 55, and after an online change. The runtime names the two drivers and the
/// variable's two bytes, 0 and 1 of an image without any other, as those that both fill. Catches a
/// variable that alternates between the values of both brokers from cycle to cycle.
#[test]
fn a_variable_that_two_drivers_fill_never_alternates() {
    let variables = "Speed : INT := 7;";
    let (first, second) = (Broker::start(), Broker::start());
    let mut plc = Plc::start(
        &program("", variables, ""),
        &[
            (
                &first,
                &mapped(
                    "fault",
                    &[
                        mapping("Speed", "line/a", "read"),
                        mapping("Speed", "line/b", "read"),
                    ],
                ),
            ),
            (
                &second,
                &mapped("fault", &[mapping("Speed", "line/c", "read")]),
            ),
        ],
    );
    let overlaps = plc.harness.runtime_mut().io_input_overlaps();
    assert_eq!(overlaps.len(), 1, "{overlaps:?}");
    assert_eq!(overlaps[0].bytes, 0..2);

    plc.scan_quietly();
    assert_eq!(plc.get("Speed"), Value::Int(7));
    let steady = |plc: &mut Plc, speed: i16| {
        plc.scan_until("the speed", |plc| plc.get("Speed") == Value::Int(speed));
        for _ in 0..QUIET_SCANS {
            assert_eq!(plc.scan(), Ok(()));
            assert_eq!(plc.get("Speed"), Value::Int(speed));
        }
    };
    for (topic, speed) in [("line/a", 11), ("line/b", 22), ("line/a", 33)] {
        first.deliver(&[(topic, speed.to_string().as_bytes())]);
        steady(&mut plc, speed);
    }
    second.deliver(&[("line/c", b"44")]);
    steady(&mut plc, 44);
    first.deliver(&[("line/b", b"55")]);
    steady(&mut plc, 44);
    plc.harness
        .reload_source(&program("", &format!("Before : LREAL; {variables}"), ""))
        .expect("the change fits both drivers");
    steady(&mut plc, 44);
}

/// Specification 32 §5: the process-image storage of the tags does not overlap, also between the
/// drivers of two brokers. `First` and `FirstOut` belong to the first broker, `Second` and
/// `SecondOut` to the second. 11 from the first and 22 from the second broker arrive each in its own
/// variable, and each broker gets its own output alone, 33 and 44. The same after an online change
/// that adds a variable in between. Catches checklist G905: every driver's tags began at the same
/// byte, so 22 stood in both variables and both brokers were given the values of the last driver.
#[test]
fn two_drivers_tags_never_share_their_bytes() {
    let variables = "First : INT; Second : INT; FirstOut : INT := 33; SecondOut : INT := 44;";
    let (one, two) = (Broker::start(), Broker::start());
    let driver = |read: &str, write: &str| {
        mapped(
            "fault",
            &[
                mapping(read, "line/in", "read"),
                mapping(write, "line/out", "write"),
            ],
        )
    };
    let mut plc = Plc::start(
        &program("", variables, ""),
        &[
            (&one, &driver("First", "FirstOut")),
            (&two, &driver("Second", "SecondOut")),
        ],
    );
    for (first, second) in [(11, 22), (55, 66)] {
        one.deliver(&[("line/in", first.to_string().as_bytes())]);
        two.deliver(&[("line/in", second.to_string().as_bytes())]);
        plc.scan_until("both values", |plc| {
            plc.get("First") == Value::Int(first) && plc.get("Second") == Value::Int(second)
        });
        plc.scan_quietly();
        assert_eq!(plc.get("First"), Value::Int(first));
        assert_eq!(plc.get("Second"), Value::Int(second));
        plc.harness
            .reload_source(&program("", &format!("Between : LREAL; {variables}"), ""))
            .expect("the change fits both drivers");
    }
    for (broker, own) in [(&one, b"33"), (&two, b"44")] {
        broker.wait_for("its output", |record| !record.publishes.is_empty());
        let published = broker.record(|record| record.published("line/out"));
        assert!(
            published.iter().all(|value| value == own),
            "{published:?} beside {own:?}"
        );
    }
}

/// The program of the recordings: it shows the mapped `Speed` at an output, by which a replay is
/// compared.
fn shown() -> String {
    program(
        "",
        "Speed : INT := 100; Shown AT %QW0 : INT;",
        "Shown := Speed;",
    )
}

/// A recording of 40 scans of [`shown`] in which the message 250 arrives.
fn recorded(broker: &Broker) -> Trace {
    let mut plc = Plc::start(
        &shown(),
        &[(
            broker,
            &mapped("fault", &[mapping("Speed", "line/speed", "read")]),
        )],
    );
    plc.scan_quietly();
    let traces = record_cycles(plc.harness.runtime_mut(), 40);
    for scan in 0..40 {
        if scan == 5 {
            broker.deliver(&[("line/speed", b"250")]);
        }
        assert_eq!(plc.scan(), Ok(()));
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(plc.get("Shown"), Value::Int(250), "the message arrived");
    ended_trace(&traces)
}

/// Specification 48 RU-59: a trace keeps what a link writes into the program. The message 250 fills
/// `P1.Speed` in one cycle: one change from a link, of an `INT` whose two bytes are 250 and 0. The
/// driver gives the program the same value in every later scan, which changes nothing and is not
/// kept. A replay, which has no broker, gives the output 250 from that cycle on, in every cycle.
/// Catches checklist G886: no trace of the message, so that the replay goes on with 100, or a change
/// in every cycle.
#[test]
fn a_trace_holds_the_value_that_a_message_gave_a_mapped_variable() {
    let trace = recorded(&Broker::start());
    let changes: Vec<_> = trace
        .cycles
        .iter()
        .flat_map(|cycle| cycle.changes.iter().cloned())
        .collect();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].source, ChangeSource::Link);
    assert_eq!(
        changes[0].kind,
        ChangeKind::VariableWrite {
            path: "P1.Speed".into(),
            type_name: "INT".into(),
            value: vec![250, 0],
        }
    );
    let report = TestHarness::from_source(&shown())
        .expect("the program builds")
        .runtime_mut()
        .replay_trace(&encode(&trace))
        .expect("a replay");
    assert!(report.matched(), "{report:?}");
}
