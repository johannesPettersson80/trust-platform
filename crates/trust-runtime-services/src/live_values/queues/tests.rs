//! The Live Values queue contract, with literal addresses, names and values (specification 11,
//! "Live Values" and "request queue full"; specification 34 §4.3.1).
//!
//! Every expected value here is worked out from the specification, not from the queue: a bounded
//! queue of 1,024 entries, an upsert that keeps the first position, an arrival-ordered drain, and
//! a forced snapshot that copies both force lists.

use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::memory::{FrameId, Generation, InstanceId};
use trust_runtime_core::trace::ChangeSource;
use trust_runtime_core::value::Value;

use super::{
    ForceChange, ForcedVarTarget, LiveValueQueues, PendingVarTarget, FORCE_CHANGES_CAPACITY,
    REQUEST_QUEUE_CAPACITY,
};

fn empty_queues() -> LiveValueQueues {
    LiveValueQueues::new()
}

fn address(text: &str) -> IoAddress {
    IoAddress::parse(text).expect("test address")
}

#[test]
fn a_second_write_to_the_same_target_replaces_the_first_in_place() {
    let mut queues = empty_queues();
    queues
        .try_upsert_var_write(PendingVarTarget::Global("Speed".into()), Value::LInt(10))
        .expect("the first write fits the empty queue");
    queues
        .try_upsert_var_write(PendingVarTarget::Retain("Count".into()), Value::LInt(20))
        .expect("a second target fits");
    queues
        .try_upsert_var_write(PendingVarTarget::Global("Speed".into()), Value::LInt(30))
        .expect("replacing a queued target is never refused");

    let writes = queues.drain_var_writes();
    assert_eq!(writes.len(), 2, "a replace must not add an entry");
    assert!(
        matches!(&writes[0].target, PendingVarTarget::Global(name) if name == "Speed"),
        "the first target keeps the first position"
    );
    assert_eq!(writes[0].value, Value::LInt(30));
    assert!(matches!(&writes[1].target, PendingVarTarget::Retain(name) if name == "Count"));
    assert_eq!(writes[1].value, Value::LInt(20));
}

#[test]
fn drain_returns_writes_in_arrival_order_and_empties_the_queue() {
    let mut queues = empty_queues();
    queues
        .try_enqueue_io_write(address("%QW0"), Value::LInt(1))
        .expect("the first write fits");
    queues
        .try_enqueue_io_write(address("%QW2"), Value::LInt(2))
        .expect("the second write fits");
    queues
        .try_enqueue_io_write(address("%QW0"), Value::LInt(3))
        .expect("a repeated address is a separate write");

    let writes = queues.drain_io_writes();
    assert_eq!(
        writes,
        vec![
            (address("%QW0"), Value::LInt(1)),
            (address("%QW2"), Value::LInt(2)),
            (address("%QW0"), Value::LInt(3)),
        ],
        "one-shot I/O writes keep arrival order and duplicates"
    );
    assert_eq!(
        queues.drain_io_writes(),
        Vec::<(IoAddress, Value)>::new(),
        "the drain empties the queue"
    );
}

#[test]
fn the_1025th_distinct_write_is_refused_with_request_queue_full() {
    let mut queues = empty_queues();
    for index in 0..REQUEST_QUEUE_CAPACITY {
        queues
            .try_upsert_var_write(
                PendingVarTarget::Global(format!("v{index}").into()),
                Value::LInt(1),
            )
            .expect("a write within the bound fits");
    }

    let refused =
        queues.try_upsert_var_write(PendingVarTarget::Global("v1024".into()), Value::LInt(1));
    let error = refused.expect_err("the 1,025th distinct target must be refused");
    assert_eq!(format!("{error}"), "request queue full");

    queues
        .try_upsert_var_write(PendingVarTarget::Global("v0".into()), Value::LInt(2))
        .expect("replacing a queued target is never refused");

    let writes = queues.drain_var_writes();
    assert_eq!(
        writes.len(),
        REQUEST_QUEUE_CAPACITY,
        "the refused write must not be queued"
    );
    assert_eq!(
        writes[0].value,
        Value::LInt(2),
        "the re-write replaces v0 in place"
    );
    assert!(
        writes.iter().all(
            |write| !matches!(&write.target, PendingVarTarget::Global(name) if name == "v1024")
        ),
        "v1024 must not be queued"
    );
}

