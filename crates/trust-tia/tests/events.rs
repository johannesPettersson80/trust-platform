//! Specification 53 §7. Synthetic inventories exercise comparisons, never V18 qualification.

use trust_tia::{
    assess_schedule, Application, Deployment, EventKind, Evidence, Inventory, Micros, Partition,
    PriorityClass, Status,
};

fn example() -> (Application, Deployment, Inventory) {
    let app = serde_json::from_str(include_str!("fixtures/siemens_demo.json")).unwrap();
    let settings = Deployment {
        resource: "SiemensRes".into(),
        cycle_interval_ns: 50_000_000,
        task_overrides: None,
    };
    let inventory = serde_json::from_str(include_str!("fixtures/pending.json")).unwrap();
    (app, settings, inventory)
}

fn synthetic_readback() -> Inventory {
    let (_, _, mut target) = example();
    target.evidence = Evidence::Observed;
    target.template_sha256 = Some("ab".repeat(32));
    target.observed_at = Some("2000-01-01T00:00:00Z".into());
    let event = target.event.as_mut().unwrap();
    event.ob_number = Some(33);
    event.phase_us = Some(Micros(0));
    event.priority_class = Some(PriorityClass(9));
    event.class_confirmed = Some(true);
    event.partition = Some(Partition(2));
    event.dedicated_partition = Some(true);
    event.inputs_before = Some(true);
    event.outputs_after = Some(true);
    event.exclusive_owner = Some(true);
    event.ob1_calls = Some(false);
    event.shared_effects = Some(false);
    for link in target.bindings.as_mut().unwrap() {
        link.partition = Some(Partition(2));
    }
    target
}

#[test]
fn siemens_one_periodic_task_requires_confirmed_partition() {
    let (app, settings, pending) = example();
    let check = |target: &Inventory| assess_schedule(&app, Some(&settings), Some(target));
    let unconfirmed = check(&pending);
    assert_eq!(unconfirmed.status, Status::Incomplete);
    assert!(unconfirmed
        .findings
        .iter()
        .any(|issue| issue.field == "target.event.partition"));
    let target = synthetic_readback();
    assert_eq!(check(&target).status, Status::Consistent);
    let preview = trust_tia::Preview::new(&app, Some(&settings), Some(&target));
    assert_eq!(
        serde_json::to_value(preview).unwrap()["status"],
        "incomplete"
    );
    // Missing a single required observation must never be treated as zero or false.
    let value = serde_json::to_value(&target).unwrap();
    for key in [
        "template_sha256",
        "observed_at",
        "engineering",
        "cpu_order_number",
        "configured_firmware",
        "event",
        "bindings",
    ] {
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove(key).unwrap();
        assert_eq!(
            check(&serde_json::from_value(missing).unwrap()).status,
            Status::Incomplete,
            "{key}"
        );
    }
    for key in [
        "kind",
        "interval_us",
        "ob_number",
        "phase_us",
        "priority_class",
        "class_confirmed",
        "partition",
        "dedicated_partition",
        "inputs_before",
        "outputs_after",
        "exclusive_owner",
        "ob1_calls",
        "shared_effects",
    ] {
        let mut missing = value.clone();
        missing["event"]
            .as_object_mut()
            .unwrap()
            .remove(key)
            .unwrap();
        assert_eq!(
            check(&serde_json::from_value(missing).unwrap()).status,
            Status::Incomplete,
            "{key}"
        );
    }
    let mut changed = target;
    changed.evidence = Evidence::Proposed;
    assert_eq!(check(&changed).status, Status::Incomplete);
    changed.evidence = Evidence::Observed;
    changed.event.as_mut().unwrap().interval_us = Some(Micros(50));
    assert_eq!(check(&changed).status, Status::Incompatible);
}

