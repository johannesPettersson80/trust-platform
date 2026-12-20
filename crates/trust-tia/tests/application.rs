use trust_tia::{Application, Area};

const DEMO: &str = include_str!("fixtures/siemens_demo.json");

#[test]
fn application_rejects_unknown_version() {
    // A newer contract might change address units or ordering.
    let newer = DEMO.replace(r#""version": "1""#, r#""version": "2""#);
    assert!(serde_json::from_str::<Application>(&newer).is_err());
}

#[test]
fn siemens_preview_preserves_p1_and_located_io() {
    // Specification 53 §4. Keep source identity distinct from conversion policy and I/Q distinct
    // even when the addresses have the same byte and bit.
    let demo: Application = serde_json::from_str(DEMO).unwrap();
    assert_eq!(demo.function_blocks, None);
    assert_eq!(demo.programs, None);
    assert_eq!(demo.vendor_profile, "siemens");
    assert_eq!(demo.conversion_profile, "iec");
    assert_eq!(demo.tasks[0].interval_ns, 50_000_000);
    assert_eq!(demo.tasks[0].priority, 1);
    assert_eq!(demo.tasks[0].programs, ["P1"]);
    assert_eq!(demo.bindings[0].area, Area::Input);
    assert_eq!(demo.bindings[1].area, Area::Output);
}

#[test]
fn unknown_body_operations_cannot_be_read_as_known_operations() {
    use trust_tia::body::Block;
    let counter = include_str!("fixtures/counter.json");
    let blocks = serde_json::from_str::<Vec<Block>>(counter).unwrap();
    assert_eq!(blocks[0].name, "FB_EdgeCounter");
    let unknown = counter.replace("\"op\": \"add\"", "\"op\": \"multiply\"");
    assert!(serde_json::from_str::<Vec<Block>>(&unknown).is_err());
}
