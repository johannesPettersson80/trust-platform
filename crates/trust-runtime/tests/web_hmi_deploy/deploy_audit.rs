//! Specification 11, "A deployment through the web interface", and specification 39 §16.4 items 4
//! and 6: a deployment and a rollback through the web interface go to the audit log, refused or
//! done, with who (the administrator, the access that both need), the outcome, the reason that a
//! refusal's answer gives and the facts of each. A bundle that a deployment brings also gets the
//! HMI's own record, and a check of a deployment writes none. (Checklist G409: neither wrote a
//! record, and the bundle that a deployment brought was activated without one.)

use super::program_deploy::{image_of, project_deploy, stop_program, RENAMED};
use super::*;

/// The records of the kinds `kinds` that the plant's audit log receives, in order, until `done`
/// holds of them or ten seconds pass, as a loaded runner can be slow.
fn records_until(
    plant: &Plant,
    kinds: &[&str],
    done: impl Fn(&[ControlAuditEvent]) -> bool,
) -> Vec<ControlAuditEvent> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut records = Vec::new();
    while !done(&records) && Instant::now() < deadline {
        if let Ok(record) = plant.audit.recv_timeout(Duration::from_millis(100))
            && kinds.contains(&record.request_type.as_str())
        {
            records.push(record);
        }
    }
    records
}

/// The details of the one record of `kind` among `records`, which must have succeeded or not as
/// `ok` says, and come from the web interface.
fn only(records: &[ControlAuditEvent], kind: &str, ok: bool) -> Value {
    let found: Vec<_> = records
        .iter()
        .filter(|record| record.request_type == kind)
        .collect();
    assert_eq!(found.len(), 1, "one {kind} record: {records:?}");
    assert_eq!(found[0].ok, ok, "{:?}", found[0]);
    assert_eq!(found[0].client.as_deref(), Some("web"), "{:?}", found[0]);
    found[0].details.clone().expect("the record's details")
}

/// The binding that `RENAMED` breaks, as the answers list it: the overview page's value bound to
/// `Main.Level` (specification 39 §16.4 item 6).
fn assert_breaks_the_level(listed: &Value) {
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    assert_eq!(
        listed[0]["file"],
        json!("hmi/pages/overview.toml"),
        "{listed}"
    );
    assert_eq!(listed[0]["line"], json!(11), "{listed}");
}

/// Catches a deployment that leaves no record, so that the bindings it accepted as broken are known
/// only from its answer (G409), and a record that leaves them out.
#[test]
fn a_deployment_that_accepts_broken_bindings_is_recorded_with_them() {
    let plant = plant("audit-accept", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer) = project_deploy(
        &plant.running.base,
        json!({ "accept_broken_bindings": true }),
    );
    assert_eq!(status, 200, "{answer}");
    let records = records_until(&plant, &["deploy", "hmi.deploy"], |records| {
        !records.is_empty()
    });
    let deploy = only(&records, "deploy", true);
    assert_eq!(deploy["who"], json!("administrator"));
    assert_eq!(deploy["outcome"], json!("installed"));
    assert_eq!(deploy["reason"], Value::Null);
    assert_eq!(deploy["restart"], Value::Null);
    assert_eq!(deploy["hmi"], Value::Null);
    assert_breaks_the_level(&deploy["accepted_broken_bindings"]);
    assert_eq!(deploy["accepted_broken_bindings"], answer["broken"]);
    assert_eq!(deploy["written"], answer["written"]);
    assert_eq!(
        records.len(),
        1,
        "a deployment without a bundle: {records:?}"
    );
}