#[test]
fn a_force_replaces_an_earlier_force_and_release_removes_it() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("Speed".into()), Value::LInt(1))
        .expect("the first force fits");
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("Count".into()), Value::LInt(2))
        .expect("a second target fits");
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("Speed".into()), Value::LInt(3))
        .expect("re-forcing a forced target is never refused");

    let forced = queues.forced_snapshot();
    assert_eq!(forced.vars.len(), 2, "a re-force must not add an entry");
    assert!(
        matches!(&forced.vars[0].target, ForcedVarTarget::Global(name) if name == "Speed"),
        "the first target keeps the first position"
    );
    assert_eq!(forced.vars[0].value, Value::LInt(3));
    assert!(matches!(&forced.vars[1].target, ForcedVarTarget::Global(name) if name == "Count"));

    queues.clear_forced_vars(
        |target| matches!(target, ForcedVarTarget::Global(name) if name == "Speed"),
    );

    let after_release = queues.forced_snapshot();
    assert_eq!(
        after_release.vars.len(),
        1,
        "the release removes exactly the named target"
    );
    assert!(
        matches!(&after_release.vars[0].target, ForcedVarTarget::Global(name) if name == "Count")
    );
    assert_eq!(after_release.vars[0].value, Value::LInt(2));
}

#[test]
fn withdraw_removes_only_the_matching_write() {
    let mut queues = empty_queues();
    queues
        .try_enqueue_io_write(address("%QW0"), Value::LInt(1))
        .expect("the first write fits");
    queues
        .try_enqueue_io_write(address("%QW2"), Value::LInt(2))
        .expect("the second write fits");
    queues
        .try_enqueue_io_write(address("%QW0"), Value::LInt(3))
        .expect("a repeated address is a separate write");

    queues.withdraw_io_write(&address("%QW0"), &Value::LInt(1));
    queues.withdraw_io_write(&address("%QW0"), &Value::LInt(99));

    let writes = queues.drain_io_writes();
    assert_eq!(
        writes,
        vec![
            (address("%QW2"), Value::LInt(2)),
            (address("%QW0"), Value::LInt(3)),
        ],
        "only the %QW0 write carrying value 1 is withdrawn"
    );
}

#[test]
fn an_io_writes_source_stays_at_its_index_through_a_withdrawal_and_a_drain() {
    // Specification 48 Appendix C, C.6: a cycle trace records each one-shot write with its
    // source, which the queue keeps at the write's index. %QW0 comes from the control link, %QW2
    // and %QW4 from Control Studio; withdrawing %QW2 removes its source too, and a drain or a clear
    // leaves none behind. Catches a source that slides onto the next write, and one left over.
    let mut queues = empty_queues();
    queues
        .try_enqueue_io_write(address("%QW0"), Value::LInt(1))
        .expect("the first write fits");
    queues
        .try_enqueue_io_write_from(address("%QW2"), Value::LInt(2), ChangeSource::ControlStudio)
        .expect("the second write fits");
    queues
        .try_enqueue_io_write_from(address("%QW4"), Value::LInt(3), ChangeSource::ControlStudio)
        .expect("the third write fits");
    queues.withdraw_io_write(&address("%QW2"), &Value::LInt(2));
    assert_eq!(
        queues.io_write_sources,
        vec![ChangeSource::ControlLink, ChangeSource::ControlStudio]
    );
    assert_eq!(queues.drain_io_writes().len(), 2);
    assert_eq!(queues.io_write_sources, vec![]);

    queues
        .try_enqueue_io_write_from(address("%QW0"), Value::LInt(4), ChangeSource::ControlStudio)
        .expect("the queue is empty again");
    queues.clear();
    assert_eq!(queues.io_write_sources, vec![]);
}

