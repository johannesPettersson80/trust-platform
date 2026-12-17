//! An online change on a computer becomes the installed program (specification 34 §11.3 and
//! STATE-08): the runtime installs the committed change through its program store, the reply names
//! the program as `program.active` then reports it, and a stop followed by a `restart` runs the
//! changed program, not the one installed before the change.

use super::*;

/// Give both files settings that differ from the `info` level and simulated driver of the
/// project that builds the changed program, so replacing either file is visible.
fn project_with_own_configuration() -> ExampleRuntime {
    ExampleRuntime::new(EXAMPLE)
        .edit_source("runtime.toml", "level = \"info\"", "level = \"warn\"")
        .edit_source("io.toml", "driver = \"simulated\"", "driver = \"loopback\"")
}

/// Changes the running program of `runtime` to `program` with `bytecode.reload`, sent as request
/// `id`. Read through `current` again after the reply when the project is a store.
fn change_online(runtime: &Runtime, id: u64, program: &[u8]) -> Value {
    let read = |name: &str| fs::read(runtime.project().join(name)).expect("project configuration");
    let before = ["runtime.toml", "io.toml"].map(|name| (name, read(name)));
    let bytes = base64::engine::general_purpose::STANDARD.encode(program);
    let reply = runtime
        .control_request(json!({"id": id, "type": "bytecode.reload", "params": {"bytes": bytes}}));
    let result = result_of(&reply).clone();
    assert_eq!(result["status"], json!("reloaded"), "{result}");
    for (name, original) in before {
        assert!(read(name) == original, "the online change replaced {name}");
    }
    result
}

/// Specification 34 §11.3 installs the program alone. Catches an online change that replaces
/// either configuration file in a plain project folder or leaves the old program for restart.
#[test]
fn an_online_change_is_the_program_that_a_restart_runs() {
    // The example climbs `%MW0` by one in each scan; the change climbs it by two. The reply's
    // `installed` is the changed program's identity, worked out from its bytes, and in a project
    // folder that is no store its sequence is 0, as `program.install` gives there (§11.2). Wrong
    // behaviour: the change is held in memory only, so the restart after the stop runs the program
    // that climbs by one again, `program.active` still reports the program before the change, or
    // the reply names no installed program.
    let runtime = project_with_own_configuration().start();
    let before = run_until_the_counter_is_high(&runtime);
    let step_two = step_two_program();

    let changed = change_online(&runtime, 30, &step_two.program);

    let sha256 = hex(&Sha256::digest(&step_two.program));
    assert_eq!(
        changed["installed"],
        json!({"sequence": 0, "program_sha256": sha256, "bytes": step_two.program.len()}),
        "the reply names the installed program"
    );
    let active = runtime.control_request(json!({"id": 31, "type": "program.active"}));
    let active = &result_of(&active)["active"];
    assert_eq!(active["program_sha256"], json!(sha256));
    assert_eq!(active["sequence"], json!(0));
    assert_climbs_by(&runtime, before, 2);

    let before_stop = run_until_the_counter_is_high(&runtime);
    stop_the_program(&runtime);
    start_the_program(&runtime);
    assert_climbs_by(&runtime, before_stop, 2);
}

/// Specification 34 §§11.2 and 11.3 keep the configuration in the new bundle. Catches replacing
/// either file when `current` moves, or overwriting the old bundle instead of keeping it.
#[cfg(unix)]
#[test]
fn an_online_change_in_a_store_is_its_next_bundle() {
    // A store installs the change as a new bundle: `current` moves to it with sequence 1, and
    // `previous` keeps the bundle that ran before the change, sequence 0 (§11.2). Wrong behaviour:
    // the change is written over the running bundle, which leaves nothing to roll back to, or the
    // store is left as it was.
    let runtime = project_with_own_configuration().store().start();
    let first_bundle = fs::read_link(runtime.project()).expect("current is a link");
    let step_two = step_two_program();

    let changed = change_online(&runtime, 30, &step_two.program);

    assert_eq!(changed["installed"]["sequence"], json!(1));
    let second_bundle = fs::read_link(runtime.project()).expect("current is still a link");
    assert_ne!(
        second_bundle, first_bundle,
        "current names the change's bundle"
    );
    let active = runtime.control_request(json!({"id": 31, "type": "program.active"}));
    let active = result_of(&active);
    assert_eq!(active["active"]["sequence"], json!(1));
    assert_eq!(
        active["active"]["program_sha256"],
        json!(hex(&Sha256::digest(&step_two.program)))
    );
    assert_eq!(active["previous"]["sequence"], json!(0));
}
