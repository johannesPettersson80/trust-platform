//! The launch of a project folder that holds no program (specification 11 §6.8, the first bullet;
//! specification 34 STATE-08; specification 44 NX-15): `trust-runtime run` loads it as the program
//! that does nothing, with the reason it has no program, while the loader that a `restart` and
//! `simulate` use stays strict. The test of the project with a program builds it with the toolchain
//! of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use super::*;

/// A project folder that holds `runtime.toml` and `io.toml` and no sources and no program, as an
/// installation over SSH leaves it for the first deployment.
fn project_without_a_program(name: &str) -> std::path::PathBuf {
    let root = unique_temp_dir(name);
    write_project(&root, "PROGRAM Main END_PROGRAM");
    std::fs::remove_dir_all(root.join("src")).unwrap();
    root
}

/// The refusal text of the strict loader for `root`, which fails.
fn strict_refusal(root: &std::path::Path) -> String {
    match super::super::load_runtime(Some(root.to_path_buf()), None, None) {
        Ok(_) => panic!("the strict loader accepted a project without a program"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn a_launch_of_a_project_without_a_program_loads_the_program_that_does_nothing() {
    // Specification 11 §6.8, the first bullet: a project without `program.tpi` loads for a launch
    // as the program that does nothing, with the project's own configuration and the reason
    // "missing program.tpi at <path> (run `trust-runtime build` to build the project)", and no
    // sources. The loader of a `restart` is still strict, and says the same. Catches a launch
    // loader that refuses the project, which keeps the service of an installation from starting;
    // one that gives no reason or another path; and a strict loader that gives way, which would
    // start the program that does nothing again on a `restart` after the program is gone.
    let root = project_without_a_program("launch-without-program");

    let loaded = super::super::load_runtime_to_run(Some(root.clone()), None, None)
        .expect("a project without a program loads for a launch");

    let reason = format!(
        "missing program.tpi at {} (run `trust-runtime build` to build the project)",
        root.join("program.tpi").display()
    );
    assert_eq!(loaded.missing_program.as_deref(), Some(reason.as_str()));
    assert_eq!(
        loaded.bundle.as_ref().map(|bundle| bundle.root.clone()),
        Some(root.clone())
    );
    assert_eq!(
        loaded.runtime.resource_name().as_str(),
        "RESOURCE",
        "the resource keeps the name of the project's runtime.toml"
    );
    assert!(loaded.runtime.tasks().is_empty(), "no task runs");
    assert!(loaded.sources.files().is_empty());
    assert!(!loaded.ide_shell_mode);
    assert!(strict_refusal(&root).contains(&reason));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_launch_of_a_bytecode_project_loads_the_program_that_does_nothing_and_says_to_rebuild() {
    // Specification 11 §6.8 and 44 NX-15: a project that holds only the bytecode engine's
    // `program.stbc` loads for a launch without a program, as one with no image does, and its
    // reason says to build it again. Catches the reason of a missing image for a project that
    // holds a program of the engine that is gone.
    let root = project_without_a_program("launch-bytecode");
    std::fs::write(root.join("program.stbc"), b"STBC").unwrap();

    let loaded = super::super::load_runtime_to_run(Some(root.clone()), None, None)
        .expect("a bytecode project loads for a launch");

    let reason = format!(
        "the project holds program.stbc of the bytecode engine, which this runtime does not run: rebuild the project with `trust-runtime build --project {}`",
        root.display()
    );
    assert_eq!(loaded.missing_program.as_deref(), Some(reason.as_str()));
    assert!(loaded.runtime.tasks().is_empty());
    assert!(strict_refusal(&root).contains(&reason));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_launch_of_a_project_with_a_program_loads_that_program() {
    // Specification 44 §8.8, NX-15: a project with `program.tpi` starts as before. Its launch
    // loads the program image, whose global `marker` starts at 7, and reports no missing program.
    // Catches a launch loader that stands the program that does nothing in for a project that has
    // a program (the program's variable would not be there), and one that reports a reason for it.
    let source =
        "VAR_GLOBAL marker : INT := 7; END_VAR PROGRAM Main marker := marker + 1; END_PROGRAM";
    let root = unique_temp_dir("launch-with-program");
    write_project(&root, source);
    std::fs::write(
        root.join(trust_runtime::native::PROGRAM_IMAGE_FILE),
        program_image(source),
    )
    .unwrap();

    let mut loaded = super::super::load_runtime_to_run(Some(root.clone()), None, None)
        .expect("a project with a program loads for a launch");

    assert_eq!(loaded.missing_program, None);
    loaded
        .runtime
        .restart(trust_runtime::RestartMode::Cold)
        .unwrap();
    assert_eq!(loaded.runtime.read_variable("marker"), Ok(Value::Int(7)));
    std::fs::remove_dir_all(root).unwrap();
}
