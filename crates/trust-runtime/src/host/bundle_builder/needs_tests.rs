//! The build's check of what a project needs, as specification 34 §5.1.1 ("Checks before a program reaches
//! a device") and specification 52 RC-43 have it. The components are those of specification 34 Appendix H.3,
//! which the chips' files list: the ESP32-C6 drives PWM outputs, the STM32U5A9 does not. The tests need the
//! toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::path::{Path, PathBuf};

use super::super::build_program_image;
use super::*;

fn runtime(name: &str, components: &[Component]) -> Runtime {
    Runtime {
        name: name.into(),
        components: components.iter().map(|part| (*part, 1)).collect(),
    }
}

/// The text of the check's refusal; none when the project passes.
fn refused(needs: &[Need], runtimes: &[Runtime]) -> Option<String> {
    let checked = check_needs(needs, runtimes);
    checked.err().map(|error| error.to_string())
}

/// §5.1.1: a target's project may need what one of the target's runtimes implements in all. Two chips of one
/// processor, of which one drives PWM outputs and the other analog inputs: either is enough for its own,
/// no one for both, a later version than theirs is refused, and a processor of no chip file is left to the
/// device's own check. Catches a project that is refused for a chip that it is not for, one that passes
/// since each need is met somewhere, and a version that is not compared.
#[test]
fn one_runtime_of_the_target_has_to_meet_every_need() {
    let chips = [
        runtime("chip a", &[Component::Gpio, Component::Pwm]),
        runtime("chip b", &[Component::Gpio, Component::Analog]),
    ];
    let [gpio, pwm, analog] = [Component::Gpio, Component::Pwm, Component::Analog].map(Need::of);
    for needs in [&[][..], &[gpio], &[gpio, pwm], &[gpio, analog]] {
        assert_eq!(refused(needs, &chips), None);
    }
    let both = refused(&[pwm, analog], &chips).expect("refused");
    let named = "the program needs analog, which chip a does not implement";
    assert!(both.starts_with(named), "{both}");
    let later = Need { version: 2, ..gpio };
    let later = refused(&[later], &chips).expect("refused");
    assert_eq!(
        later,
        "the program needs gpio version 2, chip a implements gpio version 1"
    );
    assert_eq!(refused(&[pwm], &[]), None);
}

/// Appendix H.3: the release's runtimes for each target. A computer's holds what has landed, the board I/O
/// that macOS and Windows lack among it, since a build does not know the operating system, and no system
/// family yet; each chip's holds what its file lists; the browser's what the toolchain's list names.
/// Catches a build on a Mac that refuses a project for a Linux board, and a target that is checked
/// against another's components.
#[test]
fn each_target_has_the_runtimes_of_the_release() {
    let toolchain = Toolchain::find().expect("TRUST_TOOLCHAIN names a toolchain");
    let holds = |target| -> Vec<(String, [bool; 4])> {
        let runtimes = runtimes(target, &toolchain).expect("the runtimes");
        let asked = [
            Component::Pwm,
            Component::Gpio,
            Component::Debug,
            Component::Net,
        ];
        let holds =
            |runtime: &Runtime| asked.map(|component| runtime.components.contains(&(component, 1)));
        runtimes
            .iter()
            .map(|runtime| (runtime.name.clone(), holds(runtime)))
            .collect()
    };
    let computer = [(
        "the runtime of a computer".into(),
        [true, true, true, false],
    )];
    for target in [Target::X86_64, Target::Aarch64, Target::Armv7] {
        assert_eq!(holds(target), computer);
    }
    let c6 = (
        "the runtime of the esp32c6".into(),
        [true, true, true, false],
    );
    assert_eq!(holds(Target::Rv32imac), [c6]);
    let u5 = (
        "the runtime of the stm32u5a9".into(),
        [false, true, true, false],
    );
    assert_eq!(holds(Target::ThumbV8mMainHf), [u5]);
    let browser = (
        "the WebAssembly runtime".into(),
        [false, false, true, false],
    );
    assert_eq!(holds(Target::Wasm), [browser]);
}

/// §5.1.1: the program's code is checked like its configuration, by the needs that the record takes from the
/// image. No runtime of this release has `net`, which comes with a later step of specification 52. Catches a
/// program built without a word whose library opens a socket that no device has.
#[test]
fn what_the_programs_code_needs_is_checked_too() {
    let toolchain = Toolchain::find().expect("TRUST_TOOLCHAIN names a toolchain");
    let interface = trust_plc_abi::INTERFACE_VERSION;
    let image = crate::deployment::install::small_image(Target::X86_64, interface, false, &[]);
    let mut record = DeploymentRecord::for_image(&image, [0; 32]).expect("a record");
    let checked = |record: &DeploymentRecord| {
        let record = record.encode().expect("its bytes");
        check(&record, Target::X86_64, &toolchain).map_err(|error| error.to_string())
    };
    assert_eq!(checked(&record), Ok(()));
    record.needs = vec![Need::of(Component::Net)];
    assert_eq!(
        checked(&record),
        Err("the program needs net, which the runtime of a computer does not implement".into())
    );
}

/// The files that the build of `project` for `target` writes for the device: the image, its record and the
/// container of both.
fn written(project: &Path, target: Target) -> [PathBuf; 3] {
    let triple = triple(target);
    [
        format!("program.{triple}.tpi"),
        format!("deployment-record.{triple}.bin"),
        format!("install.{triple}.bin"),
    ]
    .map(|name| project.join("build").join(name))
}

/// §5.1.1: a project with PWM outputs builds for the ESP32-C6 and is refused for the STM32U5A9 and the
/// browser, with the component and the chips that have it, and a refused build writes nothing for the
/// device. Catches a build that says so only after it wrote the files that the user then downloads, and
/// one that does not ask at all.
#[test]
fn a_project_that_no_runtime_of_its_target_could_run_is_not_built() {
    let project = trust_test_support::unique_temp_path("build-needs");
    std::fs::create_dir_all(project.join("src")).expect("the project's folder");
    let settings = crate::bundle_template::render_runtime_toml(&"RESOURCE".into(), 10);
    for (file, text) in [
        ("runtime.toml", settings.as_str()),
        (
            "io.toml",
            "[io]\ndriver = \"pwm\"\n\n[io.params]\n\
             outputs = [{ address = \"%QW0\", line = \"GPIO4\", frequency_hz = 1000 }]\n",
        ),
        (
            "src/main.st",
            "PROGRAM Main\nVAR\n    Duty AT %QW0 : INT;\nEND_VAR\nDuty := 100;\nEND_PROGRAM\n",
        ),
    ] {
        std::fs::write(project.join(file), text).expect("the project's file");
    }
    let toolchain = Toolchain::find().expect("TRUST_TOOLCHAIN names a toolchain");
    let build = |target| build_program_image(&project, &[], target, &toolchain, false, false);

    build(Target::Rv32imac).expect("the ESP32-C6 drives PWM outputs");
    for file in written(&project, Target::Rv32imac) {
        assert!(file.is_file(), "{}", file.display());
    }
    for (target, runtime) in [
        (Target::ThumbV8mMainHf, "the runtime of the stm32u5a9"),
        (Target::Wasm, "the WebAssembly runtime"),
    ] {
        let refused = build(target).expect_err("refused").to_string();
        assert_eq!(
            refused,
            format!(
                "the program needs pwm, which {runtime} does not implement; chips whose firmware has it: \
                 esp32c6"
            )
        );
        for file in written(&project, target) {
            assert!(!file.exists(), "{}", file.display());
        }
    }
    std::fs::remove_dir_all(&project).expect("remove the test folder");
}