#[test]
fn the_forced_snapshot_lists_every_force() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("Speed".into()), Value::LInt(1))
        .expect("the global force fits");
    queues
        .try_upsert_forced_var(ForcedVarTarget::Retain("Count".into()), Value::LInt(2))
        .expect("the retained force fits");
    queues
        .try_upsert_forced_io(address("%QW0"), Value::LInt(3))
        .expect("the I/O force fits");

    let forced = queues.forced_snapshot();
    assert_eq!(forced.vars.len(), 2);
    assert!(matches!(&forced.vars[0].target, ForcedVarTarget::Global(name) if name == "Speed"));
    assert!(matches!(&forced.vars[1].target, ForcedVarTarget::Retain(name) if name == "Count"));
    assert_eq!(forced.io, vec![(address("%QW0"), Value::LInt(3))]);
}

#[test]
fn pending_write_identity_includes_target_kind() {
    let mut queues = empty_queues();
    queues
        .try_upsert_var_write(PendingVarTarget::Global("same".into()), Value::LInt(1))
        .expect("global fits");
    queues
        .try_upsert_var_write(PendingVarTarget::Retain("same".into()), Value::LInt(2))
        .expect("retain fits");
    queues
        .try_upsert_var_write(
            PendingVarTarget::Instance(Generation::FIRST, InstanceId(7), "same".into()),
            Value::LInt(3),
        )
        .expect("instance fits");
    queues
        .try_upsert_var_write(
            PendingVarTarget::Local(FrameId(7), "same".into()),
            Value::LInt(4),
        )
        .expect("local fits");

    let writes = queues.drain_var_writes();
    assert_eq!(
        writes.len(),
        4,
        "the same name in four kinds is four targets"
    );
    assert!(matches!(&writes[0].target, PendingVarTarget::Global(name) if name == "same"));
    assert!(matches!(&writes[1].target, PendingVarTarget::Retain(name) if name == "same"));
    assert!(
        matches!(&writes[2].target, PendingVarTarget::Instance(_, InstanceId(7), name) if name == "same")
    );
    assert!(
        matches!(&writes[3].target, PendingVarTarget::Local(FrameId(7), name) if name == "same")
    );
}

#[test]
fn pending_instance_write_identity_includes_instance_id() {
    let mut queues = empty_queues();
    queues
        .try_upsert_var_write(
            PendingVarTarget::Instance(Generation::FIRST, InstanceId(1), "value".into()),
            Value::LInt(1),
        )
        .expect("instance 1 fits");
    queues
        .try_upsert_var_write(
            PendingVarTarget::Instance(Generation::FIRST, InstanceId(2), "value".into()),
            Value::LInt(2),
        )
        .expect("instance 2 fits");
    queues
        .try_upsert_var_write(
            PendingVarTarget::Instance(Generation::FIRST, InstanceId(1), "value".into()),
            Value::LInt(3),
        )
        .expect("replacing instance 1 fits");

    let writes = queues.drain_var_writes();
    assert_eq!(writes.len(), 2);
    assert!(matches!(
        &writes[0].target,
        PendingVarTarget::Instance(_, InstanceId(1), name) if name == "value"
    ));
    assert_eq!(writes[0].value, Value::LInt(3));
    assert!(matches!(
        &writes[1].target,
        PendingVarTarget::Instance(_, InstanceId(2), name) if name == "value"
    ));
}