#[test]
fn an_imported_ob_must_match_both_the_event_class_and_the_period() {
    // IEC 61131-3 §6.8.2, Table 63 and specification 53 §7. The source's
    // 50,000,000 ns is 50,000 us. An OB number cannot establish its class.
    let (app, settings, _) = example();
    let mut target = synthetic_readback();
    for (number, kind, period, code) in [
        (123, EventKind::ProgramCycle, 50_000, "wrong_event_kind"),
        (30, EventKind::ProgramCycle, 50_000, "wrong_event_kind"),
        (
            30,
            EventKind::CyclicInterrupt,
            100_000,
            "event_period_mismatch",
        ),
        (
            30,
            EventKind::CyclicInterrupt,
            10_000,
            "event_period_mismatch",
        ),
    ] {
        let event = target.event.as_mut().unwrap();
        event.ob_number = Some(number);
        event.kind = Some(kind);
        event.interval_us = Some(Micros(period));
        let result = assess_schedule(&app, Some(&settings), Some(&target));
        assert_eq!(result.status, Status::Incompatible);
        assert_eq!(result.findings.len(), 1);
        assert_eq!(result.findings[0].code, code);
    }

    // Correcting the period cannot turn a proposal into a readback.
    target.event.as_mut().unwrap().interval_us = Some(Micros(50_000));
    target.evidence = Evidence::Proposed;
    let result = assess_schedule(&app, Some(&settings), Some(&target));
    assert_eq!(result.status, Status::Incomplete);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].code, "unconfirmed_proposal");
}

#[test]
fn mismatched_target_cannot_inherit_the_reference() {
    let (app, settings, _) = example();
    let mut target = synthetic_readback();
    target.engineering = Some("V19".into());
    target.cpu_order_number = Some("different".into());
    target.configured_firmware = Some("different".into());
    target.template_sha256 = Some("unread".into());
    target.event.as_mut().unwrap().phase_us = Some(Micros(50_000));
    target.event.as_mut().unwrap().exclusive_owner = Some(false);
    target.event.as_mut().unwrap().inputs_before = Some(false);
    let report = assess_schedule(&app, Some(&settings), Some(&target));
    assert_eq!(report.status, Status::Incompatible);
    for field in [
        "target.engineering",
        "target.cpu_order_number",
        "target.configured_firmware",
        "target.template_sha256",
        "target.event.phase_us",
        "target.event.exclusive_owner",
        "target.event.inputs_before",
    ] {
        assert!(
            report.findings.iter().any(|issue| issue.field == field),
            "{field}"
        );
    }
}

#[test]
fn siemens_interrupt_cannot_claim_cooperative_equivalence() {
    let (mut app, settings, _) = example();
    let mut target = synthetic_readback();
    // Even a matching period must not hide competing callers or unproven effects.
    app.tasks.push(trust_tia::Task {
        name: "Interrupt".into(),
        priority: 2,
        interval_ns: 50_000_000,
        single: Some("Edge".into()),
        programs: vec!["Second".into()],
        blocks: Vec::new(),
    });
    app.background.push("Other".into());
    target.bindings.as_mut().unwrap().pop();
    let event = target.event.as_mut().unwrap();
    event.ob1_calls = Some(true);
    event.shared_effects = None;
    event.outputs_after = Some(false);
    let report = assess_schedule(&app, Some(&settings), Some(&target));
    assert_eq!(report.status, Status::Incompatible);
    for (field, code) in [
        ("application.tasks", "competing_tasks"),
        ("application.tasks[1]", "single_trigger"),
        ("application.background", "background_work"),
        ("target.event.ob1_calls", "additional_ob1_caller"),
        ("target.event.shared_effects", "missing_observation"),
        ("target.event.outputs_after", "output_transfer_mismatch"),
        ("P1.CountNonZero", "unbound_io"),
    ] {
        assert!(
            report
                .findings
                .iter()
                .any(|issue| issue.field == field && issue.code == code),
            "{field} {code}"
        );
    }
}

