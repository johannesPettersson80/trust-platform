//! The simulation tutorials as their READMEs write them: tutorial 09 (a program on simulated I/O
//! in a simulation), and tutorial 18 (simulation with `simulation.toml`), its project's schedule on
//! the simulation clock, which `trust-runtime simulate` moves, and its Try-its.

use std::path::Path;

use super::runtime_process::hold_for;
use super::simulator_support::Simulator;
use super::*;
use serde_json::{json, Value};

/// The README of tutorial `folder`.
fn tutorial_readme(folder: &str) -> String {
    std::fs::read_to_string(repo_root().join(format!("examples/tutorials/{folder}/README.md")))
        .expect("a tutorial's README")
}

/// Tutorial 13's files with tutorial 18's in their place, and tutorial 18's `simulation.toml`.
fn tutorial_18_files() -> Vec<(String, String)> {
    let mut files = here_documents(&tutorial_readme("13_project_bootstrap_zero_to_first_app"));
    for (file, text) in here_documents(&tutorial_readme("18_simulation_toml_fault_injection")) {
        match files.iter_mut().find(|(existing, _)| *existing == file) {
            Some(entry) => entry.1 = text,
            None => files.push((file, text)),
        }
    }
    files
}

/// Writes `files` into a new project folder and builds it as step 2 does.
fn built_project(files: &[(String, String)]) -> PathBuf {
    let project = trust_test_support::unique_temp_path("tutorial-18");
    for (file, text) in files {
        let path = project.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(&path, text).expect("the file");
    }
    let built = trust_runtime_command()
        .args(["build", "--project", ".", "--sources", "src"])
        .current_dir(&project)
        .output()
        .expect("run trust-runtime build");
    assert!(
        built.status.success(),
        "step 2's build: {}",
        describe(&built)
    );
    project
}

/// Advances the simulator's clock by `ms` milliseconds and gives the advance's answer.
fn advance(simulator: &mut Simulator, id: u64, ms: u64) -> Value {
    simulator.request(
        id,
        "simulator.advance",
        json!({ "duration_ns": ms * 1_000_000 }),
    )
}

/// `StartCmd`, `LampFeedback` and `LampOut`, as the last completed scan left them.
fn lamp(simulator: &mut Simulator, id: u64) -> Value {
    let read = simulator.request(
        id,
        "variables.read",
        json!({ "paths": ["P1.StartCmd", "P1.LampFeedback", "P1.LampOut"] }),
    );
    Value::Array(
        read["values"]
            .as_array()
            .expect("the values")
            .iter()
            .map(|value| value["value"].clone())
            .collect(),
    )
}

#[test]
fn tutorial_18_runs_its_schedule_on_the_simulation_clock() {
    // examples/tutorials/18_simulation_toml_fault_injection/README.md, steps 3 to 6 (specification
    // 11 §6.9.4: the disturbances and coupling effects that are due are written before a cycle,
    // the couplings queue a changed output for their delay after it, and a fault disturbance faults
    // the runtime at its due time; §6.8.1, the simulator's clock, which only the test moves). The
    // start button is pressed at 5 s and released at 15 s, and the coupling feeds LampOut back to
    // LampFeedback 3 s later: [StartCmd, LampFeedback, LampOut] read [TRUE, FALSE, TRUE] at 6.5 s,
    // all TRUE at 9 s, [FALSE, TRUE, FALSE] at 16.5 s and all FALSE at 19.5 s. The advance towards
    // 26.5 s ends at the cycle of 25 s with the fault `lamp circuit open`. Catches a coupling that
    // ignores its delay, a disturbance at the wrong time, and a fault disturbance that does nothing.
    let project = built_project(&tutorial_18_files());
    let mut simulator = Simulator::start(&project);
    advance(&mut simulator, 1, 6_500);
    assert_eq!(lamp(&mut simulator, 2), json!([true, false, true]), "6.5 s");
    advance(&mut simulator, 3, 2_500);
    assert_eq!(lamp(&mut simulator, 4), json!([true, true, true]), "9 s");
    advance(&mut simulator, 5, 7_500);
    assert_eq!(
        lamp(&mut simulator, 6),
        json!([false, true, false]),
        "16.5 s"
    );
    advance(&mut simulator, 7, 3_000);
    assert_eq!(
        lamp(&mut simulator, 8),
        json!([false, false, false]),
        "19.5 s"
    );
    let faulted = advance(&mut simulator, 9, 7_000);
    drop(simulator);
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(faulted["state"], json!("faulted"), "{faulted}");
    assert_eq!(faulted["time_ns"], json!(25_000_000_000u64), "{faulted}");
    assert_eq!(
        faulted["fault"]["error"],
        json!("simulation fault 'lamp circuit open'"),
        "{faulted}"
    );
}

