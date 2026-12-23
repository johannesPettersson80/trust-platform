//! What stands on the canvas of a project with a mistake in one of its files (specification 11
//! §6.8.1a, "A project with a mistake").

use super::*;

/// Specification 11 §6.8.1a, "A project with a mistake". Catches a canvas that loses every device
/// because of one line in `runtime.toml`.
#[test]
fn a_runtime_file_that_is_no_toml_keeps_the_runtime_and_its_devices() {
    let project = TestProject::new("malformed-runtime");
    project.write("runtime.toml", "[resource]\nname = \"Mixer\n");
    project.write(
        "io.toml",
        "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { address = \"192.0.2.7:502\" }\n",
    );
    let topology = build(&project);
    let runtime = &topology.hosts[0].runtimes[0];
    assert_eq!(
        runtime.name,
        project
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name"),
        "the folder names a runtime whose own name cannot be read"
    );
    assert_eq!(
        runtime
            .endpoints
            .iter()
            .filter(|endpoint| endpoint.kind == "field")
            .map(|e| e.address.as_deref())
            .collect::<Vec<_>>(),
        [Some("192.0.2.7:502")]
    );
    let problems = problems(&project);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(
        (problems[0].0.as_str(), problems[0].1),
        ("runtime.toml", Some(2))
    );
}

/// Specification 11 §6.8.1a. Catches a wrong cycle time that also hides the server beside it, and a
/// mistake that is reported for the wrong section.
#[test]
fn a_mistake_in_a_section_hides_no_other_section() {
    let project = TestProject::new("section-mistakes");
    let text = runtime_toml(
        "[runtime.opcua]\nenabled = true\nlisten = \"127.0.0.1:4840\"\nallow_anonymous = true\n",
    )
    .replacen("cycle_interval_ms = 100", "cycle_interval_ms = 0", 1)
    .replacen("advertise = true", "advertise = 7", 1);
    assert!(
        text.contains("cycle_interval_ms = 0\n") && text.contains("advertise = 7"),
        "the fixture has both mistakes"
    );
    project.write("runtime.toml", &text);
    let topology = build(&project);
    let runtime = &topology.hosts[0].runtimes[0];
    assert!(
        runtime
            .endpoints
            .iter()
            .any(|endpoint| endpoint.protocol == "opcua"),
        "{:?}",
        runtime.problems
    );
    let mut messages: Vec<String> = problems(&project)
        .into_iter()
        .map(|(file, line, message)| {
            assert_eq!((file.as_str(), line), ("runtime.toml", None));
            message
        })
        .collect();
    messages.sort();
    assert_eq!(messages.len(), 2, "each mistake is named: {messages:?}");
    assert!(
        messages
            .iter()
            .any(|message| message.contains("cycle_interval_ms")),
        "{messages:?}"
    );
}

/// Specification 11 §6.8.1a. Catches one wrong device that hides the others, and a device whose own
/// check fails only when the runtime starts.
#[test]
fn a_device_with_a_mistake_stays_beside_the_others_and_says_what_is_wrong() {
    let project = TestProject::new("io-mistakes");
    project.write("runtime.toml", runtime_toml(""));
    project.write(
        "io.toml",
        "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { address = \"192.0.2.7:502\" }\n\n\
         [[io.drivers]]\nname = \"mqtt\"\nparams = { broker = \"192.0.2.8:1883\" }\n\
         enabled = \"often\"\n\n\
         [[io.drivers]]\nname = \"modbus-tcp\"\nparams = { unit_id = 3 }\n",
    );
    let topology = build(&project);
    let endpoints: Vec<_> = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.kind == "field")
        .collect();
    assert_eq!(
        endpoints
            .iter()
            .map(|e| (e.protocol.as_str(), e.health.as_str()))
            .collect::<Vec<_>>(),
        [
            ("modbus_tcp", "configured_policy"),
            ("mqtt", "refused"),
            ("modbus_tcp", "refused")
        ]
    );
    assert!(
        endpoints[2].detail.contains("address"),
        "{}",
        endpoints[2].detail
    );
    assert_eq!(problems(&project), [], "each mistake belongs to its device");
}

