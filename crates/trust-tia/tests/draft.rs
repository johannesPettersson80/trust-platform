//! Specification 53 §§5–6. Never use a draft as evidence of a Siemens run.

use trust_tia::body::{Body, Expression, Operation, Scalar, SharedDint, Span, Statement};
use trust_tia::{draft::render, Application, Area, Deployment};

#[path = "draft/review.rs"]
mod review;

fn input() -> (Application, Deployment) {
    let mut app: Application =
        serde_json::from_str(include_str!("fixtures/siemens_demo.json")).unwrap();
    app.configuration_effects = Some(Vec::new());
    app.programs =
        Some(serde_json::from_str(include_str!("fixtures/counter_program.json")).unwrap());
    app.function_blocks =
        Some(serde_json::from_str(include_str!("fixtures/counter.json")).unwrap());
    let deployment = Deployment {
        resource: "SiemensRes".into(),
        cycle_interval_ns: 50_000_000,
        task_overrides: None,
    };
    (app, deployment)
}

#[test]
fn legacy_previews_cannot_imply_an_empty_configuration() {
    let (mut app, settings) = input();
    app.configuration_effects = None;
    let old = serde_json::to_string(&app).unwrap();
    assert!(!old.contains("configuration_effects"));
    let parsed = serde_json::from_str(&old).unwrap();
    assert_eq!(
        render(&parsed, &settings).unwrap_err().reason,
        "unexamined_configuration"
    );
}

#[test]
fn the_counter_uses_the_previous_input_and_maps_the_actual_increment() {
    let (app, settings) = input();
    let draft = render(&app, &settings).unwrap();
    assert_eq!(draft.status, "unqualified");
    let files = &draft.documents;
    assert_eq!(
        files.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(),
        [
            "scl/FB_EdgeCounter.scl",
            "scl/FB_Main.scl",
            "scl/DB_P1.db",
            "calls/Cycle.sclfrag"
        ]
    );
    let fb = &files[0];
    assert!(fb.text.contains("IF (#Enable AND NOT (#LastEnable)) THEN\r\n        #Count := (#Count + DINT#1);\r\n    END_IF;\r\n    #LastEnable := #Enable;"));
    let byte = fb.text.find("DINT#1").unwrap();
    let origin = fb.origin_at(byte + 5).unwrap();
    let source = include_str!("../../../examples/siemens_scl_v1/src/Main.st").replace("\r\n", "\n");
    let expected = source.find("+ 1;").unwrap() + 2;
    assert_eq!(origin.file, "src/Main.st");
    assert_eq!(origin.source.start as usize, expected);
    assert_eq!(origin.source.end as usize, expected + 1);
    assert_eq!(&fb.text[origin.generated.clone()], "DINT#1");
    assert!(files[1].text.contains("VAR_INPUT\r\n    Pulse : Bool;"));
    assert!(files[1]
        .text
        .contains("VAR_OUTPUT\r\n    CountNonZero : Bool;"));
    assert!(files[1]
        .text
        .contains("VAR\r\n    Counter : \"FB_EdgeCounter\";"));
    assert!(files[1]
        .text
        .contains("#Counter(Enable := #Pulse);\r\n    #Total := #Counter.Count;"));
    assert!(files[2].text.contains("NON_RETAIN\r\n\"FB_Main\""));
    assert!(files[3]
        .text
        .ends_with("\"DB_P1\"(Pulse := \"P1_Pulse\", CountNonZero => \"P1_CountNonZero\");\r\n"));
    assert_eq!(draft.tags[0].address, "%I0.0");
    assert_eq!(draft.tags[1].address, "%Q0.0");
    assert_eq!(
        serde_json::to_vec(&draft).unwrap(),
        serde_json::to_vec(&render(&app, &settings).unwrap()).unwrap()
    );
}

#[test]
fn calls_follow_the_task_even_when_instance_declarations_are_reversed() {
    let (mut app, settings) = input();
    app.instances.push(trust_tia::Instance {
        name: "P2".into(),
        program: "Main".into(),
    });
    app.tasks[0].programs = vec!["P2".into(), "P1".into(), "P2".into()];
    for (field, area, address) in [
        ("Pulse", Area::Input, "%IX0.1"),
        ("CountNonZero", Area::Output, "%QX0.1"),
    ] {
        app.bindings.push(trust_tia::Binding {
            path: format!("P2.{field}"),
            origin: None,
            area,
            address: address.into(),
            byte: 0,
            bit: Some(1),
        });
    }
    let draft = render(&app, &settings).unwrap();
    assert_eq!(
        draft
            .documents
            .iter()
            .map(|f| f.object.as_str())
            .collect::<Vec<_>>(),
        ["FB_EdgeCounter", "FB_Main", "DB_P1", "DB_P2", "Cycle"]
    );
    let caller = &draft.documents[4].text;
    assert_eq!(
        caller.lines().skip(1).collect::<Vec<_>>(),
        [
            "\"DB_P2\"(Pulse := \"P2_Pulse\", CountNonZero => \"P2_CountNonZero\");",
            "\"DB_P1\"(Pulse := \"P1_Pulse\", CountNonZero => \"P1_CountNonZero\");",
            "\"DB_P2\"(Pulse := \"P2_Pulse\", CountNonZero => \"P2_CountNonZero\");",
        ]
    );
    app.bindings.pop();
    assert_eq!(
        render(&app, &settings).unwrap_err().reason,
        "inconsistent_root_ports"
    );
}