#[test]
fn tutorial_18_try_its_report_the_mode_and_refuse_an_unknown_kind() {
    // The README's Try-its (specification 11, the launch's simulation selection: the file's
    // `enabled` is authoritative unless `--simulation` turns it on; §6.9.4.1: unknown kinds are
    // rejected): with `enabled = false` the runtime reports `simulation.enabled` false, with
    // `--simulation` it reports the simulation mode and its warning; `kind = "dropout"` is refused
    // by `validate` with the README's error. Catches a file whose `enabled = false` is ignored, a
    // `--simulation` that does not turn the model on, and an unknown kind accepted.
    let readme = tutorial_readme("18_simulation_toml_fault_injection");
    let files = tutorial_18_files();
    let disabled: Vec<(String, String)> = files
        .iter()
        .map(|(file, text)| {
            let text = if file == "simulation.toml" {
                text.replace("enabled = true", "enabled = false")
            } else {
                text.clone()
            };
            (file.clone(), text)
        })
        .collect();
    let production = ExampleRuntime::written("tutorial-18-disabled", disabled.clone()).start();
    let config = production.ctl_result(&["config-get"]);
    assert_eq!(config["simulation.enabled"], json!(false), "{config}");
    drop(production);
    let simulated = ExampleRuntime::written("tutorial-18-simulation", disabled)
        .play_arg("--simulation")
        .start();
    let config = simulated.ctl_result(&["config-get"]);
    assert_eq!(config["simulation.mode"], json!("simulation"), "{config}");
    assert_eq!(
        config["simulation.warning"],
        json!("Simulation mode active (time scale x1). Not for live hardware."),
        "{config}"
    );
    assert!(
        readme.contains("\"simulation.enabled\":false")
            && readme.contains("Simulation mode active (time scale x1). Not for live hardware."),
        "the README quotes both reports"
    );
    drop(simulated);

    let expected = "Error: invalid config 'unsupported disturbance kind 'dropout''";
    let dropout: Vec<(String, String)> = files
        .into_iter()
        .map(|(file, text)| {
            let text = if file == "simulation.toml" {
                text.replace("kind = \"fault\"", "kind = \"dropout\"")
            } else {
                text
            };
            (file, text)
        })
        .collect();
    let project = built_project(&dropout);
    let refused = trust_runtime_command()
        .args(["validate", "--project", "."])
        .current_dir(&project)
        .output()
        .expect("run trust-runtime validate");
    let _ = std::fs::remove_dir_all(&project);
    assert!(readme.contains(expected), "the README quotes `{expected}`");
    assert!(!refused.status.success(), "the unknown kind is refused");
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains(expected),
        "validate's error: {}",
        describe(&refused)
    );
}

/// Tutorial 09's example, `examples/tutorials/09_simulation_coupling`.
const TUTORIAL_09: &str = "tutorials/09_simulation_coupling";

/// Writes the raw level `level` to `%IW0` as the README does, and waits until a scan has taken it.
fn write_level(runtime: &Runtime, level: u16) {
    runtime.ctl_ok(&["io-write", "%IW0", &level.to_string()]);
    let word = format!("Word({level})");
    runtime.wait_until(
        STEP,
        &format!("the level {level} in the input image"),
        || {
            runtime
                .snapshot()
                .is_some_and(|snapshot| snapshot.text("%IW0") == word)
        },
    );
}

/// The `scan=` and `time_ns=` of the header that `ctl read` prints first.
fn read_header(runtime: &Runtime) -> (u64, u64) {
    let printed = runtime.ctl_ok(&["read", "P1.TankLevelRaw"]);
    let header = printed.lines().next().unwrap_or_default();
    let field = |key: &str| -> u64 {
        header
            .split_whitespace()
            .find_map(|part| part.strip_prefix(key))
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| panic!("no {key} in the header `{header}`"))
    };
    (field("scan="), field("time_ns="))
}

