//! What the broker gets for the mapped outputs of a program that stops (specification 11 §6.6 and
//! §6.7.1; specification 32 §5): the safe state's values for the outputs that it names, and for every
//! other output the value that the driver took last, after a failed cycle, a stepped scan and an online
//! change too. The broker stand-in is the evidence, and each expected value is worked out by hand from
//! the specification. The tests build programs, so they need the toolchain of specification 44 §4.6 at
//! `TRUST_TOOLCHAIN`.

use std::thread;
use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_runtime_services::cycle_step::StepRequest;

use super::at;
use super::broker::{Broker, PATIENCE};
use super::program_tags::{driver, mapped, mapping, program, Plc};
use crate::config::IoConfig;
use crate::error::RuntimeError;
use crate::io::{IoAddress, IoDriver, IoSafeState};
use crate::retain::full_disk::FullDisk;
use crate::runtime::RestartMode;
use crate::value::{Duration as PlcTime, Value};

const ALARM: &str = include_str!("../../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../../libraries/comm/src/comm.st");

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

/// A driver that refuses the third outputs that it gets and takes all others.
struct RefusesTheThird {
    taken: u8,
}

impl IoDriver for RefusesTheThird {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        Ok(())
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        self.taken += 1;
        if self.taken == 3 {
            return Err(RuntimeError::IoTransport("the third outputs".into()));
        }
        Ok(())
    }
}

