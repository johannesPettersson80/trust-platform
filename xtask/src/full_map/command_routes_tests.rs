//! The full map's runtime command routes (specification 30, "Runtime command routes in the architecture map"), read against
//! the repository's own binary and policy.

use std::path::Path;

use super::*;

/// The repository: the folder above xtask's manifest.
fn repository_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lies in the repository")
}

#[test]
fn commands_without_a_module_of_their_name_route_to_the_handlers_that_run_them() {
    // Specification 30: a command without a bin module of its name is mapped by a route of the policy, and the check names the
    // file and line of the route's handler. Wrong behaviour caught: the policy routes none of the three, so the check reports
    // each as unmapped on every run (checklist G486); a route whose handler the source does not hold, which the check fails; a
    // route to a function other than the one that the binary's dispatch calls.
    let root = repository_root();
    let policy: FullMapPolicy =
        serde_json::from_str(include_str!("../../config/full_map_policy.json"))
            .expect("parse the repository's full-map policy");
    let mut map = SoftwareMap::new(root.display().to_string());
    map.runtime_cli_commands = parse_enum_variants(
        &fs::read_to_string(
            root.join("crates/trust-runtime/src/bin/trust-runtime/cli/commands.rs"),
        )
        .expect("read the runtime binary's commands"),
        "Command",
    );
    map.runtime_bin_modules = collect_runtime_bin_modules(root).expect("list the bin modules");
    map.runtime_route_handlers =
        collect_runtime_route_handlers(root, &policy).expect("find the route handlers");

    let check = check_runtime_command_and_module_ownership(&map, &policy);

    for (command, handler, file) in [
        (
            "ControlSearchWorker",
            "trust_runtime::control::search::worker_stdio",
            "crates/trust-runtime/src/control/search.rs",
        ),
        (
            "Simulate",
            "run::run_simulator",
            "crates/trust-runtime/src/bin/trust-runtime/run/runtime/simulate.rs",
        ),
        (
            "Hmi",
            "hmi_check::run_hmi_check",
            "crates/trust-runtime/src/bin/trust-runtime/hmi_check.rs",
        ),
    ] {
        let named = check
            .details
            .iter()
            .filter(|detail| detail.contains(&format!("Command::{command} ")))
            .collect::<Vec<_>>();
        assert_eq!(named.len(), 1, "Command::{command}: {:#?}", check.details);
        assert!(
            named[0].contains(&format!("handler={handler} at {file}:")),
            "Command::{command} routes to its handler: {}",
            named[0]
        );
    }
}