/// Tutorial 18's files with `seed = "random"` in place of `seed = 42`, as its Try-it writes it.
fn tutorial_18_random_seed_files() -> Vec<(String, String)> {
    tutorial_18_files()
        .into_iter()
        .map(|(file, text)| {
            let text = if file == "simulation.toml" {
                text.replace("seed = 42", "seed = \"random\"")
            } else {
                text
            };
            (file, text)
        })
        .collect()
}

/// The request `plant.status` with the ID `id` for the project at `project`, which the plant
/// contract names by the SHA-256 of its canonical path.
fn plant_status(id: u64, project: &Path) -> Value {
    use sha2::Digest as _;
    let canonical = std::fs::canonicalize(project).expect("the project's canonical path");
    let digest = sha2::Sha256::digest(canonical.to_string_lossy().as_bytes());
    json!({
        "id": id,
        "type": "plant.status",
        "params": {
            "contract": "trust.plant",
            "schema_version": 1,
            "project_id": format!("project:sha256:{}", super::simulator_support::hex(&digest)),
        },
    })
}

/// The `effective_seed` of a `plant.status` answer: a decimal 64-bit integer, never the word
/// `random`.
fn effective_seed(status: &Value) -> String {
    let seed = status["result"]["effective_seed"]
        .as_str()
        .unwrap_or_else(|| panic!("an effective seed: {status}"));
    assert!(seed.parse::<u64>().is_ok(), "{status}");
    seed.to_string()
}

/// The lines of `log` whose `event` is `simulation_seed`.
fn seed_lines(log: &str) -> Vec<Value> {
    log.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|line| line["event"] == json!("simulation_seed"))
        .collect()
}

#[test]
fn tutorial_18_try_it_a_run_logs_the_seed_that_a_random_seed_chose() {
    // The README's Try-it (specification 46 §3.1: before the first PLC cycle, the runtime exposes
    // and logs the effective seed that `seed = "random"` chose, at each activation): `trust-runtime
    // run` logs one line `simulation_seed` at `info`, whose `effective_seed` is the seed that its
    // plant status reports; a shutdown and a cold restart load the program again, whose simulation
    // chose a new seed, and log a second line with it. Catches no such line (checklist G610), the
    // word `random` in it, a seed that is not the one that the simulation draws from, or a reload
    // that logs nothing, so that the run after it could not be replayed.
    let readme = tutorial_readme("18_simulation_toml_fault_injection");
    assert!(
        readme.contains("Set `seed = \"random\"`") && readme.contains("`simulation_seed`"),
        "the README's Try-it names the line"
    );
    let runtime =
        ExampleRuntime::written("tutorial-18-random-seed", tutorial_18_random_seed_files()).start();
    let seed = effective_seed(&runtime.control_request(plant_status(1, runtime.project())));
    let logged: Vec<Value> = runtime
        .logged_events()
        .into_iter()
        .filter(|line| line["event"] == json!("simulation_seed"))
        .collect();
    assert_eq!(logged.len(), 1, "{}", runtime.diagnostics());
    assert_eq!(logged[0]["level"], json!("info"), "{}", logged[0]);
    assert_eq!(
        logged[0]["data"],
        json!({"effective_seed": seed}),
        "{}",
        logged[0]
    );

    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(STEP, "the stopped program", || {
        runtime.status().state == "stopped"
    });
    runtime.ctl_ok(&["restart", "cold"]);
    runtime.wait_until(STEP, "the reloaded program", || {
        runtime.status().state == "running"
    });
    let reloaded = effective_seed(&runtime.control_request(plant_status(2, runtime.project())));
    assert_ne!(reloaded, seed, "the reload chose a new seed");
    let logged: Vec<Value> = runtime
        .logged_events()
        .into_iter()
        .filter(|line| line["event"] == json!("simulation_seed"))
        .map(|line| line["data"].clone())
        .collect();
    assert_eq!(
        logged,
        [
            json!({"effective_seed": seed}),
            json!({"effective_seed": reloaded})
        ],
        "{}",
        runtime.diagnostics()
    );
}