/// Specification 11 §6.8.1a. Catches a mistake outside the devices that nobody is told of.
#[test]
fn a_mistake_in_io_toml_outside_the_devices_is_the_files() {
    let project = TestProject::new("malformed-io");
    project.write("runtime.toml", runtime_toml(""));
    project.write("io.toml", "[io]\ndrivers = 42");
    let problems = problems(&project);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, "io.toml");
}

#[test]
fn an_enabled_client_without_its_file_says_which_file_is_missing() {
    for (section, file) in [
        ("ads", "ads.toml"),
        ("opcua_client", "opcua_client.toml"),
        ("s7", "s7.toml"),
        ("enip", "enip.toml"),
    ] {
        let project = TestProject::new("sidecar-missing");
        project.write(
            "runtime.toml",
            runtime_toml(&format!("[runtime.{section}]\nenabled = true\n")),
        );
        assert_eq!(
            problems(&project),
            [(file.to_owned(), None, "the file is missing".to_owned())]
        );
    }
}

/// Specification 11 §6.8.1a. Catches a password in the reason of a refusal, a refused connection that
/// hides the good one, and a refused one that a form would write back without its points.
#[test]
fn a_refused_client_connection_stands_beside_the_good_one_without_its_login() {
    let secret = "malformed-sidecar-secret";
    let project = TestProject::new("sidecar-secret-error");
    project.write(
        "runtime.toml",
        runtime_toml("[runtime.opcua_client]\nenabled = true\n"),
    );
    project.write(
        "opcua_client.toml",
        format!(
            "{}\n[[connections]]\nname = \"press\"\nendpoint_url = \"opc.tcp://192.0.2.11:4840\"\n\
             auth = \"username\"\nusername = \"operator\"\npassword = [\"{secret}\"]\n",
            opcua_client_toml(secret)
        ),
    );
    let topology = build(&project);
    let endpoint = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .find(|endpoint| endpoint.protocol == "opcua_client")
        .expect("the client is drawn");
    assert_eq!(endpoint.health, "refused");
    let params = endpoint.params.as_ref().expect("params");
    let names = |key: &str| {
        params[key]
            .as_array()
            .expect("a list")
            .iter()
            .map(|entry| entry["name"].as_str().expect("a name").to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("connections").len(), 1);
    assert_eq!(names("refused_connections"), ["press"]);
    assert_eq!(params["refused_connections"][0]["index"], 1);
    assert_eq!(
        params["refused_connections"][0]["address"],
        "opc.tcp://192.0.2.11:4840"
    );
    let told = serialized(&project).to_string();
    assert!(
        !told.contains(secret) && !told.contains("operator"),
        "{told}"
    );
}

/// Specification 11 §6.8.1a. Catches a second server with the name of the first that takes every server of
/// the client off the canvas.
#[test]
fn of_two_connections_with_one_name_the_later_is_refused() {
    let project = TestProject::new("one-name-twice");
    project.write(
        "runtime.toml",
        runtime_toml(
            "[runtime.opcua_client]\nenabled = true\n[runtime.s7]\nenabled = true\nconfig_path = \"s7.toml\"\n",
        ),
    );
    let server = |host: &str, var: &str| {
        format!(
            "[[connections]]\nname = \"press\"\nendpoint_url = \"opc.tcp://{host}:4840\"\n\
             [[connections.points]]\nvar = \"{var}\"\nnode_id = \"ns=2;s={var}\"\ntype = \"REAL\"\n"
        )
    };
    let plc = |host: &str, var: &str| {
        format!(
            "[[connections]]\nname = \"kiln\"\nhost = \"{host}\"\nrack = 0\nslot = 1\n\
             [[connections.points]]\nvar = \"{var}\"\naddress = \"DB1.DBD0\"\ntype = \"REAL\"\naccess = \"read\"\n"
        )
    };
    project.write(
        "opcua_client.toml",
        server("192.0.2.11", "Level") + &server("192.0.2.12", "Force"),
    );
    project.write(
        "s7.toml",
        plc("192.0.2.13", "Heat") + &plc("192.0.2.14", "Speed"),
    );

    let runtime = build(&project).hosts.remove(0).runtimes.remove(0);

    assert_eq!(runtime.problems, []);
    let of = |protocol: &str| -> Vec<_> {
        let endpoints = runtime.endpoints.iter();
        endpoints
            .filter(|endpoint| endpoint.protocol == protocol)
            .collect()
    };
    let [client] = of("opcua_client")[..] else {
        panic!("the client is drawn: {runtime:?}");
    };
    assert_eq!(client.health, "refused");
    let params = client.params.as_ref().expect("params");
    assert_eq!(
        params["connections"][0]["endpoint_url"],
        "opc.tcp://192.0.2.11:4840"
    );
    assert_eq!(params["refused_connections"][0]["index"], 1);
    assert_eq!(
        params["refused_connections"][0]["address"],
        "opc.tcp://192.0.2.12:4840"
    );
    let plcs: Vec<bool> = of("s7").iter().map(|plc| plc.health == "refused").collect();
    assert_eq!(plcs, [false, true], "{:?}", of("s7"));
}

/// Specification 11 §6.8.1a. Catches an S7 connection that vanishes from the canvas because one of its
/// settings is missing.
#[test]
fn an_unfinished_industrial_connection_is_drawn_with_what_it_needs() {
    let project = TestProject::new("industrial-unfinished");
    project.write(
        "runtime.toml",
        runtime_toml("[runtime.s7]\nenabled = true\n"),
    );
    project.write(
        "s7.toml",
        "[[connections]]\nname = \"press\"\nhost = \"192.0.2.5\"\nrack = 0\nslot = 1\n\n\
         [[connections]]\nname = \"mixer\"\nhost = \"192.0.2.6\"\n",
    );
    let (health, detail) = connection(&project, "press");
    assert_eq!(health, "configured_policy", "{detail}");
    let (health, detail) = connection(&project, "mixer");
    assert_eq!(health, "refused");
    assert!(
        !detail.is_empty() && !detail.contains("connection 'mixer'"),
        "{detail}"
    );
}

/// TOML's reader says `invalid type: string "fast", expected u64` and not for which setting. Catches
/// a message on the canvas that names no setting, for a value of the file itself, of a section
/// inside a section and of a device.
#[test]
fn a_value_of_the_wrong_kind_is_named_with_its_setting() {
    let project = TestProject::new("wrong-kind");
    let written =
        runtime_toml("").replace("cycle_interval_ms = 100", "cycle_interval_ms = \"fast\"");
    project.write("runtime.toml", &written);
    assert_eq!(
        problems(&project),
        [(
            "runtime.toml".to_owned(),
            None,
            "resource.cycle_interval_ms: invalid type: string \"fast\", expected u64".to_owned()
        )]
    );
    let written = runtime_toml("").replace("allow_write = []", "allow_write = \"all\"");
    project.write("runtime.toml", &written);
    let [(_, _, message)] = &problems(&project)[..] else {
        panic!("one mistake: {:?}", problems(&project));
    };
    assert!(
        message
            .starts_with("runtime.cloud.wan.allow_write: invalid type: string \"all\", expected"),
        "{message}"
    );

    project.write("runtime.toml", runtime_toml(""));
    project.write(
        "io.toml",
        "[[io.drivers]]\nname = \"modbus-tcp\"\nenabled = \"yes\"\n[io.drivers.params]\n\
         address = \"127.0.0.1:502\"\n",
    );
    let runtime = build(&project).hosts.remove(0).runtimes.remove(0);
    let device = runtime
        .endpoints
        .iter()
        .find(|e| e.protocol == "modbus_tcp");
    assert_eq!(
        device.expect("the device is drawn").detail,
        "enabled: invalid type: string \"yes\", expected a boolean"
    );
}
