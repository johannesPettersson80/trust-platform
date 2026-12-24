//! The golden view of a plant that the user put together (specification 25 §5.2): computers with and
//! without a runtime, one that gets truST, one that answers in part, and one behind a forwarded port.

use trust_runtime::search::project_choices::Computer as KeptComputer;
use trust_runtime_client::{AuthFailure, TargetProbe};

use super::fixtures::{
    answered, endpoint, gathered, host, open_project, probed, report, request, runtime, status,
    NOW_MS,
};
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::{Installation, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project;
use crate::view::types::DevicesView;

const FILLING: &str = "tls://192.168.1.30:9901";
const PACKING: &str = "tls://192.168.1.33:9901";
const WRAPPING: &str = "tls://192.168.1.33:9902";
const RECIPES: &str = "tls://127.0.0.1:19901";

pub(super) fn computers_of_the_user() -> DevicesView {
    let kept = |address: &str, name: &str, runtimes: &[&str]| KeptComputer {
        name: name.to_owned(),
        runtimes: runtimes
            .iter()
            .map(|&endpoint| endpoint.to_owned())
            .collect(),
        ..KeptComputer::at(address).expect("an address")
    };
    let computers = vec![
        kept("192.168.1.30", "Filling line", &[]),
        kept("192.168.1.31", "Capping", &[]),
        kept("192.168.1.32", "Labeller", &[]),
        kept("192.168.1.33", "Packer", &[]),
        kept("recipes.example", "Recipe server", &[RECIPES]),
    ];
    let mut facts = host(RunMode::Simulate, "");
    facts.connected = Some(FILLING.to_owned());
    facts.settings.additional_endpoints = [FILLING, PACKING, WRAPPING, RECIPES]
        .map(str::to_owned)
        .to_vec();
    facts.installs = vec![Installation {
        computer: "192.168.1.32".to_owned(),
        chip: None,
        step: "Copying truST to the computer…".to_owned(),
        failure: None,
    }];
    let runs = |at: &str, name: &str, computer: &str, ip: &str, devices: Vec<_>| {
        answered(
            TargetOrigin::Configured,
            at,
            None,
            status("running", "admin"),
            report(
                &format!("host:{computer}"),
                computer,
                &[ip],
                vec![runtime(name, name, "connected", devices)],
            ),
        )
    };
    let silent = |at: &str, name: &str, probe: TargetProbe| -> TargetReport {
        probed(TargetOrigin::Configured, at, Some(name), probe)
    };
    let filling = vec![
        endpoint("Filling", "modbus_tcp", "Level meter", "connected"),
        endpoint("Filling", "mqtt", "Plant broker", "connected"),
    ];
    let targets = vec![
        runs(FILLING, "Filling", "raspberrypi", "192.168.1.30", filling),
        runs(PACKING, "Packing", "packer", "192.168.1.33", Vec::new()),
        silent(WRAPPING, "Wrapping", TargetProbe::Unreachable),
        silent(
            RECIPES,
            "Recipes",
            TargetProbe::AuthFailed(AuthFailure::Missing),
        ),
    ];
    let inputs = ProjectInputs {
        computers: Ok(computers),
        ..open_project()
    };
    project(
        &gathered(inputs, targets),
        &request(facts),
        Some("host:desk"),
        NOW_MS,
    )
}
