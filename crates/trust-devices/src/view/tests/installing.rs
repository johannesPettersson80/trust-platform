//! truST on its way to a chip (specification 25 §5.12): the chip stands on the canvas before it has a
//! runtime, says what happens, and says why it failed.

use serde_json::json;

use super::fixtures::{
    answered, computer_headed, gathered, host, open_project, report, request, runtime,
    runtime_named, status, NOW_MS,
};
use crate::gather::TargetReport;
use crate::request::{ChipInstall, HostFacts, Installation, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project;
use crate::view::types::{ComputerKind, DevicesView, HostEffect, Op, Tone};

const PORT: &str = "/dev/ttyACM0";

/// The canvas while truST is installed on a chip at [`PORT`], or after that failed.
fn canvas(
    name: Option<&str>,
    step: &str,
    failure: Option<&str>,
    targets: Vec<TargetReport>,
) -> DevicesView {
    let installation = Installation {
        computer: format!("esp32c6@{PORT}"),
        chip: Some(ChipInstall {
            chip: "esp32c6".to_owned(),
            port: Some(PORT.to_owned()),
            name: name.map(str::to_owned),
            wifi: Some("Hall 3".to_owned()),
            ..ChipInstall::default()
        }),
        step: step.to_owned(),
        failure: failure.map(str::to_owned),
    };
    let facts = HostFacts {
        installs: vec![installation],
        ..host(RunMode::Simulate, "")
    };
    project(
        &gathered(open_project(), targets),
        &request(facts),
        Some("host:desk"),
        NOW_MS,
    )
}

/// Catches a minute in which nothing on the canvas says that a chip is being written.
#[test]
fn a_chip_that_gets_trust_stands_on_the_canvas() {
    let view = canvas(
        Some("line-3"),
        "Installing truST on the ESP32-C6",
        None,
        Vec::new(),
    );
    let chip = computer_headed(&view, "line-3");
    assert_eq!(chip.kind, ComputerKind::Chip);
    assert_eq!(chip.caption, ["USB cable", "ESP32-C6"]);
    assert_eq!(
        (chip.reachability.word.as_str(), chip.reachability.live),
        ("Installing truST", true)
    );
    assert_eq!(
        chip.inspector.about.as_deref(),
        Some("Installing truST on the ESP32-C6")
    );
    assert_eq!(chip.runtimes, []);
    let vacancy = chip.vacancy.as_ref().expect("the place of its runtime");
    assert_eq!(
        (vacancy.state.word.as_str(), vacancy.text.as_deref()),
        ("Installing truST", Some("Installing truST on the ESP32-C6"))
    );
    assert_eq!((chip.add.enabled, &vacancy.next), (false, &None));
    // Its panel says where and what it is, as that of every other computer does.
    let facts: Vec<_> = (chip.inspector.sections.iter())
        .flat_map(|section| &section.rows)
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect();
    let place = format!("USB, {PORT}");
    assert_eq!(facts, [("Address", place.as_str()), ("Board", "ESP32-C6")]);
    assert_eq!(chip.inspector.primary, std::slice::from_ref(&chip.add));

    let nameless = canvas(None, "", None, Vec::new());
    let chip = computer_headed(&nameless, "ESP32-C6");
    assert_eq!(
        chip.caption,
        ["USB cable", "Chip"],
        "its name is the model already"
    );
}

/// A chip that the canvas shows already, because it runs an older truST, is one chip while it gets a
/// new one. Catches the same chip drawn twice.
#[test]
fn a_chip_with_a_runtime_is_not_drawn_twice() {
    let mut answers = status("running", "admin");
    answers["platform"] = json!("esp32c6");
    let known = || {
        answered(
            TargetOrigin::Configured,
            &format!("serial://{PORT}"),
            None,
            answers.clone(),
            report(
                "host:chip",
                "controller",
                &[],
                vec![runtime("chip", "Controller", "connected", Vec::new())],
            ),
        )
    };
    let view = canvas(Some("line-3"), "Writing", None, vec![known()]);
    let chips: Vec<_> = view
        .computers
        .iter()
        .filter(|computer| computer.kind == ComputerKind::Chip)
        .collect();
    assert_eq!(chips.len(), 1);
    assert_eq!(chips[0].reachability.word, "Installing truST");
    assert_eq!(chips[0].runtimes.len(), 1);
    assert_eq!(
        chips[0].runtimes[0].state.word, "Installing truST",
        "it is this runtime that truST puts there anew"
    );
    assert_eq!(chips[0].vacancy, None);

    // Its card says that it failed too. The program that was there may still run, so its state stays.
    let failed = canvas(Some("line-3"), "", Some("it did not answer"), vec![known()]);
    let card = runtime_named(&failed, "Controller");
    assert_eq!(card.state.word, "Running");
    let wrong = card.wrong.as_ref().expect("the line on its card");
    assert_eq!(
        (wrong.text.as_str(), wrong.tone),
        ("truST was not installed", Tone::Error)
    );
    let problem = card.inspector.problem.as_ref().expect("the reason");
    assert_eq!(problem.text.as_deref(), Some("it did not answer"));
    assert_eq!(
        failed.summary.problems.word, "1 fault",
        "the chip and its runtime have one problem together"
    );
}

/// A failure stays with its reason, and the next try knows what was typed. Catches a reason that only
/// flashed by, and a form that asks for everything again.
#[test]
fn a_failed_installation_can_be_tried_again() {
    let why = "the ESP32-C6 at /dev/ttyACM0 did not answer";
    let view = canvas(Some("line-3"), "", Some(why), Vec::new());
    let chip = computer_headed(&view, "line-3");
    assert_eq!(chip.reachability.word, "Not installed");
    let problem = chip.inspector.problem.as_ref().expect("why");
    assert_eq!(problem.text.as_deref(), Some(why));
    let [again, remove] = &problem.fix[..] else {
        panic!("two ways on: {:?}", problem.fix);
    };
    assert_eq!(
        (again.label.as_str(), remove.label.as_str()),
        ("Try again", "Remove from the canvas")
    );
    let vacancy = chip.vacancy.as_ref().expect("the place of its runtime");
    assert_eq!(vacancy.state.word, "Not installed");
    assert_eq!(vacancy.text.as_deref(), Some(why));
    assert_eq!(vacancy.next.as_ref(), Some(again));
    assert_eq!(
        again.op,
        Op::Rust {
            action: "form.open".to_owned(),
            payload: json!({
                "setup": "chip",
                "prefill": { "chip": "esp32c6", "port": PORT, "name": "line-3", "wifi": "Hall 3" },
            }),
        }
    );
    assert_eq!(
        remove.op,
        Op::Host {
            effect: HostEffect::ForgetInstallation {
                computer: format!("esp32c6@{PORT}")
            }
        }
    );
}
