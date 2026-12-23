//! `Update truST` at an older runtime (specification 25 §5.12).

use serde_json::json;

use super::fixtures::{host, runtime_named, status};
use super::runtimes::remote;
use crate::panes::forms;
use crate::request::RunMode;
use crate::view::types::{HostEffect, Op};

/// An older runtime offers its update where that can be done from here (specification 25 §5.12): a
/// computer over SSH, a chip by the form that installs it. Catches a hint without a way to follow
/// it, an update that would bring an older truST, and one over SSH for a computer that has none.
#[test]
fn an_older_runtime_offers_its_update() {
    let update = |version: &str, platform: &str| {
        let mut answer = status("running", "admin");
        answer["version"] = json!(version);
        answer["platform"] = json!(platform);
        answer["runtime_id"] = json!("esp32c6-0a1b2c");
        let view = remote(answer, host(RunMode::Online, ""));
        let actions = &runtime_named(&view, "cell").inspector.secondary;
        actions.iter().find(|action| action.id == "update").cloned()
    };
    let computer = update("0.24.70", "linux-aarch64").expect("a computer's update");
    assert_eq!(computer.label, "Update truST");
    assert_eq!(
        computer.op,
        Op::Host {
            effect: HostEffect::UpdateComputer {
                ssh: "192.168.10.31".to_owned()
            }
        }
    );
    assert_eq!(
        computer.confirm.expect("a question").text,
        "Update truST on 192.168.10.31? Every program that runs there stops. Download each one again \
         afterwards: a program of the older truST does not start on the new one. RETAIN variables keep \
         their values."
    );
    let chip = update("0.24.70", "esp32c6").expect("a chip's update");
    let at = "tcp://192.168.10.31:5680";
    assert_eq!(
        chip.op,
        forms::update_chip("esp32c6", "cell", at, "esp32c6-0a1b2c")
    );
    for (version, platform) in [
        ("0.24.75", "linux-aarch64"),
        ("0.25.0", "linux-aarch64"),
        ("0.24.70", "windows-x86_64"),
        ("0.24.70", "stm32u5a9"),
    ] {
        assert_eq!(update(version, platform), None, "{version} {platform}");
    }
}