#[test]
fn pending_local_write_identity_includes_frame_id() {
    let mut queues = empty_queues();
    queues
        .try_upsert_var_write(
            PendingVarTarget::Local(FrameId(1), "value".into()),
            Value::LInt(1),
        )
        .expect("frame 1 fits");
    queues
        .try_upsert_var_write(
            PendingVarTarget::Local(FrameId(2), "value".into()),
            Value::LInt(2),
        )
        .expect("frame 2 fits");
    queues
        .try_upsert_var_write(
            PendingVarTarget::Local(FrameId(1), "value".into()),
            Value::LInt(3),
        )
        .expect("replacing frame 1 fits");

    let writes = queues.drain_var_writes();
    assert_eq!(writes.len(), 2);
    assert!(
        matches!(&writes[0].target, PendingVarTarget::Local(FrameId(1), name) if name == "value")
    );
    assert_eq!(writes[0].value, Value::LInt(3));
    assert!(
        matches!(&writes[1].target, PendingVarTarget::Local(FrameId(2), name) if name == "value")
    );
}

#[test]
fn instance_force_identity_includes_instance_id() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_var(
            ForcedVarTarget::Instance(Generation::FIRST, InstanceId(1), "value".into()),
            Value::LInt(1),
        )
        .expect("instance 1 fits");
    queues
        .try_upsert_forced_var(
            ForcedVarTarget::Instance(Generation::FIRST, InstanceId(2), "value".into()),
            Value::LInt(2),
        )
        .expect("instance 2 fits");
    queues
        .try_upsert_forced_var(
            ForcedVarTarget::Instance(Generation::FIRST, InstanceId(1), "value".into()),
            Value::LInt(3),
        )
        .expect("re-forcing instance 1 fits");

    let forced = queues.forced_snapshot().vars;
    assert_eq!(forced.len(), 2);
    assert!(matches!(
        &forced[0].target,
        ForcedVarTarget::Instance(_, InstanceId(1), name) if name == "value"
    ));
    assert_eq!(forced[0].value, Value::LInt(3));
    assert!(matches!(
        &forced[1].target,
        ForcedVarTarget::Instance(_, InstanceId(2), name) if name == "value"
    ));
}

#[test]
fn releases_are_exact_across_variable_target_kinds() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("same".into()), Value::LInt(1))
        .expect("global fits");
    queues
        .try_upsert_forced_var(ForcedVarTarget::Retain("same".into()), Value::LInt(2))
        .expect("retain fits");
    queues
        .try_upsert_forced_var(
            ForcedVarTarget::Instance(Generation::FIRST, InstanceId(7), "same".into()),
            Value::LInt(3),
        )
        .expect("instance 7 fits");
    queues
        .try_upsert_forced_var(
            ForcedVarTarget::Instance(Generation::FIRST, InstanceId(8), "same".into()),
            Value::LInt(4),
        )
        .expect("instance 8 fits");

    queues.clear_forced_vars(
        |target| matches!(target, ForcedVarTarget::Global(name) if name == "same"),
    );
    queues.clear_forced_vars(|target| {
        matches!(target, ForcedVarTarget::Instance(_, InstanceId(7), name) if name == "same")
    });

    let forced = queues.forced_snapshot().vars;
    assert_eq!(forced.len(), 2);
    assert!(matches!(&forced[0].target, ForcedVarTarget::Retain(name) if name == "same"));
    assert!(matches!(
        &forced[1].target,
        ForcedVarTarget::Instance(_, InstanceId(8), name) if name == "same"
    ));
}

#[test]
fn variable_release_is_idempotent_for_absent_target() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("a".into()), Value::LInt(1))
        .expect("global fits");

    queues.clear_forced_vars(
        |target| matches!(target, ForcedVarTarget::Global(name) if name == "missing"),
    );
    queues.clear_forced_vars(
        |target| matches!(target, ForcedVarTarget::Retain(name) if name == "missing"),
    );
    queues.clear_forced_vars(|target| {
        matches!(target, ForcedVarTarget::Instance(_, InstanceId(1), name) if name == "missing")
    });

    let forced = queues.forced_snapshot().vars;
    assert_eq!(forced.len(), 1);
    assert_eq!(forced[0].value, Value::LInt(1));
}

