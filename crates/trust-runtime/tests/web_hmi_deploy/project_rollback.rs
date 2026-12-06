//! Specification 39 §16.4 items 3, 5 and 6, and §5.9 item 1: a rollback of the project (`POST
//! /api/rollback`, specification 11) selects the previous deployment, whose folder holds the HMI
//! bundles that ran with it, so the program and its HMI come back together. The open pages then
//! learn of the bundle, and the runtime keeps the values that its trends show.

use super::program_deploy::stop_program;
use super::*;

/// An HMI whose overview, titled `title`, trends `Main.Level`, so the runtime keeps its values.
fn trended(title: &str) -> HmiBundle {
    let page = format!("format = 1\ntitle = \"{title}\"\n\n[[object]]\nid = \"trend\"\ntype = \"trend\"\nat = [0, 0]\nsize = [600, 300]\n\n[object.bind]\nlevel = \"Main.Level\"\n");
    HmiBundle {
        files: [
            ("hmi/screen.toml".to_string(), SCREEN.as_bytes().to_vec()),
            ("hmi/pages/overview.toml".to_string(), page.into_bytes()),
        ]
        .into_iter()
        .collect(),
    }
}

/// Worked by hand: the store runs the deployment `second`, whose HMI "Second" trends nothing, and
/// keeps `first`, whose HMI "First" trends `Main.Level`, as the previous one. A rollback selects
/// `first`, so the overview is "First"; a stream that was open before the rollback is told First's
/// version; and the runtime keeps `Main.Level`'s values, a history that stays empty while the
/// program is stopped, where it kept none before. Catches a rollback that the open pages never hear
/// of, and one after which the runtime keeps the trended values of the bundle that it left (until 6
/// December 2026, checklist G408, the stream told only an HMI deployment or rollback, and only they
/// shared the trended values).
#[test]
fn a_rollback_brings_back_the_hmi_that_ran_with_the_deployment() {
    let store = project("rollback-hmi-store", &[]);
    let bundles = store.join("bundles");
    let (first, second) = (trended("First"), bundle("Second", "Main.Level"));
    for (name, hmi) in [("first", &first), ("second", &second)] {
        let folder = bundles.join(name);
        std::fs::create_dir_all(&folder).expect("a deployment");
        std::fs::write(folder.join("runtime.toml"), RUNTIME_TOML).expect("runtime.toml");
        std::fs::write(folder.join("io.toml"), IO_TOML).expect("io.toml");
        hmi.write(&folder).expect("the deployment's HMI");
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
    let base = plant.running.base.clone();
    let title = || page_data(&base, &[])["page"]["model"]["title"].clone();
    let exchange = plant.running.control.resource.hmi_exchange();
    assert_eq!(title(), json!("Second"));
    assert_eq!(
        exchange.trend_samples("Main.Level", 0),
        None,
        "no trend of Second's shows Main.Level"
    );
    let mut socket = open_overview_stream(&plant);
    let shown = json!(second.short_version());
    assert_eq!(
        bundles_told(&mut socket, &shown),
        [shown],
        "named when it opens"
    );

    stop_program(&plant.running);
    let (status, answer, _) = post(&base, "/api/rollback", json!({}), &[]);
    assert_eq!((status, &answer["ok"]), (200, &json!(true)), "{answer}");
    assert!(
        answer["current"]
            .as_str()
            .is_some_and(|current| current.ends_with("first")),
        "the rollback selects the previous deployment: {answer}"
    );
    assert_eq!(title(), json!("First"), "its HMI comes back with it");
    let wanted = json!(first.short_version());
    let told = bundles_told(&mut socket, &wanted);
    assert_eq!(
        told.last(),
        Some(&wanted),
        "the open page is told: {told:?}"
    );
    assert!(
        exchange.trend_samples("Main.Level", 0).is_some(),
        "the runtime keeps the values that the trends of the HMI it rolled back to show"
    );
}
