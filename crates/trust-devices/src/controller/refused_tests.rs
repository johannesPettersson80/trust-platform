//! Why a runtime does not take a program (specification 25 §6.1). Every sentence is that of the section.

use super::*;
use crate::test_project::{runtime_toml, TempFolder};

/// A project whose second driver is an MQTT broker, after pins that have no variables.
fn project() -> TempFolder {
    let folder = TempFolder::new("refused");
    folder.write(
        "runtime.toml",
        &runtime_toml("Line", "unix:///tmp/trust-runtime-line.sock", None),
    );
    folder.write(
        "io.toml",
        "[io]\n\n[[io.drivers]]\nname = \"gpio\"\n\n[io.drivers.params]\ninputs = []\n\n\
         [[io.drivers]]\nname = \"mqtt\"\n\n[io.drivers.params]\nbroker = \"10.0.1.5:1883\"\n\
         client_id = \"line\"\ntopic_in = \"in\"\ntopic_out = \"out\"\nallow_insecure_remote = true\n",
    );
    folder
}

fn point(protocol: &str, link: Link, variable: &str) -> UnfitPoint {
    UnfitPoint {
        protocol: protocol.into(),
        link,
        variable: variable.into(),
    }
}

/// Specification 25 §6.1: an Online Change that no longer fits devices names each of them once, with its
/// variables, and says what to do. Catches a message that names the first variable only, a broker that is
/// called by its number in a file, and a step that does not help.
#[test]
fn an_online_change_names_the_devices_that_it_does_not_fit() {
    let project = project();
    let press = || Link::Connection("Press".into());
    let points = vec![
        point("s7", press(), "speed"),
        point("s7", press(), "level"),
        point("mqtt", Link::Driver(1), "Main.Speed"),
    ];
    assert_eq!(
        reason("Line", &project.path, &Refusal::Links(points)),
        "the changed program does not fit Press (speed and level) and MQTT broker at 10.0.1.5:1883 \
         (Main.Speed) any more: these variables are gone or have another type. Correct them, or stop the \
         program and use Download, which brings the devices of the project along."
    );
    let one = Refusal::Links(vec![point("s7", press(), "speed")]);
    assert_eq!(
        reason("Line", &project.path, &one),
        "the changed program does not fit Press (speed) any more: this variable is gone or has another \
         type. Correct it, or stop the program and use Download, which brings the devices of the project \
         along."
    );
}

/// Specification 25 §6.1: a runtime that cannot run the program says what it lacks in the words of the
/// canvas, and what helps. Catches the name of a component from the runtime's own list, and an old truST
/// that is told as an error of the program.
#[test]
fn a_runtime_that_lacks_something_says_what_and_what_helps() {
    let project = project();
    let said = |refusal: &Refusal| reason("Packing", &project.path, refusal);
    let part = |name: &str, earlier| {
        said(&Refusal::Component {
            name: name.into(),
            earlier,
        })
    };
    assert_eq!(
        said(&Refusal::EarlierRelease),
        "The runtime Packing runs an older truST, which cannot run a program of this version. Update truST there, then \
         try again."
    );
    assert_eq!(
        part("pwm", false),
        "this project has PWM outputs, and the truST there cannot drive any. Turn that device off, or \
         choose another runtime."
    );
    assert_eq!(
        part("debug", false),
        "this project allows debugging, and the truST there was built without it. Turn off Allow debugging \
         in the settings of that runtime."
    );
    assert_eq!(
        part("analog", true),
        "this project has analog inputs or outputs, for which the truST there is too old. Update truST \
         there, then try again."
    );
    assert_eq!(
        part("net", false),
        "the program needs net, which the truST there does not have. Choose another runtime."
    );
}
