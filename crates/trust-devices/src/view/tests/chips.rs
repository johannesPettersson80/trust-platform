//! A chip before it lets anybody in (specification 25 §5.10 and §5.12): it is known by the numbers of its plug,
//! or by what it said last, and whoever lost its access token gets in again.

use serde_json::json;
use trust_runtime_client::{AuthFailure, TargetProbe};

use super::fixtures::{gathered, host, open_project, probed, request, status, NOW_MS};
use crate::found::samples::{device, usb, ESP32_C6};
use crate::found::Around;
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::project_around;
use crate::view::types::{Computer, ComputerKind, Op, RuntimeIcon};

const PORT: &str = "/dev/ttyACM0";
const CABLE: &str = "serial:///dev/ttyACM0";
const NETWORK: &str = "tcp://192.168.1.50:5680";

/// The frame of the only thing beside this computer: what stands at `endpoint` and answers with `probe`, while
/// a device with the USB `role` and `numbers` is plugged in at [`PORT`]. `said` is what it ran on when it last
/// answered.
fn frame(
    endpoint: &str,
    probe: TargetProbe,
    (role, numbers): (&str, (u16, u16)),
    said: Option<&str>,
) -> Computer {
    let mut report = probed(TargetOrigin::Configured, endpoint, None, probe);
    report.live.platform = said.map(str::to_owned);
    let plug = usb(role, numbers, "USB JTAG/serial debug unit", &[PORT]);
    let around = Around {
        here: vec![device("usb:1", &[], &[plug])],
        ..Around::default()
    };
    let view = project_around(
        &gathered(open_project(), vec![report]),
        &request(host(RunMode::Simulate, "")),
        Some("host:desk"),
        NOW_MS,
        &around,
    );
    let mut others: Vec<Computer> = (view.computers.into_iter())
        .filter(|computer| !computer.here)
        .collect();
    assert_eq!(others.len(), 1, "one thing");
    others.remove(0)
}

fn asks(failure: AuthFailure) -> TargetProbe {
    TargetProbe::AuthFailed(failure)
}

/// Wrong behaviour caught: the real ESP32-C6 of 23 December 2026, which was drawn as a computer that gets one
/// more runtime while it asked for its token, and which nobody who had lost the token got into again.
#[test]
fn a_chip_on_the_cable_that_asks_for_its_token_has_a_way_out() {
    for (failure, title) in [
        (
            AuthFailure::Missing,
            "This runtime asks for its access token",
        ),
        (
            AuthFailure::Rejected,
            "The saved access token does not fit this runtime",
        ),
    ] {
        let chip = frame(CABLE, asks(failure), ("chip_controller", ESP32_C6), None);
        assert_eq!(
            (chip.kind, chip.heading.as_str()),
            (ComputerKind::Chip, "ESP32-C6")
        );
        assert_eq!(chip.caption, ["USB cable", "Chip"]);
        assert_eq!(
            (chip.add.enabled, chip.add.reason.as_deref()),
            (
                false,
                Some(
                    "A chip runs one runtime for now. Choose a computer for another one, or connect a second \
                     chip."
                )
            )
        );
        let card = &chip.runtimes[0];
        assert_eq!(card.icon, RuntimeIcon::Chip);
        let next = card.next.as_ref().expect("the next step");
        assert_eq!(next.label, "Enter token");
        let problem = card.inspector.problem.as_ref().expect("the problem");
        assert_eq!(
            (problem.title.as_str(), problem.text.as_deref()),
            (
                title,
                Some(
                    "An access token is the password of a runtime. It stands on the chip, in its device.toml. \
                     VS Code keeps it safe on this computer. When it is lost, install truST again. The chip \
                     then forgets what it has stored, its token too."
                )
            )
        );
        let fixes: Vec<&str> = problem.fix.iter().map(|fix| fix.label.as_str()).collect();
        assert_eq!(fixes, ["Enter token", "Install truST"]);
        // The form that installs truST on this chip, with the tick that makes it forget.
        assert_eq!(
            problem.fix[1].op,
            Op::Rust {
                action: "form.open".to_owned(),
                payload: json!({
                    "setup": "chip",
                    "prefill": { "chip": "esp32c6", "port": PORT, "reset": true },
                }),
            }
        );
    }
}

/// Only a chip answers over a USB cable. Wrong behaviour caught: a chip behind an adapter that becomes a computer,
/// and an installation that would write a chip of which nobody knows which one it is.
#[test]
fn a_chip_whose_plug_says_nothing_is_a_chip_without_a_name() {
    let adapter = ("serial_adapter", (0x1A86, 0x7523));
    let chip = frame(CABLE, asks(AuthFailure::Missing), adapter, None);
    assert_eq!(
        (chip.kind, chip.heading.as_str(), chip.add.enabled),
        (ComputerKind::Chip, "Chip", false)
    );
    let problem = chip.runtimes[0].inspector.problem.as_ref();
    let fixes: Vec<&str> = (problem.iter().flat_map(|problem| &problem.fix))
        .map(|fix| fix.label.as_str())
        .collect();
    assert_eq!(fixes, ["Enter token"]);
}

/// A chip that the canvas reaches over its network. Wrong behaviour caught: one that turns into a computer when
/// it is switched off or gets another token, and `Install truST` for a chip that is on no cable of this computer.
#[test]
fn a_silent_chip_stays_what_it_said_that_it_is() {
    let plug = ("chip_controller", ESP32_C6);
    for probe in [TargetProbe::Unreachable, asks(AuthFailure::Rejected)] {
        let chip = frame(NETWORK, probe, plug, Some("esp32c6"));
        assert_eq!(
            (chip.kind, chip.heading.as_str(), chip.add.enabled),
            (ComputerKind::Chip, "ESP32-C6 192.168.1.50", false)
        );
        let problem = chip.runtimes[0].inspector.problem.as_ref();
        let problem = problem.expect("why nothing is known of it");
        assert!(problem.fix.iter().all(|fix| fix.label != "Install truST"));
    }
    let unknown = frame(NETWORK, TargetProbe::Unreachable, plug, None);
    assert_eq!(unknown.kind, ComputerKind::Computer, "nobody knows better");
}

/// A chip draws no picture of itself, so its `status` alone says why its program stopped. Wrong behaviour caught:
/// the real ESP32-C6 of 24 December 2026, whose panel said `Its log says which instruction failed.` while the
/// chip had named the reason.
#[test]
fn a_chip_says_why_its_program_stopped() {
    let mut said = status("faulted", "admin");
    said["platform"] = json!("esp32c6");
    said["fault"] = json!(
        "control error 'no installed program: the installed application uses the loopback driver, which the C6 \
         does not carry out'"
    );
    let plug = ("chip_controller", ESP32_C6);
    let chip = frame(CABLE, TargetProbe::Reachable(said), plug, None);
    let card = &chip.runtimes[0];
    assert_eq!(card.state.word, "Fault");
    let problem = card.inspector.problem.as_ref().expect("the problem");
    assert_eq!(
        (problem.title.as_str(), problem.text.as_deref()),
        (
            "The program stopped on a fault",
            Some("The installed application uses the loopback driver, which the C6 does not carry out")
        )
    );
}
