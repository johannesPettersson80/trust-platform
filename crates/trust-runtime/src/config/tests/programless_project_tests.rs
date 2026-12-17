//! A project folder that holds no program (specification 11 §6.8, the first bullet; specification
//! 44 NX-15): `trust-runtime run` starts it without a program, and the commands that check or copy
//! a project, which load it with `RuntimeBundle::load`, still refuse it.

use super::*;

/// A project folder of `runtime.toml` and `io.toml`, the files that an installation over SSH leaves
/// for the first deployment (specification 34 TARGET-11).
fn programless_project(prefix: &str) -> std::path::PathBuf {
    let root = unique_temp_dir(prefix);
    std::fs::write(root.join("runtime.toml"), runtime_toml()).expect("write runtime.toml");
    std::fs::write(root.join("io.toml"), io_toml()).expect("write io.toml");
    root
}

/// A project of `runtime.toml` and `io.toml` loads for a run without a program: the bundle has no
/// image, and the reason is "missing program.tpi at <path> (run `trust-runtime build` to build the
/// project)", the text that `RuntimeBundle::load` refuses the project with, which `validate`,
/// `deploy` and the registry still print. Catches a loader for a run that refuses the project, which
/// would keep the service of an installation from ever starting, one that invents an image, and a
/// `load` that stops refusing a project without a program.
#[test]
fn a_project_without_a_program_loads_for_a_run_and_load_still_refuses_it() {
    let root = programless_project("trust-runtime-config-no-program");
    let reason = format!(
        "missing program.tpi at {} (run `trust-runtime build` to build the project)",
        root.join("program.tpi").display()
    );

    let (bundle, missing) =
        RuntimeBundle::load_for_run(&root).expect("a project without a program loads for a run");
    assert_eq!(missing.as_deref(), Some(reason.as_str()));
    assert!(bundle.image.is_empty());
    assert_eq!(bundle.root, root);

    let refused = RuntimeBundle::load(&root).expect_err("load refuses a project without a program");
    assert_eq!(
        refused.to_string(),
        format!("invalid project folder '{reason}'")
    );
}

/// A project that holds only the bytecode engine's `program.stbc` gives the reason "the project
/// holds program.stbc of the bytecode engine, which this runtime does not run: rebuild the project
/// with `trust-runtime build --project <dir>`". Catches a reason of a missing image for a project
/// that holds a bytecode program, which would not tell its user to build it again.
#[test]
fn a_bytecode_project_gives_the_rebuild_reason() {
    let root = programless_project("trust-runtime-config-bytecode");
    std::fs::write(root.join("program.stbc"), b"STBC").expect("write program.stbc");
    let reason = format!(
        "the project holds program.stbc of the bytecode engine, which this runtime does not run: rebuild the project with `trust-runtime build --project {}`",
        root.display()
    );

    let (bundle, missing) = RuntimeBundle::load_for_run(&root)
        .expect("a bytecode project loads for a run without a program");
    assert_eq!(missing.as_deref(), Some(reason.as_str()));
    assert!(bundle.image.is_empty());

    let refused = RuntimeBundle::load(&root).expect_err("load refuses a bytecode project");
    assert_eq!(
        refused.to_string(),
        format!("invalid project folder '{reason}'")
    );
}

/// A project that holds `program.tpi` loads for a run with that image and no reason, as it always
/// did. Catches a loader for a run that reports a missing program for a project that has one, or
/// leaves the image empty.
#[test]
fn a_project_with_a_program_image_loads_for_a_run_with_its_image() {
    let root = programless_project("trust-runtime-config-with-program");
    std::fs::write(root.join("program.tpi"), b"image").expect("write program.tpi");

    let (bundle, missing) = RuntimeBundle::load_for_run(&root).expect("the project loads");
    assert_eq!(missing, None);
    assert_eq!(bundle.image, b"image");
    assert_eq!(
        RuntimeBundle::load(&root).expect("load takes it too").image,
        b"image"
    );
}

/// The configuration of a project without a program is read as `load` reads it: an enabled ADS
/// client without its configuration file is refused, and a folder without `runtime.toml` is no
/// project. Catches a loader for a run that skips the configuration when the program is missing,
/// which would start a runtime that cannot run the program installed later.
#[test]
fn a_project_without_a_program_is_still_refused_for_its_configuration() {
    let root = programless_project("trust-runtime-config-no-program-ads");
    std::fs::write(
        root.join("runtime.toml"),
        format!("{}\n[runtime.ads]\nenabled = true\n", runtime_toml()),
    )
    .expect("write runtime.toml");
    let error = RuntimeBundle::load_for_run(&root).expect_err("the ADS configuration is missing");
    assert!(
        error
            .to_string()
            .contains("runtime.ads.enabled=true but ADS config is missing"),
        "{error}"
    );

    let empty = unique_temp_dir("trust-runtime-config-no-runtime-toml");
    let error = RuntimeBundle::load_for_run(&empty).expect_err("a folder without runtime.toml");
    assert!(
        error.to_string().contains("missing runtime.toml"),
        "{error}"
    );
}