#[test]
fn flat_bit_readback_accepts_siemens_addresses_without_changing_the_source() {
    let (app, settings, _) = example();
    let mut target = synthetic_readback();
    for (link, address) in target
        .bindings
        .as_mut()
        .unwrap()
        .iter_mut()
        .zip(["%I0.0", "%Q0.0"])
    {
        link.address = Some(address.into());
    }
    let check = |target: &Inventory| assess_schedule(&app, Some(&settings), Some(target));
    assert_eq!(check(&target).status, Status::Consistent);
    // Dropping the area, byte or bit would let at least one of these match.
    for wrong in ["%Q0.0", "%I1.0", "%I0.1", "%I0.0.0", "%IB0"] {
        target.bindings.as_mut().unwrap()[0].address = Some(wrong.into());
        let report = check(&target);
        assert_eq!(report.status, Status::Incompatible, "{wrong}");
        assert_eq!(report.findings[0].code, "address_mismatch");
    }
    assert_eq!(app.bindings[0].address, "%IX0.0");
}

#[test]
fn two_names_for_one_bit_are_reported_even_when_the_inventory_agrees() {
    let (mut app, settings, _) = example();
    let mut target = synthetic_readback();
    app.bindings.push(trust_tia::Binding {
        path: "P2.Lamp".into(),
        origin: None,
        area: trust_tia::Area::Output,
        address: "%QX0.0".into(),
        byte: 0,
        bit: Some(0),
    });
    target.bindings.as_mut().unwrap().push(trust_tia::Link {
        path: "P2.Lamp".into(),
        address: Some("%Q0.0".into()),
        partition: Some(Partition(2)),
    });
    for inventory in [None, Some(&target)] {
        let report = assess_schedule(&app, Some(&settings), inventory);
        assert_eq!(report.status, Status::Incompatible);
        let affected = report
            .findings
            .iter()
            .filter(|f| f.code == "overlapping_bit")
            .map(|f| f.field.as_str())
            .collect::<Vec<_>>();
        assert_eq!(affected, ["P1.CountNonZero", "P2.Lamp"]);
    }
}

#[test]
fn unverified_width_or_hierarchy_never_becomes_a_flat_bit() {
    for (address, bit) in [
        ("%IX0.0.0", Some(0)),
        ("%IW0", None),
        ("%IX0.8", Some(8)),
        ("%IX9.0", Some(0)),
    ] {
        let (mut app, settings, _) = example();
        let mut target = synthetic_readback();
        app.bindings[0].address = address.into();
        app.bindings[0].bit = bit;
        target.bindings.as_mut().unwrap()[0].address = Some(address.into());
        let preview = trust_tia::Preview::new(&app, Some(&settings), Some(&target));
        assert_eq!(preview.schedule.status, Status::Incomplete, "{address}");
        assert_eq!(preview.schedule.findings[0].code, "unverified_io_shape");
        assert_eq!(
            serde_json::to_value(preview).unwrap()["bit_mappings"],
            serde_json::json!([{"path":"P1.CountNonZero","address":"%Q0.0"}])
        );
    }
}

#[test]
fn marker_storage_has_no_process_image_proposal() {
    let (mut app, settings, _) = example();
    app.bindings[0].area = trust_tia::Area::Memory;
    app.bindings[0].address = "%MX0.0".into();
    let report = trust_tia::Preview::new(&app, Some(&settings), None);
    assert_eq!(report.schedule.status, Status::Incompatible);
    assert!(report
        .schedule
        .findings
        .iter()
        .any(|issue| issue.field == "P1.Pulse" && issue.code == "marker_outside_partition"));
    assert_eq!(
        serde_json::to_value(report).unwrap()["bit_mappings"],
        serde_json::json!([{"path":"P1.CountNonZero","address":"%Q0.0"}])
    );
}

#[test]
fn siemens_event_identity_includes_phase_and_pip() {
    let (app, settings, _) = example();
    let original = synthetic_readback();
    let mut shifted = synthetic_readback();
    shifted.event.as_mut().unwrap().phase_us = Some(Micros(1));
    assert_ne!(shifted.event, original.event);
    let mut moved = synthetic_readback();
    moved.event.as_mut().unwrap().partition = Some(Partition(3));
    assert_ne!(moved.event, original.event);
    let report = assess_schedule(&app, Some(&settings), Some(&moved));
    assert_eq!(report.status, Status::Incompatible);
    assert_eq!(report.findings.len(), 2);
    assert!(report
        .findings
        .iter()
        .all(|finding| finding.code == "partition_mismatch"));
}
