//! Specification 39 §16.4 item 6: the check that an installation through the control protocol
//! asks. It is empty until the web server serves the HMI; served, it lists the bindings that the
//! new program breaks against the running one, none of the problems the bundle has already, and
//! none while no program runs.

use std::sync::Arc;

use super::*;
use crate::hmi::binding_checks::running_tests::running;
use crate::hmi::binding_checks::RunningProgram;

const RUNNING: &str = "PROGRAM Main\nVAR\n    Level : REAL;\nEND_VAR\nEND_PROGRAM\n";
const RENAMED: &str = "PROGRAM Main\nVAR\n    Height : REAL;\nEND_VAR\nEND_PROGRAM\n";

/// A page whose one value shows `path`, bound on line 11.
fn page(path: &str) -> Vec<u8> {
    format!(
        "format = 1\ntitle = \"Page\"\n\n[[object]]\nid = \"level\"\ntype = \"value\"\nat = [0, 0]\nsize = [160, 48]\n\n[object.bind]\nvalue = \"{path}\"\n"
    )
    .into_bytes()
}

/// A store whose active bundle binds `Main.Level` on its overview page, and on another page
/// `Main.Gone`, which no program here has.
fn store(name: &str) -> Arc<BundleStore> {
    let root = trust_test_support::unique_temp_path(&format!("trust-hmi-program-change-{name}"));
    std::fs::create_dir_all(&root).expect("a folder");
    HmiBundle {
        files: [
            (
                "hmi/screen.toml".to_string(),
                b"format = 1\nsize = [1280, 720]\ntheme = \"dark\"\nsymbols = \"flat\"\n".to_vec(),
            ),
            ("hmi/pages/overview.toml".to_string(), page("Main.Level")),
            ("hmi/pages/gone.toml".to_string(), page("Main.Gone")),
        ]
        .into_iter()
        .collect(),
    }
    .write(&root)
    .expect("the active bundle");
    Arc::new(BundleStore::new(root))
}

/// A runtime whose web server is off serves no HMI, so the check finds nothing to break. Catches
/// a check that refuses installations into such a runtime, or fails because nothing is served.
#[test]
fn no_installation_is_checked_until_the_web_server_serves_the_hmi() {
    let (_runs, running_image) = running(RUNNING);
    let (_renamed, renamed) = running(RENAMED);
    let exchange = HmiExchange::default();
    assert_eq!(
        exchange.program_change.broken(
            &RunningProgram::new(renamed.image()),
            Some(&RunningProgram::new(running_image.image()))
        ),
        Ok(Vec::new())
    );
}

/// Served, the check finds the overview's `Main.Level`, which the running program takes and the
/// renamed one lacks, and not `Main.Gone`, which neither has; the running program breaks nothing.
/// Catches a check that lists every problem of the bundle, and one that compares the new program
/// with itself.
#[test]
fn the_served_check_lists_the_bindings_the_new_program_breaks_and_no_old_problem() {
    let exchange = Arc::new(HmiExchange::default());
    serve(
        &exchange,
        store("served"),
        Arc::new(HmiAccessConfig::default()),
    );
    let (_runs, running_image) = running(RUNNING);
    let (_renamed, renamed) = running(RENAMED);
    let broken = exchange
        .program_change
        .broken(
            &RunningProgram::new(renamed.image()),
            Some(&RunningProgram::new(running_image.image())),
        )
        .expect("the check runs");
    assert_eq!(broken.len(), 1, "{broken:?}");
    assert_eq!(
        (broken[0].file.as_str(), broken[0].line),
        ("hmi/pages/overview.toml", 11)
    );
    assert!(broken[0].message.contains("Main.Level"), "{broken:?}");
    assert_eq!(
        exchange.program_change.broken(
            &RunningProgram::new(running_image.image()),
            Some(&RunningProgram::new(running_image.image()))
        ),
        Ok(Vec::new())
    );
}

/// No binding works while the runtime holds no program, so the renamed program, which lacks
/// `Main.Level`, breaks none. Catches the new program checked alone, which lists `Main.Level` and
/// `Main.Gone`.
#[test]
fn while_no_program_runs_a_new_program_breaks_no_binding() {
    let exchange = Arc::new(HmiExchange::default());
    serve(
        &exchange,
        store("no-program"),
        Arc::new(HmiAccessConfig::default()),
    );
    let (_renamed, renamed) = running(RENAMED);
    assert_eq!(
        exchange
            .program_change
            .broken(&RunningProgram::new(renamed.image()), None),
        Ok(Vec::new())
    );
}