/// Specification 11 §6.6 and 32 §5: the outputs that a safe state does not name keep the values of the
/// last completed cycle, all of the same one, also when a driver fails while it takes the outputs of the
/// next. `Valve`, at `%QW1`, and `Gate`, without an address, are the number of the cycle. The driver after
/// the broker's refuses the third cycle's outputs, which the broker's has taken already: the safe state
/// publishes 2 for both beside the lamp that it turns off. Catches a failed handoff that counts for the
/// variables without an address, which gives `Gate` 3 beside the 2 of `Valve`.
#[test]
fn a_safe_state_after_a_failed_handoff_keeps_the_outputs_of_one_cycle() {
    let broker = Broker::start();
    let mut plc = Plc::start_with(
        &program(
            "",
            "Lamp AT %QX0.0 : BOOL := TRUE; Valve AT %QW1 : INT; Gate : INT;",
            "Gate := Gate + 1; Valve := Gate;",
        ),
        &[(&broker, &lamp_valve_and_gate())],
        lamp_off(),
    );
    plc.harness
        .runtime_mut()
        .add_io_driver("refusing", Box::new(RefusesTheThird { taken: 0 }));
    assert_eq!(plc.scan(), Ok(()));
    assert_eq!(plc.scan(), Ok(()));
    let refused = RuntimeError::IoTransport("the third outputs".into());
    assert_eq!(plc.scan(), Err(refused));
    plc.stop();
    drop(plc);
    broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
    let second = b"2".to_vec();
    assert_eq!(
        given_with_the_safe_state(&broker),
        [(second.clone(), second)]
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

/// Specification 32 §5 with 11 §6.7.1: a variable to which an online change gives another representation
/// goes out with the value that the change gave it, also at a stop before the changed program's first
/// cycle. The driver holds -2 for `Speed` and 7 for `Level`, both an INT. The change makes `Speed` a UINT,
/// which does not hold -2 and so starts at its initial value 40000, and `Level` a DINT, which goes on with
/// 7. Catches the bytes that the driver holds read as a number of the new type, 65534 for -2, and a changed
/// variable that goes out as 0.
#[test]
fn a_stop_right_after_a_changed_type_publishes_what_the_change_gave_the_variable() {
    let broker = Broker::start();
    let mut plc = Plc::start_with(
        &program("", "Speed : INT := -2; Level : INT := 7;", ";"),
        &[(
            &broker,
            &mapped(
                "fault",
                &[
                    mapping("Speed", "line/speed", "write"),
                    mapping("Level", "line/level", "write"),
                ],
            ),
        )],
        lamp_off(),
    );
    plc.scan_quietly();
    broker.wait_for("the outputs", |record| record.publishes.len() >= 2);
    plc.harness
        .reload_source(&program(
            "",
            "Speed : UINT := 40000; Level : DINT := 100000;",
            ";",
        ))
        .expect("the change fits the mappings");
    plc.stop();
    drop(plc);
    broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
    for (topic, first, last) in [("line/speed", "-2", "40000"), ("line/level", "7", "7")] {
        let published = broker.record(|record| record.published(topic));
        assert_eq!(published.first(), Some(&first.as_bytes().to_vec()));
        assert_eq!(published.last(), Some(&last.as_bytes().to_vec()));
    }
}

/// Specification 11 §6.7.1 and §6.8.1 with 32 §5: a stepped scan drives no output, and an online change
/// after it hands none over either. `Valve`, without an address, and `Gate` at `%QX0.1` are FALSE while
/// the program runs. After a stop a stepped scan sets both TRUE; the change then takes the address of
/// `Gate` away, and a stop before the changed program's first cycle turns the lamp off alone. The broker
/// gets `false` for both at each stop. Catches the outputs that a stepped scan left in the process image
/// or in the mappings' storage taken for what the driver holds.
#[test]
fn a_stop_after_a_stepped_scan_and_a_change_keeps_what_the_driver_took_last() {
    let variables = "Lamp AT %QX0.0 : BOOL; Open : BOOL; Valve : BOOL;";
    let body = "Lamp := TRUE; Valve := Open; Gate := Open;";
    let broker = Broker::start();
    let mut plc = Plc::start_with(
        &program("", &format!("{variables} Gate AT %QX0.1 : BOOL;"), body),
        &[(&broker, &lamp_valve_and_gate())],
        lamp_off(),
    );
    plc.scan_quietly();
    plc.stop();
    let step = StepRequest {
        time: PlcTime::from_millis(10),
        restart: Some(RestartMode::Cold),
        inputs: vec![(SmolStr::new("P1.Open"), Value::Bool(true))],
        direct_inputs: Vec::new(),
        watch: vec![SmolStr::new("P1.Valve"), SmolStr::new("P1.Gate")],
        watch_direct: Vec::new(),
        run: None,
        io: false,
    };
    let outcome = plc
        .harness
        .runtime_mut()
        .step(&step, PlcTime::ZERO)
        .expect("the step runs");
    assert_eq!(outcome.error, None);
    assert_eq!(
        outcome.values,
        [
            (SmolStr::new("P1.Valve"), Value::Bool(true)),
            (SmolStr::new("P1.Gate"), Value::Bool(true)),
        ]
    );
    plc.harness
        .reload_source(&program(
            "",
            &format!("{variables} Gate : BOOL; Lamps AT %QB3 : BYTE;"),
            body,
        ))
        .expect("the change fits the mappings");
    plc.stop();
    // The drop returns once the worker sent what it holds, and DISCONNECT (specification 32 §8).
    drop(plc);
    broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
    let closed = (b"false".to_vec(), b"false".to_vec());
    let given = given_with_the_safe_state(&broker);
    assert!(given.len() >= 2, "both stops published: {given:?}");
    assert!(given.iter().all(|given| *given == closed), "{given:?}");
}

/// Specification 32 §5 and 11 §6.6: a safe state that names an output that the program does not declare,
/// as the project template's `%QX0.0 = FALSE` beside a program without outputs, leaves the mapped values
/// as they are. `Speed` is 101 throughout, also after two online changes: the first leaves the program
/// without outputs, the second gives it the three bytes of `Lamps` and `More`. So every scan, the stop
/// after it and the stop right after each change publish `101`. The raw topic of a second driver carries
/// the program's own outputs and the safe state's byte, all 0. Catches the safe state's byte put in front
/// of the tag's two, `65 00`: the driver read `00 65` in their place and published 25856; the FALSE
/// written into the tag's own lowest bit, 100; and the tag's first byte, 101, given to the other driver
/// in the place of the safe state's.
#[test]
fn a_safe_state_of_an_output_the_program_does_not_have_moves_no_mapped_value() {
    let speed = "Speed : INT := 101;";
    let (broker, raw) = (Broker::start(), Broker::start());
    let mappings = mapped("fault", &[mapping("Speed", "line/speed", "write")]);
    let topics = "topic_in = \"raw/in\"\ntopic_out = \"raw/out\"";
    let io = IoConfig {
        drivers: vec![
            driver("mqtt", &at(&broker, &mappings)),
            driver("mqtt", &at(&raw, topics)),
        ],
        safe_state: lamp_off(),
    };
    let mut plc = Plc::start_io(&program("", speed, ";"), &io);
    raw.wait_for("the subscription", |record| {
        record.subscriptions == ["raw/in"]
    });
    assert_eq!(plc.scan(), Ok(()));
    plc.stop();
    for declared in ["Count : INT;", "Lamps AT %QB0 : BYTE; More AT %QW1 : WORD;"] {
        plc.harness
            .reload_source(&program("", &format!("{speed} {declared}"), ";"))
            .expect("the change fits the mapping");
        plc.stop();
        assert_eq!(plc.scan(), Ok(()));
        plc.stop();
    }
    drop(plc);
    for ended in [&broker, &raw] {
        ended.wait_for("DISCONNECT", |record| record.disconnects == 1);
    }
    let published = broker.record(|record| record.published("line/speed"));
    assert!(published.len() >= 3, "the stops published: {published:?}");
    assert!(
        published.iter().all(|value| value == b"101"),
        "{published:?}"
    );
    let own = raw.record(|record| record.published("raw/out"));
    assert!(own.contains(&vec![0]), "the safe state's byte: {own:?}");
    assert!(own.iter().flatten().all(|byte| *byte == 0), "{own:?}");
}

/// Specification 42 §4 item 6 with 32 §5: a stop gives a driver whose link the program switched off the
/// outputs that it took last with the safe values over them, also after an online change that moved the
/// mappings' storage. The program switches the link off after the tenth of 20 scans, and from the
/// fifteenth on `Valve` is FALSE and `Gate` TRUE in place of TRUE and FALSE. The stop turns the lamp off
/// alone, so the broker gets `true` for the valve and `false` for the gate beside it, without a change and
/// after one. Catches checklist G888: the stop that opened the gate and closed the valve, neither of which
/// the program had told the switched-off driver.
#[test]
fn a_stop_gives_a_switched_off_driver_what_it_took_last() {
    let source = |more: &str| {
        let variables =
            "Lamp AT %QX0.0 : BOOL; Valve, Gate : BOOL; Scans : INT; Field : Comm.Link;";
        let body = "Scans := Scans + 1; Lamp := TRUE;
            Valve := Scans < 15; Gate := Scans >= 15;
            Field(Name := 'mqtt:0', Enable := Scans < 10);";
        let main = program("", &format!("{variables} {more}"), body);
        format!("{ALARM}\n{COMM}\n{main}")
    };
    for changed in [false, true] {
        let broker = Broker::start();
        let mut plc = Plc::start_with(
            &source(""),
            &[(&broker, &lamp_valve_and_gate())],
            lamp_off(),
        );
        plc.scan_quietly();
        assert_eq!(plc.get("Gate"), Value::Bool(true));
        if changed {
            plc.harness
                .reload_source(&source("Lamps AT %QB3 : BYTE;"))
                .expect("the change fits the mappings");
        }
        plc.stop();
        // The drop returns once the worker sent what it holds, and DISCONNECT (specification 32 §8).
        drop(plc);
        broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
        let taken = (b"true".to_vec(), b"false".to_vec());
        assert_eq!(given_with_the_safe_state(&broker), [taken], "{changed}");
    }
}

/// Specification 42 §4 item 6 with 32 §5: each driver keeps its own last outputs, also where two publish
/// the same variables. The program switches the link of the second driver off after the tenth of 20
/// scans, and from the fifteenth on `Valve` is FALSE and `Gate` TRUE in place of TRUE and FALSE. Two
/// online changes follow, each of which moves the mappings' storage, and then a stop, which turns the
/// lamp off alone: the first broker gets `false` and `true` beside it, the second `true` and `false`.
/// Catches the first driver's value taken for both from the second change on, since both name the same
/// variable: the second broker's gate opened at the stop.
#[test]
fn a_stop_gives_each_of_two_drivers_of_a_variable_what_it_took_last() {
    let source = |more: &str| {
        let variables =
            "Lamp AT %QX0.0 : BOOL; Valve, Gate : BOOL; Scans : INT; Field : Comm.Link;";
        let body = "Scans := Scans + 1; Lamp := TRUE;
            Valve := Scans < 15; Gate := Scans >= 15;
            Field(Name := 'mqtt:1', Enable := Scans < 10);";
        let main = program("", &format!("{variables} {more}"), body);
        format!("{ALARM}\n{COMM}\n{main}")
    };
    let brokers = [Broker::start(), Broker::start()];
    let mappings = lamp_valve_and_gate();
    let mut plc = Plc::start_with(
        &source(""),
        &[(&brokers[0], &mappings), (&brokers[1], &mappings)],
        lamp_off(),
    );
    plc.scan_quietly();
    for more in ["Lamps AT %QB3 : BYTE;", "Lamps AT %QB5 : BYTE;"] {
        plc.harness
            .reload_source(&source(more))
            .expect("the change fits the mappings");
    }
    plc.stop();
    // The drop returns once the workers sent what they hold, and DISCONNECT (specification 32 §8).
    drop(plc);
    let (on, off) = (b"true".to_vec(), b"false".to_vec());
    for (broker, taken) in brokers.iter().zip([(off.clone(), on.clone()), (on, off)]) {
        broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
        assert_eq!(given_with_the_safe_state(broker), [taken]);
    }
}

/// Specification 42 §4 item 6 with 32 §5: a driver whose link is off keeps what it took last for a
/// variable that an online change declares anew. It took 0, -2, 1 and `Idle`, which is 3, and from the
/// fifteenth scan on the program has 1500, 7, 2 and `Run`. The change makes `Speed` a DINT, which holds the
/// 0, and `Level` a UINT, which holds 7 but not -2 and so gives 0; it puts `Gate` at `%QW1`, where the output
/// image has the 9 of `Other`, and gives `Idle` the number 5 and `Run` the 3 that was `Idle`'s. The stop
/// publishes `0`, `0`, `1` and `5`. Catches what the program set while the link was off, `1500`, `7` and `3`,
/// and another output's bytes, `9`, given to the device by a stop after a change.
#[test]
fn a_stop_after_a_change_of_types_gives_a_switched_off_driver_what_it_took_last() {
    let source = |mode: &str, variables: &str| {
        let more = "Lamp AT %QX0.0 : BOOL; State : Mode; Scans : INT; Field : Comm.Link;";
        let body = "Scans := Scans + 1; Lamp := TRUE;
            IF Scans < 15 THEN Level := -2; Gate := 1; State := Mode#Idle;
            ELSE Speed := 1500; Level := 7; Gate := 2; State := Mode#Run; END_IF;
            Field(Name := 'mqtt:0', Enable := Scans < 10);";
        // The changed program has no -2 for its UINT; it runs no cycle before the stop.
        let body = if variables.contains("UINT") {
            body.replace("-2", "2")
        } else {
            body.to_string()
        };
        let types = format!("TYPE Mode : ({mode}); END_TYPE");
        let main = program(&types, &format!("{variables} {more}"), &body);
        format!("{ALARM}\n{COMM}\n{main}")
    };
    let broker = Broker::start();
    let topics = [
        ("Speed", "line/speed"),
        ("Level", "line/level"),
        ("Gate", "line/gate"),
        ("State", "line/state"),
    ];
    let mappings = topics.map(|(name, topic)| mapping(name, topic, "write"));
    let mut plc = Plc::start_with(
        &source(
            "Idle := 3, Run := 4",
            "Speed : INT; Level : INT; Gate : INT; Other AT %QW1 : INT := 9;",
        ),
        &[(&broker, &mapped("fault", &mappings))],
        lamp_off(),
    );
    plc.scan_quietly();
    assert_eq!(plc.get("Speed"), Value::Int(1500));
    plc.harness
        .reload_source(&source(
            "Run := 3, Idle := 5",
            "Speed : DINT; Level : UINT; Gate AT %QW1 : INT;",
        ))
        .expect("the change fits the mappings");
    assert_eq!(plc.get("Level"), Value::UInt(7));
    plc.stop();
    // The drop returns once the worker sent what it holds, and DISCONNECT (specification 32 §8).
    drop(plc);
    broker.wait_for("DISCONNECT", |record| record.disconnects == 1);
    for ((name, topic), last) in topics.iter().zip(["0", "0", "1", "5"]) {
        let published = broker.record(|record| record.published(topic));
        assert_eq!(published.last(), Some(&last.as_bytes().to_vec()), "{name}");
    }
}
