//! When a running truST uses a changed setting of `runtime.toml` (specification 34, STATE-08).

/// What a start of the stopped program reads again: its cycle and tasks, the settings that supervise it,
/// what it may reach, and the clients that it runs with.
const WITH_THE_PROGRAM: [&str; 18] = [
    "bundle",
    "resource",
    "runtime.ads",
    "runtime.control.debug_enabled",
    "runtime.control.mode",
    "runtime.deploy",
    "runtime.enip",
    "runtime.events",
    "runtime.execution_backend",
    "runtime.fault",
    "runtime.identify",
    "runtime.log",
    "runtime.opcua_client",
    "runtime.retain",
    "runtime.s7",
    "runtime.sockets",
    "runtime.trace",
    "runtime.watchdog",
];

/// Whether truST reads the setting at `path` of `runtime.toml` only when it starts itself: how others
/// reach it, what it serves to them, and what it asks of its computer. A start of its program leaves such
/// a setting as it was.
#[must_use]
pub fn read_at_launch(path: &[&str]) -> bool {
    !WITH_THE_PROGRAM.iter().any(|table| {
        table
            .split('.')
            .eq(path.iter().copied().take(table.split('.').count()))
    })
}

#[cfg(test)]
mod tests {
    use super::super::runtime_toml_schema;
    use super::read_at_launch;

    /// Specification 34, STATE-08: "The services that belong to the process keep the configuration they
    /// started with until the process starts again: the control endpoint and its credential, the web,
    /// discovery and mesh listeners, the OPC UA and ADS servers, the historian". Catches a `Restart` that is
    /// offered for a change that it does not bring about, and a new section that nobody thought about.
    #[test]
    fn what_the_process_opens_for_others_is_read_when_it_starts_itself() {
        let launch = [
            "ads_server",
            "cloud",
            "control.auth_token",
            "control.endpoint",
            "control.start_paused",
            "discovery",
            "mesh",
            "observability",
            "opcua",
            "openot",
            "realtime",
            "tls",
            "web",
        ];
        let start = [
            "ads",
            "control.debug_enabled",
            "control.mode",
            "deploy",
            "enip",
            "events",
            "execution_backend",
            "fault",
            "identify",
            "log",
            "opcua_client",
            "retain",
            "s7",
            "sockets",
            "trace",
            "watchdog",
        ];
        let read = |path: &str| {
            let path: Vec<&str> = std::iter::once("runtime").chain(path.split('.')).collect();
            read_at_launch(&path)
        };
        for path in launch {
            assert!(read(path), "{path} belongs to the process");
        }
        for path in start {
            assert!(!read(path), "{path} belongs to the program");
        }
        assert!(!read_at_launch(&["resource", "cycle_interval_ms"]));
        // A setting deep in a section is read with it.
        assert!(read("web.auth"));
        assert!(!read("watchdog.timeout_ms"));

        let schema = runtime_toml_schema();
        let keys = |table: &str| -> Vec<String> {
            let table = &schema["$defs"][table]["properties"];
            table
                .as_object()
                .expect("a section")
                .keys()
                .cloned()
                .collect()
        };
        let known = launch.iter().chain(&start).map(|path| (*path).to_owned());
        let known: std::collections::BTreeSet<String> = known.collect();
        let sections = keys("RuntimeSection")
            .into_iter()
            .filter(|key| key != "control");
        let control = keys("ControlSection")
            .into_iter()
            .map(|key| format!("control.{key}"));
        let all: std::collections::BTreeSet<String> = sections.chain(control).collect();
        assert_eq!(known, all);
    }
}