#[test]
fn tutorial_18_try_it_the_simulator_logs_its_seed_on_its_standard_error() {
    // The README's Try-it for `trust-runtime simulate` (specification 11 §6.8.1: its standard output
    // carries only its answers and its log goes to its standard error; specification 46 §3.1): its
    // standard error has one line `simulation_seed` with the seed that its plant status reports.
    // Catches no such line (checklist G610), or the line on standard output, where the test would
    // read it in place of the answer to its request.
    let project = built_project(&tutorial_18_random_seed_files());
    let mut simulator = Simulator::start_logging(&project);
    let status = simulator.call(&plant_status(1, &project));
    assert_eq!(
        status["id"],
        json!(1),
        "the first line answers the request: {status}"
    );
    let seed = effective_seed(&status);
    drop(simulator.input.take());
    let mut log = String::new();
    std::io::Read::read_to_string(
        &mut simulator
            .child
            .stderr
            .take()
            .expect("the simulator's standard error"),
        &mut log,
    )
    .expect("read the simulator's log");
    let ended = simulator.child.wait().expect("the simulator ends");
    let _ = std::fs::remove_dir_all(&project);
    assert!(ended.success(), "{ended}\n{log}");
    let logged = seed_lines(&log);
    assert_eq!(logged.len(), 1, "{log}");
    assert_eq!(logged[0]["data"], json!({"effective_seed": seed}), "{log}");
}

#[test]
fn tutorial_09_raises_its_alarm_at_500_and_a_stop_drives_the_safe_state_as_its_readme_writes_it() {
    // examples/tutorials/09_simulation_coupling/README.md, steps 4 to 8. simulation.toml makes the
    // run a simulation: `config-get` reports `simulation.enabled` true, the mode `simulation` and
    // the warning (specification 11, the launch's simulation selection), and its time moves by
    // exactly one cycle, 100 ms, at each scan (specification 46 §6.1 item 1), so a read's header
    // names the scan times 100,000,000 ns. `HighLevelAlarm := WORD_TO_UINT(TankLevelRaw) >= 500`
    // keeps `%QX0.0` off at 300 and 499 and sets it at 500. A stop drives `%QX0.0` to the safe value
    // FALSE of io.toml and marks the snapshot `"safe_state": true`, while the variable keeps the last
    // scan's TRUE (specification 11, the safe state). Catches a limit off by one (`> 500`), a
    // project that no longer runs as a simulation, a simulation time read from the wall clock, and
    // a stop that leaves the output as the last scan drove it.
    let runtime = ExampleRuntime::new(TUTORIAL_09).start();
    runtime.wait_for_snapshot(STEP, "the first scan", |_| true);

    let settings = runtime.ctl_result(&["config-get"]);
    assert_eq!(settings["simulation.enabled"], json!(true), "{settings}");
    assert_eq!(
        settings["simulation.mode"],
        json!("simulation"),
        "{settings}"
    );
    assert_eq!(settings["simulation.time_scale"], json!(1), "{settings}");
    assert_eq!(
        settings["simulation.warning"],
        json!("Simulation mode active (time scale x1). Not for live hardware."),
        "{settings}"
    );
    let (scan, time_ns) = read_header(&runtime);
    assert_eq!(
        time_ns,
        scan * 100_000_000,
        "the simulation's time is the scan times the 100 ms cycle"
    );

    for (level, alarm) in [(300, false), (499, false), (500, true)] {
        write_level(&runtime, level);
        holds(
            &runtime,
            &[("%QX0.0", alarm)],
            &format!("the alarm at {level}"),
        );
        assert_eq!(variable(&runtime, "P1.TankLevelRaw"), level.to_string());
        assert_eq!(variable(&runtime, "P1.HighLevelAlarm"), alarm.to_string());
    }

    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(STEP, "the stopped program", || {
        runtime.status().state == "stopped"
    });
    let image = runtime.ctl_result(&["io-read"]);
    let snapshot = &image["snapshot"];
    assert_eq!(snapshot["safe_state"], json!(true), "{image}");
    let alarm_output = snapshot["outputs"]
        .as_array()
        .and_then(|outputs| outputs.iter().find(|entry| entry["address"] == "%QX0.0"))
        .unwrap_or_else(|| panic!("%QX0.0 in the image: {image}"));
    assert_eq!(alarm_output["value"], json!("Bool(false)"), "{image}");
    assert_eq!(
        variable(&runtime, "P1.HighLevelAlarm"),
        "true",
        "the variable keeps the last scan's value"
    );
}

