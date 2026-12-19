//! Specification 53 §10. No project preset or live program participates.
use trust_hir::db::check_scl;

const DB: &str = r#"DATA_BLOCK "Meter" NON_RETAIN VAR n : DInt := 0; END_VAR BEGIN END_DATA_BLOCK"#;

fn clean(files: &[&str]) {
    let result = check_scl(files);
    assert_eq!(result.len(), files.len());
    assert!(!result.iter().flatten().any(|d| d.is_error()), "{result:?}");
}

#[test]
fn quoted_db_is_not_wstring_in_scl() {
    let block = r#"FUNCTION_BLOCK "Sum" VAR_OUTPUT n : DInt; END_VAR BEGIN #n := "Meter".n; END_FUNCTION_BLOCK"#;
    clean(&[block, DB]);
    clean(&[DB, block]);
    for broken in [
        block.replace(".n;", ".missing;"),
        block.replace("Meter", "Unknown"),
    ] {
        let d = check_scl(&[DB, &broken]);
        assert!(d[0].is_empty(), "{d:?}");
        assert!(d[1].iter().any(|e| e.is_error()), "{d:?}");
    }
}

#[test]
fn hash_local_never_falls_through_to_global() {
    let block = "// é\r\nFUNCTION_BLOCK \"Reader\" VAR_OUTPUT n : DInt; END_VAR BEGIN #n := #Meter; END_FUNCTION_BLOCK";
    let result = check_scl(&[DB, block]);
    assert!(
        result[1]
            .iter()
            .any(|d| d.is_error() && &block[std::ops::Range::<usize>::from(d.range)] == "#Meter"),
        "{result:?}"
    );
    let local = block.replace("BEGIN", "VAR Meter : DInt; END_VAR BEGIN");
    clean(&[DB, &local]);
    let bare = local.replace("#Meter", "Meter");
    assert!(check_scl(&[&bare])[0]
        .iter()
        .any(|d| d.message.contains("prefix SCL local")));
}

#[test]
fn user_tonr_has_no_vendor_origin() {
    let child = r#"FUNCTION_BLOCK "TONR" VAR_INPUT signal : Bool; END_VAR VAR_OUTPUT value : Bool; END_VAR BEGIN #value := #signal; END_FUNCTION_BLOCK"#;
    let parent = r#"FUNCTION_BLOCK "Parent" VAR timer : "TONR"; done : Bool; END_VAR BEGIN #timer(signal := TRUE); #done := #timer.value; END_FUNCTION_BLOCK"#;
    let db = r#"DATA_BLOCK "Parent_DB" "Parent" BEGIN END_DATA_BLOCK"#;
    clean(&[db, parent, child]);
    for broken in [
        parent.replace("signal :=", "other :="),
        parent.replace("#timer.value", "DINT#9"),
    ] {
        assert!(
            check_scl(&[child, &broken])[1].iter().any(|d| d.is_error()),
            "{broken}"
        );
    }
    assert!(check_scl(&[db])[0].iter().any(|d| d.is_error()));
    assert!(check_scl(&[child, child])[1].iter().any(|d| d.is_error()));
}

#[test]
fn organization_block_checks_instance_calls_and_its_own_locals() {
    let fb = r#"FUNCTION_BLOCK "Detect" VAR_INPUT active : Bool; END_VAR VAR_OUTPUT seen : Bool; END_VAR BEGIN #seen := #active; END_FUNCTION_BLOCK"#;
    let instance = r#"DATA_BLOCK "iDetect" NON_RETAIN "Detect" BEGIN END_DATA_BLOCK"#;
    let ob = r#"ORGANIZATION_BLOCK "Cyclic"
TITLE = Call one instance
VERSION : 0.1
VAR_TEMP state : Bool; END_VAR
BEGIN
REGION Scan
    "iDetect"(active := TRUE);
    #state := "iDetect".seen;
END_REGION
END_ORGANIZATION_BLOCK"#;
    clean(&[ob, instance, fb]);
    for broken in [
        ob.replace("active :=", "unbound :="),
        ob.replace(".seen;", ".missing;"),
        ob.replace("#state", "#absent"),
        ob.replace("#state", "state"),
        ob.replace("active := TRUE", "active := DINT#8"),
    ] {
        let d = check_scl(&[fb, instance, &broken]);
        assert!(d[2].iter().any(|e| e.is_error()), "{broken} {d:?}");
    }
}