/// Catches a bundle that a deployment brings and activates without the HMI's record (G409), and a
/// deployment record that does not name it.
#[test]
fn a_bundle_that_a_deployment_brings_is_recorded_as_the_administrators_hmi_deploy() {
    let plant = plant("audit-with-hmi", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let updated = bundle("Updated", "Main.Height");
    let (status, answer) = project_deploy(&plant.running.base, json!({ "hmi": updated.to_json() }));
    assert_eq!(status, 200, "{answer}");
    let records = records_until(&plant, &["deploy", "hmi.deploy"], |records| {
        records.len() == 2
    });
    let deploy = only(&records, "deploy", true);
    assert_eq!(deploy["outcome"], json!("installed"));
    assert_eq!(deploy["hmi"], json!(updated.short_version()));
    assert_eq!(deploy["accepted_broken_bindings"], json!([]));
    let hmi = only(&records, "hmi.deploy", true);
    assert_eq!(hmi["who"], json!("administrator"));
    assert_eq!(hmi["outcome"], json!("activated"));
    assert_eq!(hmi["version"], json!(updated.short_version()));
    assert_eq!(
        hmi["previous"],
        json!(bundle("First", "Main.Level").short_version())
    );
}

/// Catches a refused deployment that leaves no record, a record whose reason is not the answer's,
/// and a refused deployment's bundle that leaves no HMI record.
#[test]
fn a_refused_deployment_is_recorded_with_the_reason_that_its_answer_gives() {
    let plant = plant("audit-refused", WebAuthMode::Local, None);
    let base = plant.running.base.as_str();
    // While the program runs, a deployment is refused once the bindings are accepted
    // (specification 34 §11.2).
    let (_, running) = project_deploy(base, json!({ "accept_broken_bindings": true }));
    stop_program(&plant.running);
    // A refused deployment that asks for a restart restarts nothing, and its record names the restart.
    let (status, breaks) = project_deploy(base, json!({ "restart": "warm" }));
    assert_eq!(status, 409, "{breaks}");
    let unfit = bundle("Unfit", "Main.Level");
    let (status, unfitting) = project_deploy(base, json!({ "hmi": unfit.to_json() }));
    assert_eq!(status, 422, "{unfitting}");
    let records = records_until(&plant, &["deploy", "hmi.deploy"], |records| {
        records.len() == 4
    });
    let deploys: Vec<_> = records
        .iter()
        .filter(|record| record.request_type == "deploy")
        .map(|record| {
            let details = record.details.clone().expect("the record's details");
            let facts = [
                "outcome",
                "reason",
                "hmi",
                "accepted_broken_bindings",
                "written",
                "restart",
            ]
            .map(|fact| details[fact].clone());
            (record.ok, facts)
        })
        .collect();
    let refused = |answer: &Value, hmi: Value, restart: Value| {
        let reason = answer["error"].clone();
        let facts = [json!("refused"), reason, hmi, json!([]), json!([]), restart];
        (false, facts)
    };
    assert_eq!(
        deploys,
        vec![
            refused(&running, Value::Null, Value::Null),
            refused(&breaks, Value::Null, json!("warm")),
            refused(&unfitting, json!(unfit.short_version()), Value::Null),
        ]
    );
    assert!(running["error"].is_string(), "{running}");
    let hmi = only(&records, "hmi.deploy", false);
    assert_eq!(hmi["who"], json!("administrator"));
    assert_eq!(hmi["outcome"], json!("refused"));
    assert_eq!(hmi["version"], json!(unfit.short_version()));
    assert_eq!(hmi["reason"], unfitting["error"]);
    assert_eq!(
        hmi["active"],
        json!(bundle("First", "Main.Level").short_version())
    );
}

/// Catches a check, which changes nothing, that is recorded as a deployment.
#[test]
fn the_check_of_a_deployment_writes_no_record() {
    let plant = plant("audit-check", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let body = json!({
        "program_tpi_b64": image_of(RENAMED),
        "sources": [{ "path": "src/main.st", "content": RENAMED }],
        "accept_broken_bindings": true,
    });
    let (status, checked, _) = post(&plant.running.base, "/api/deploy/check", body, &[]);
    assert_eq!((status, &checked), (200, &json!({ "ok": true })));
    let (status, answer) = project_deploy(
        &plant.running.base,
        json!({ "accept_broken_bindings": true }),
    );
    assert_eq!(status, 200, "{answer}");
    // A record of the check would come first, as the check was answered first. The deployment's
    // record is the one that names the files it wrote, which a check never does.
    let records = records_until(&plant, &["deploy", "hmi.deploy"], |records| {
        records.iter().any(|record| {
            record.details.as_ref().is_some_and(|details| {
                details["written"]
                    .as_array()
                    .is_some_and(|written| !written.is_empty())
            })
        })
    });
    assert_eq!(records.len(), 1, "only the deployment: {records:?}");
}

/// Catches a rollback that leaves no record (G409), and a record whose reason is not the answer's.
#[test]
fn a_refused_rollback_is_recorded_with_the_reason_that_its_answer_gives() {
    let plant = plant("audit-rollback-refused", WebAuthMode::Local, None);
    let base = plant.running.base.as_str();
    let (_, running, _) = post(base, "/api/rollback", json!({}), &[]);
    stop_program(&plant.running);
    // The plant's project is no program store's `current` link, so there is nothing to go back to.
    let (_, unstored, _) = post(base, "/api/rollback", json!({}), &[]);
    let records = records_until(&plant, &["rollback"], |records| records.len() == 2);
    let facts: Vec<_> = records
        .iter()
        .map(|record| {
            let details = record.details.clone().expect("the record's details");
            let facts = ["who", "outcome", "reason", "current", "previous"]
                .map(|fact| details[fact].clone());
            (record.ok, facts)
        })
        .collect();
    let refused = |answer: &Value| {
        let facts = [
            json!("administrator"),
            json!("refused"),
            answer["error"].clone(),
            Value::Null,
            Value::Null,
        ];
        (false, facts)
    };
    assert_eq!(facts, vec![refused(&running), refused(&unstored)]);
    assert!(running["error"].is_string() && unstored["error"].is_string());
}

/// Catches a rollback that changes the links and is recorded as refused, or without the
/// deployments that it selects. A program store keeps its deployments behind symbolic links.
#[cfg(unix)]
#[test]
fn a_rollback_is_recorded_with_the_deployments_that_it_selects() {
    let store = project("audit-rollback-store", &[]);
    let bundles = store.join("bundles");
    for name in ["first", "second"] {
        let folder = bundles.join(name);
        std::fs::create_dir_all(&folder).expect("a deployment");
        std::fs::write(folder.join("runtime.toml"), RUNTIME_TOML).expect("runtime.toml");
        std::fs::write(folder.join("io.toml"), IO_TOML).expect("io.toml");
        bundle("First", "Main.Level")
            .write(&folder)
            .expect("the deployment's HMI");
    }
    std::os::unix::fs::symlink(bundles.join("second"), store.join("current")).expect("current");
    std::os::unix::fs::symlink(bundles.join("first"), store.join("previous")).expect("previous");
    let (audit_tx, audit) = mpsc::channel();
    let plant = Plant {
        running: start_with(
            &store.join("current"),
            WebAuthMode::Local,
            None,
            HmiAccessConfig::default(),
            PROGRAM,
            Some(audit_tx),
        ),
        root: store.clone(),
        audit,
    };
    stop_program(&plant.running);
    let (status, answer, _) = post(&plant.running.base, "/api/rollback", json!({}), &[]);
    assert_eq!((status, &answer["ok"]), (200, &json!(true)), "{answer}");
    assert!(
        answer["current"]
            .as_str()
            .is_some_and(|current| current.ends_with("first")),
        "the rollback selects the previous deployment: {answer}"
    );
    let records = records_until(&plant, &["rollback"], |records| !records.is_empty());
    let rollback = only(&records, "rollback", true);
    assert_eq!(rollback["who"], json!("administrator"));
    assert_eq!(rollback["outcome"], json!("rolled_back"));
    assert_eq!(rollback["reason"], Value::Null);
    assert_eq!(rollback["current"], answer["current"]);
    assert_eq!(rollback["previous"], answer["previous"]);
}