#[test]
fn tutorial_09_try_it_a_force_wins_over_a_write_and_its_release_keeps_the_forced_level() {
    // The README's first Try-it (specification 11: an accepted write applies at the scan boundary
    // before the forces, so a force on the same address wins; a release writes no replacement
    // value): `io-force %IW0 300` turns the alarm off, a write of 700 leaves the level at 300 while
    // the force holds, `io-unforce %IW0` releases it and the simulated driver, which has no level of
    // its own, keeps 300; a write of 700 then sets the alarm. Catches a write that overrides a
    // force, a release that brings back the value written while forced, and a release that leaves
    // the input forced.
    let runtime = ExampleRuntime::new(TUTORIAL_09).start();
    runtime.wait_for_snapshot(STEP, "the first scan", |_| true);
    runtime.ctl_ok(&["io-force", "%IW0", "300"]);
    runtime.wait_until(STEP, "the forced level", || {
        runtime
            .snapshot()
            .is_some_and(|snapshot| snapshot.forced("%IW0") && snapshot.text("%IW0") == "Word(300)")
    });
    holds(&runtime, &[("%QX0.0", false)], "the alarm under the force");

    runtime.ctl_ok(&["io-write", "%IW0", "700"]);
    hold_for(Duration::from_millis(500));
    let forced = runtime.snapshot().expect("a snapshot");
    assert_eq!(
        forced.text("%IW0"),
        "Word(300)",
        "the force wins over the write"
    );
    assert_eq!(forced.text("%QX0.0"), "Bool(false)");

    runtime.ctl_ok(&["io-unforce", "%IW0"]);
    runtime.wait_until(STEP, "the released input", || {
        runtime
            .snapshot()
            .is_some_and(|snapshot| !snapshot.forced("%IW0"))
    });
    hold_for(Duration::from_millis(500));
    let released = runtime.snapshot().expect("a snapshot");
    assert_eq!(
        released.text("%IW0"),
        "Word(300)",
        "the release keeps the forced level"
    );
    assert_eq!(released.text("%QX0.0"), "Bool(false)");

    write_level(&runtime, 700);
    holds(&runtime, &[("%QX0.0", true)], "the alarm at 700");
}

#[test]
fn tutorial_09_try_it_a_warning_at_400_comes_on_before_the_alarm() {
    // The README's second Try-it: `HighLevelWarning := WORD_TO_UINT(TankLevelRaw) >= 400` at
    // `%QX0.1` sets neither output at 350, the warning only at 450 and both at 550. At a stop only
    // `%QX0.0`, which io.toml names, takes a safe value; `%QX0.1` keeps the last scan's TRUE, as the
    // README warns. Catches edits that do not build as the README words them, a warning bound to
    // the wrong output, and a safe state that drives outputs io.toml does not name.
    let runtime = ExampleRuntime::new(TUTORIAL_09)
        .edit_source(
            "src/main.st",
            "    HighLevelAlarm : BOOL;\n",
            "    HighLevelAlarm : BOOL;\n    HighLevelWarning : BOOL;\n",
        )
        .edit_source(
            "src/main.st",
            "HighLevelAlarm := WORD_TO_UINT(TankLevelRaw) >= 500;",
            "HighLevelWarning := WORD_TO_UINT(TankLevelRaw) >= 400;\nHighLevelAlarm := WORD_TO_UINT(TankLevelRaw) >= 500;",
        )
        .edit_source(
            "src/main.st",
            "    P1.HighLevelAlarm AT %QX0.0 : BOOL;\n",
            "    P1.HighLevelAlarm AT %QX0.0 : BOOL;\n    P1.HighLevelWarning AT %QX0.1 : BOOL;\n",
        )
        .start();
    runtime.wait_for_snapshot(STEP, "the first scan", |_| true);
    for (level, warning, alarm) in [(350, false, false), (450, true, false), (550, true, true)] {
        write_level(&runtime, level);
        holds(
            &runtime,
            &[("%QX0.1", warning), ("%QX0.0", alarm)],
            &format!("the warning and the alarm at {level}"),
        );
    }

    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(STEP, "the stopped program", || {
        runtime.status().state == "stopped"
    });
    let image = runtime.ctl_result(&["io-read"]);
    let value = |address: &str| {
        image["snapshot"]["outputs"]
            .as_array()
            .and_then(|outputs| outputs.iter().find(|entry| entry["address"] == address))
            .map(|entry| entry["value"].clone())
            .unwrap_or_else(|| panic!("{address} in the image: {image}"))
    };
    assert_eq!(
        value("%QX0.0"),
        json!("Bool(false)"),
        "the named output's safe value"
    );
    assert_eq!(
        value("%QX0.1"),
        json!("Bool(true)"),
        "an output io.toml does not name keeps the last scan's value"
    );
}