#[test]
fn io_force_replacement_keeps_original_position() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_io(address("%QW0"), Value::LInt(1))
        .expect("%QW0 fits");
    queues
        .try_upsert_forced_io(address("%QW2"), Value::LInt(2))
        .expect("%QW2 fits");
    queues
        .try_upsert_forced_io(address("%QW0"), Value::LInt(3))
        .expect("re-forcing %QW0 fits");

    let forced = queues.forced_snapshot().io;
    assert_eq!(forced.len(), 2);
    assert_eq!(forced[0], (address("%QW0"), Value::LInt(3)));
    assert_eq!(forced[1], (address("%QW2"), Value::LInt(2)));
}

#[test]
fn io_force_queue_refuses_a_new_address_past_the_bound_and_replaces_a_forced_one() {
    let mut queues = empty_queues();
    for word in 0..REQUEST_QUEUE_CAPACITY {
        queues
            .try_upsert_forced_io(address(&format!("%MW{word}")), Value::LInt(1))
            .expect("a force within the bound fits");
    }

    let refused = queues.try_upsert_forced_io(address("%MW1024"), Value::LInt(1));
    assert!(refused.is_err(), "%MW1024 must be refused");
    queues
        .try_upsert_forced_io(address("%MW0"), Value::LInt(2))
        .expect("re-forcing a forced address is never refused");

    let forced = queues.forced_snapshot().io;
    assert_eq!(
        forced.len(),
        REQUEST_QUEUE_CAPACITY,
        "the refused force must not be applied"
    );
    let refused_address = address("%MW1024");
    let first_address = address("%MW0");
    assert!(forced
        .iter()
        .all(|(current, _)| *current != refused_address));
    assert_eq!(
        forced
            .iter()
            .find(|(current, _)| *current == first_address)
            .map(|(_, value)| value.clone()),
        Some(Value::LInt(2))
    );
}

#[test]
fn var_force_queue_refuses_a_new_target_past_the_bound_and_replaces_a_forced_one() {
    let mut queues = empty_queues();
    for index in 0..REQUEST_QUEUE_CAPACITY {
        queues
            .try_upsert_forced_var(
                ForcedVarTarget::Global(format!("f{index}").into()),
                Value::LInt(1),
            )
            .expect("a force within the bound fits");
    }

    let refused =
        queues.try_upsert_forced_var(ForcedVarTarget::Global("f1024".into()), Value::LInt(1));
    assert!(refused.is_err(), "f1024 must be refused");
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("f0".into()), Value::LInt(2))
        .expect("re-forcing a forced target is never refused");

    let forced = queues.forced_snapshot().vars;
    assert_eq!(
        forced.len(),
        REQUEST_QUEUE_CAPACITY,
        "the refused force must not be applied"
    );
    assert!(forced
        .iter()
        .all(|entry| !matches!(&entry.target, ForcedVarTarget::Global(name) if name == "f1024")));
    assert_eq!(
        forced
            .iter()
            .find(|entry| matches!(&entry.target, ForcedVarTarget::Global(name) if name == "f0"))
            .map(|entry| entry.value.clone()),
        Some(Value::LInt(2))
    );
}

#[test]
fn io_release_is_exact_and_idempotent() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_io(address("%QW0"), Value::LInt(1))
        .expect("%QW0 fits");
    queues
        .try_upsert_forced_io(address("%QW2"), Value::LInt(2))
        .expect("%QW2 fits");

    queues.release_io(&address("%QW0"));
    queues.release_io(&address("%QW0"));
    queues.release_io(&address("%QW4"));

    assert_eq!(
        queues.forced_snapshot().io,
        vec![(address("%QW2"), Value::LInt(2))]
    );
}

