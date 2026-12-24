use std::path::{Path, PathBuf};

use super::saved_clients;
use crate::control::fleet_handlers::offline::{build_project_fleet_topology, REFUSED};
use crate::fleet_topology::FleetEndpoint;

const PRESS: &str = "[[connections]]\nname = \"press\"\nhost = \"192.0.2.7\"\nrack = 0\nslot = 1\n\
     [[connections.points]]\nvar = \"Force\"\naddress = \"DB1.DBD0\"\ntype = \"REAL\"\naccess = \"read\"\n";
const BOILER: &str = "[[connections]]\nname = \"boiler\"\nendpoint_url = \"opc.tcp://192.0.2.9:4840\"\n\
     [[connections.points]]\nvar = \"Level\"\nnode_id = \"ns=2;s=Level\"\ntype = \"REAL\"\naccess = \"read\"\n";

struct Project(PathBuf);

impl Project {
    /// A project whose S7 and OPC UA clients are turned on, with one connection each.
    fn new() -> Self {
        let root = trust_test_support::unique_temp_path("trust-saved-clients");
        std::fs::create_dir_all(&root).expect("the project's folder");
        let project = Self(root);
        project.runtime("mixer", true);
        project.write("s7.toml", PRESS);
        project.write("opcua-client.toml", BOILER);
        project
    }

    fn runtime(&self, name: &str, s7: bool) {
        let text = format!(
            "[bundle]\nversion = 1\n[resource]\nname = \"{name}\"\ncycle_interval_ms = 100\n\
             [runtime.control]\nendpoint = \"tcp://127.0.0.1:9900\"\nauth_token = \"for-this-test\"\n\
             [runtime.log]\nlevel = \"info\"\n\
             [runtime.retain]\nmode = \"none\"\nsave_interval_ms = 1000\n\
             [runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\naction = \"halt\"\n\
             [runtime.fault]\npolicy = \"halt\"\n\
             [runtime.s7]\nenabled = {s7}\nconfig_path = \"s7.toml\"\n\
             [runtime.opcua_client]\nenabled = true\nconfig_path = \"opcua-client.toml\"\n"
        );
        self.write("runtime.toml", &text);
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.0.join(file), text).expect("write a file of the project");
    }

    fn path(&self) -> &Path {
        &self.0
    }

    /// The connections that a program uses which starts now.
    fn started(&self) -> Vec<FleetEndpoint> {
        let mut report = build_project_fleet_topology(self.path()).expect("the project's picture");
        let mut endpoints = report.hosts.remove(0).runtimes.remove(0).endpoints;
        for endpoint in &mut endpoints {
            // A connection that its reader refuses has no settings to compare.
            assert_ne!(endpoint.health, REFUSED, "{}", endpoint.detail);
            endpoint.health = "connected".to_owned();
        }
        endpoints
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Specification 11 §6.8.1a, "Connections that wait for a restart". Catches a PLC that is on no canvas
/// before the next start, a runtime that asks for a restart although it uses its files as they are, and
/// a changed connection of which nobody hears that the program uses the earlier one.
#[test]
fn a_running_program_names_the_connections_that_wait_for_its_restart() {
    let project = Project::new();
    let used = project.started();
    let saved = || {
        let (saved, unsaved) = saved_clients(Some(project.path()), "mixer", &used);
        let ids: Vec<String> = saved.into_iter().map(|endpoint| endpoint.id).collect();
        (ids, unsaved)
    };
    let both = |ids: &[&str]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        saved(),
        (Vec::new(), false),
        "it uses its files as they are"
    );

    // The files name the runtime otherwise from the next start on: its connections stay its own.
    project.runtime("press-line", true);
    assert_eq!(saved(), (Vec::new(), false));

    let second = PRESS
        .replace("press", "kiln")
        .replace("192.0.2.7", "192.0.2.8");
    project.write("s7.toml", &format!("{PRESS}{second}"));
    let all = both(&[
        "endpoint:mixer:opcua_client",
        "endpoint:mixer:s7:press",
        "endpoint:mixer:s7:kiln",
    ]);
    assert_eq!(saved(), (all, false), "one more PLC");

    project.write("s7.toml", &PRESS.replace("192.0.2.7", "192.0.2.77"));
    let same = both(&["endpoint:mixer:opcua_client", "endpoint:mixer:s7:press"]);
    assert_eq!(saved(), (same.clone(), true), "another address");

    project.write("s7.toml", PRESS);
    let tank = BOILER
        .replace("boiler", "tank")
        .replace("Level", "Temperature");
    project.write("opcua-client.toml", &format!("{BOILER}{tank}"));
    assert_eq!(saved(), (same.clone(), false), "one more server");

    // The program would not start with it, so that no restart is asked for.
    project.write("opcua-client.toml", &format!("{BOILER}{BOILER}"));
    assert_eq!(
        saved(),
        (same.clone(), false),
        "a file that its reader refuses"
    );
    project.write("opcua-client.toml", "no list");
    let readable = both(&["endpoint:mixer:s7:press"]);
    assert_eq!(saved(), (readable, false), "a file that is no TOML");

    project.write("opcua-client.toml", BOILER);
    project.runtime("mixer", false);
    assert_eq!(saved(), (same, true), "the S7 client is turned off");

    project.runtime("mixer", true);
    assert_eq!(saved(), (Vec::new(), false), "as it was");
}
