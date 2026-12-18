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
    assert_eq!(demo.vendor_profile, "siemens");
    assert_eq!(demo.conversion_profile, "iec");
    assert_eq!(demo.tasks[0].interval_ns, 50_000_000);
    assert_eq!(demo.tasks[0].priority, 1);
    assert_eq!(demo.tasks[0].programs, ["P1"]);
    assert_eq!(demo.bindings[0].area, Area::Input);
    assert_eq!(demo.bindings[1].area, Area::Output);
}