#[test]
fn forced_snapshot_is_an_owned_copy() {
    let mut queues = empty_queues();
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("a".into()), Value::LInt(1))
        .expect("global fits");
    queues
        .try_upsert_forced_io(address("%QW0"), Value::LInt(2))
        .expect("I/O fits");

    let mut first = queues.forced_snapshot();
    first.vars[0].value = Value::LInt(99);
    first.io.clear();

    let second = queues.forced_snapshot();
    assert_eq!(second.vars[0].value, Value::LInt(1));
    assert_eq!(second.io, vec![(address("%QW0"), Value::LInt(2))]);
}

#[test]
fn runtime_mutation_clear_removes_every_queue_and_force() {
    let mut queues = empty_queues();
    queues
        .try_enqueue_io_write(address("%QW0"), Value::LInt(1))
        .expect("I/O fits");
    queues
        .try_upsert_var_write(PendingVarTarget::Global("global".into()), Value::LInt(2))
        .expect("global fits");
    queues
        .try_upsert_forced_var(ForcedVarTarget::Global("global".into()), Value::LInt(4))
        .expect("global force fits");
    queues
        .try_upsert_forced_io(address("%QW2"), Value::LInt(5))
        .expect("I/O force fits");

    queues.clear();

    assert_eq!(
        queues.drain_io_writes(),
        Vec::<(IoAddress, Value)>::new(),
        "clear empties the one-shot I/O queue"
    );
    assert!(queues.drain_var_writes().is_empty());
    let forced = queues.forced_snapshot();
    assert!(forced.vars.is_empty());
    assert_eq!(
        forced.io,
        Vec::<(IoAddress, Value)>::new(),
        "clear releases every I/O force"
    );
}

#[test]
fn every_force_change_is_kept_in_order_until_the_cycle_start_and_past_its_bound_only_counted() {
    // Specification 48 RU-59: a force is recorded where it is set or released, so each change of
    // the force tables is kept for the next cycle start, in the order it was made. Catches a change
    // made outside the kept list (a release by a predicate or a rollback), a release of an address
    // that was not forced, which would record a release nobody made, pending changes that let the
    // boundary skip as idle, and a list that grows while no cycle drains it.
    let speed = ForcedVarTarget::Global("Main.speed".into());
    let level = IoAddress::parse("%QW0").expect("the address parses");
    let mut queues = LiveValueQueues::new();
    queues
        .try_upsert_forced_var(speed.clone(), Value::Int(5))
        .unwrap();
    queues
        .try_upsert_forced_io(level.clone(), Value::Word(9))
        .unwrap();
    queues.release_io(&level);
    queues.release_io(&level);
    queues.clear_forced_vars(|target| *target == speed);
    queues.restore_var_force(&speed, Some(Value::Int(6)));
    queues.restore_var_force(&speed, None);
    assert_eq!(
        queues.force_changes,
        vec![
            ForceChange::VariableSet(speed.clone()),
            ForceChange::AddressSet(level.clone()),
            ForceChange::AddressReleased(level.clone()),
            ForceChange::VariableReleased(speed.clone()),
            ForceChange::VariableSet(speed.clone()),
            ForceChange::VariableReleased(speed.clone()),
        ]
    );
    assert!(!queues.is_idle());
    queues.clear();
    assert!(queues.force_changes.is_empty() && !queues.force_changes_lost && queues.is_idle());

    for value in 0..=i16::try_from(FORCE_CHANGES_CAPACITY).unwrap() {
        queues
            .try_upsert_forced_var(speed.clone(), Value::Int(value))
            .unwrap();
    }
    assert_eq!(queues.force_changes.len(), FORCE_CHANGES_CAPACITY);
    assert!(queues.force_changes_lost);
    assert_eq!(FORCE_CHANGES_CAPACITY, 2 * REQUEST_QUEUE_CAPACITY);
}