#[test]
fn a_saved_preview_cannot_drop_an_input_or_retype_a_comparison() {
    let (app, settings) = input();
    let mut json = serde_json::to_value(app).unwrap();
    let mut wrong = json.clone();
    wrong["programs"][0]["body"]["statements"][0]["inputs"] = serde_json::json!([]);
    let missing = serde_json::from_value(wrong).unwrap();
    assert_eq!(
        render(&missing, &settings).unwrap_err().reason,
        "omitted_input"
    );
    // The corrupted description claims the integer zero is BOOL.
    // The greater-than result must be BOOL, while its operands must be DINT.
    json["programs"][0]["body"]["statements"][2]["value"]["operation"]["right"]["ty"] =
        serde_json::json!("BOOL");
    let mistyped = serde_json::from_value(json).unwrap();
    assert_eq!(
        render(&mistyped, &settings).unwrap_err().reason,
        "operand_type_mismatch"
    );
}

#[test]
fn a_written_field_cannot_be_converted_to_an_input_even_inside_a_branch() {
    let (mut app, settings) = input();
    let Body::Described { statements, .. } = &mut app.programs.as_mut().unwrap()[0].body else {
        unreachable!()
    };
    let Statement::Assign { target, .. } = statements.last_mut().unwrap() else {
        unreachable!()
    };
    *target = "pULse".into();
    let last = statements.pop().unwrap();
    let span = Span {
        start: 425,
        end: 453,
    };
    statements.push(Statement::If {
        condition: Expression {
            ty: Scalar::Bool,
            operation: Operation::Read {
                field: "Pulse".into(),
            },
            span,
        },
        then: vec![last],
        span,
    });
    assert_eq!(
        render(&app, &settings).unwrap_err().reason,
        "write_to_input"
    );
}

#[test]
fn missing_state_or_a_conflicting_schedule_returns_no_candidate() {
    let (mut app, settings) = input();
    app.function_blocks = None;
    assert_eq!(render(&app, &settings).unwrap_err().object, "P1.Counter");
    let (app, mut settings) = input();
    settings.task_overrides = Some(vec![]);
    assert_eq!(render(&app, &settings).unwrap_err().reason, "task_override");
}

#[test]
fn no_raw_identifier_can_inject_target_text() {
    let (mut app, settings) = input();
    app.tasks[0].name = "Cycle/../Bad".into();
    assert_eq!(
        render(&app, &settings).unwrap_err().reason,
        "unsupported_identifier"
    );
    let (mut app, settings) = input();
    app.bindings[0].path = "P1.Total".into();
    assert_eq!(
        render(&app, &settings).unwrap_err().reason,
        "expected_local_bool"
    );
}

#[test]
fn a_root_cannot_overwrite_the_shared_storage_even_with_different_case() {
    let (mut app, settings) = input();
    app.shared_dints.push(SharedDint {
        name: "SharedDint".into(),
        file: "src/Shared.st".into(),
        span: Span { start: 15, end: 25 },
        initial: 7,
    });
    let first = &render(&app, &settings).unwrap().documents[0];
    assert_eq!(first.object, "DB_Shared");
    assert!(first.text.contains("SharedDint : DInt := 7;"));
    app.instances[0].name = "sHaReD".into();
    app.tasks[0].programs[0] = "sHaReD".into();
    app.bindings.clear();
    let issue = render(&app, &settings).unwrap_err();
    assert_eq!(
        (issue.object.as_str(), issue.reason),
        ("DB_sHaReD", "name_collision")
    );
}

#[test]
fn a_saved_origin_cannot_point_into_a_different_block_or_an_empty_range() {
    // Main covers bytes 254..465. A reference at 44..50 would take a
    // diagnostic to the FB's Enable declaration in the very same file.
    for span in [
        Span { start: 44, end: 50 },
        Span {
            start: 390,
            end: 390,
        },
        Span {
            start: 396,
            end: 390,
        },
        Span {
            start: 390,
            end: 466,
        },
    ] {
        let (mut app, settings) = input();
        let Body::Described { statements, .. } = &mut app.programs.as_mut().unwrap()[0].body else {
            unreachable!()
        };
        let Statement::Call { inputs, .. } = &mut statements[0] else {
            unreachable!()
        };
        inputs[0].value.span = span;
        let err = render(&app, &settings).expect_err("invalid saved operand location");
        assert_eq!(err.reason, "invalid_source_range");
        assert_eq!(err.object, "Main");
    }
    let (mut app, settings) = input();
    app.shared_dints.push(SharedDint {
        name: "SharedDint".into(),
        file: "src/Shared.st".into(),
        span: Span { start: 25, end: 15 },
        initial: 7,
    });
    let err = render(&app, &settings).expect_err("backwards shared declaration");
    assert_eq!(err.reason, "invalid_source_range");
    assert_eq!(err.object, "SharedDint");
}

#[test]
fn stale_references_and_non_project_origins_are_rejected() {
    for path in [
        "../secret.st",
        "C:\\Control.st",
        "/tmp/file.st",
        "src/../file.st",
    ] {
        let (mut app, settings) = input();
        app.programs.as_mut().unwrap()[0].file = path.into();
        assert_eq!(
            render(&app, &settings).unwrap_err().reason,
            "invalid_relative_path"
        );
    }
    let (mut app, settings) = input();
    let Body::Described { statements, .. } = &mut app.programs.as_mut().unwrap()[0].body else {
        unreachable!()
    };
    let Statement::Call { inputs, .. } = &mut statements[0] else {
        unreachable!()
    };
    inputs[0].parameter = "Count".into();
    assert_eq!(
        render(&app, &settings).unwrap_err().reason,
        "invalid_actual"
    );
}
