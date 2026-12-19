//! Specification 53 §5. Storage follows declarations, execution follows calls.

use serde_json::{json, Value};
use trust_tia::{Application, Instance, Preview};

fn demo() -> Application {
    let mut app: Application =
        serde_json::from_str(include_str!("fixtures/siemens_demo.json")).unwrap();
    app.programs =
        Some(serde_json::from_str(include_str!("fixtures/counter_program.json")).unwrap());
    app.function_blocks =
        Some(serde_json::from_str(include_str!("fixtures/counter.json")).unwrap());
    app
}

fn layout(app: &Application) -> Value {
    serde_json::to_value(Preview::new(app, None, None)).unwrap()["instance_layout"].take()
}

#[test]
fn two_roots_share_code_only() {
    // P2 is declared first. Neither sorting nor following the task order can reconstruct storage.
    let mut app = demo();
    app.instances.insert(
        0,
        Instance {
            name: "P2".into(),
            program: "main".into(),
        },
    );
    app.tasks[0].programs.extend(["P2".into(), "P1".into()]);
    assert_eq!(
        layout(&app),
        json!({
            "status":"described",
            "definitions":[
                {"kind":"function_block","name":"FB_EdgeCounter","instances":["P2.Counter","P1.Counter"]},
                {"kind":"program","name":"Main","instances":["P2","P1"]}
            ]
        })
    );
    assert_eq!(app.tasks[0].programs, ["P1", "P2", "P1"]);
}

#[test]
fn incomplete_ownership_never_returns_a_partial_layout() {
    // Even when P1 resolves, a missing second type must not erase the second root.
    let mut app = demo();
    app.instances.push(Instance {
        name: "Pump".into(),
        program: "Absent".into(),
    });
    assert_eq!(
        layout(&app),
        json!({
            "status":"unsupported","field":"Pump","reason":"missing_program"
        })
    );
    app.instances.pop();
    app.function_blocks = None;
    assert_eq!(
        layout(&app),
        json!({
            "status":"unsupported","field":"P1.Counter","reason":"missing_function_block"
        })
    );
    app.programs = None;
    assert_eq!(layout(&app)["reason"], "missing_program");
}

#[test]
fn nested_state_outside_the_described_subset_is_never_dropped() {
    // A reader must not claim complete ownership when it cannot account for another level.
    let app = demo();
    let mut wire = serde_json::to_value(app).unwrap();
    wire["function_blocks"][0]["body"]["fields"][2]["ty"] = json!({"block":"MoreState"});
    let app: Application = serde_json::from_value(wire).unwrap();
    assert_eq!(
        layout(&app),
        json!({
            "status":"unsupported","field":"P1.Counter","reason":"unsupported_function_block"
        })
    );
}

#[test]
fn ambiguous_definitions_or_duplicate_owners_cannot_merge_state() {
    let mut app = demo();
    app.instances.push(Instance {
        name: "p1".into(),
        program: "Main".into(),
    });
    assert_eq!(layout(&app)["reason"], "duplicate_instance");
    app.instances.pop();
    let mut definitions =
        serde_json::from_str::<Vec<trust_tia::body::Block>>(include_str!("fixtures/counter.json"))
            .unwrap();
    definitions[0].name.make_ascii_uppercase();
    app.function_blocks.as_mut().unwrap().extend(definitions);
    assert_eq!(layout(&app)["reason"], "ambiguous_definition");
}