#[test]
fn a_queued_write_keeps_its_source_and_a_replacing_write_its_own() {
    // Specification 48 Appendix C, C.6: a cycle trace records each change with its source. A write
    // the control link queues is the control link's; a protocol server's write that replaces it in
    // place takes the protocol server's; a batch (`variables.write`) is a service's. Catches a
    // source lost when a write replaces another, and every write recorded as the control link's.
    let speed = PendingVarTarget::Global("Main.speed".into());
    let count = PendingVarTarget::Global("Main.count".into());
    let mut queues = LiveValueQueues::new();
    queues
        .try_upsert_var_write(speed.clone(), Value::Int(1))
        .unwrap();
    queues
        .try_upsert_var_writes(vec![(count.clone(), Value::DInt(2))], ChangeSource::Service)
        .unwrap();
    queues
        .try_upsert_var_write_from(speed.clone(), Value::Int(3), ChangeSource::ProtocolServer)
        .unwrap();
    let writes = queues.drain_var_writes();
    let entries: Vec<_> = writes
        .iter()
        .map(|write| (write.target.clone(), write.value.clone(), write.source))
        .collect();
    assert_eq!(
        entries,
        vec![
            (speed, Value::Int(3), ChangeSource::ProtocolServer),
            (count, Value::DInt(2), ChangeSource::Service),
        ]
    );
}

/// Specification 10 §4.7 (checklist G889): a force that changes while a cycle runs counts from the next
/// cycle on, where requests come while a cycle runs, and `last_force_ends_with_the_cycle` says when the
/// cycle still holds what nobody forces any more, so that a set of parameters waits for its end. Worked by
/// hand: `Speed` and `%QX0.0` are forced as the cycle starts; the release of the first leaves one, the
/// release of the second none, and the next cycle has none either. A force that is set and released within
/// one cycle was never the cycle's. Catches the parameters written beneath a force that the cycle holds,
/// and a set that waits for ever.
#[test]
fn the_last_force_released_in_a_cycle_holds_until_its_end() {
    let speed = ForcedVarTarget::Global("Speed".into());
    let lamp = address("%QX0.0");
    let mut queues = empty_queues();
    let force = |queues: &mut LiveValueQueues| {
        queues
            .try_upsert_forced_var(speed.clone(), Value::Int(5))
            .expect("the force is taken");
    };
    force(&mut queues);
    queues
        .try_upsert_forced_io(lamp.clone(), Value::Bool(true))
        .expect("the force is taken");
    queues.begin_cycle();
    assert!(!queues.last_force_ends_with_the_cycle());
    queues.clear_forced_vars(|target| *target == speed);
    assert!(!queues.last_force_ends_with_the_cycle());
    queues.release_io(&lamp);
    assert!(queues.last_force_ends_with_the_cycle());
    let (vars, io) = queues.cycle_forces();
    assert_eq!((vars.len(), io.len()), (1, 1));

    queues.begin_cycle();
    assert!(!queues.last_force_ends_with_the_cycle());
    force(&mut queues);
    queues.clear_forced_vars(|target| *target == speed);
    assert!(!queues.last_force_ends_with_the_cycle());
    let (vars, io) = queues.cycle_forces();
    assert_eq!((vars.len(), io.len()), (0, 0));
}

/// Specification 34 §4.3.1 with 10 §4.7: a chip takes its requests between two cycles, or while a debugger
/// holds one, so a force counts for it at once, without a call at the start of a cycle and without a second
/// copy of the forces in its memory. Catches a chip whose forces come one cycle late.
#[test]
fn a_force_counts_at_once_where_requests_come_between_two_cycles() {
    let speed = ForcedVarTarget::Global("Speed".into());
    let mut queues = empty_queues();
    for value in [5, 8] {
        queues
            .try_upsert_forced_var(speed.clone(), Value::Int(value))
            .expect("the force is taken");
        let (vars, _) = queues.cycle_forces();
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0].value, Value::Int(value));
    }
    queues.clear_forced_vars(|target| *target == speed);
    assert!(queues.cycle_forces().0.is_empty());
    assert!(!queues.last_force_ends_with_the_cycle());
}
