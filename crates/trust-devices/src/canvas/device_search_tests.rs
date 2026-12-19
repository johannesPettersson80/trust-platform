//! Search for devices (specification 25 §§2, 5.2 and 5.14). These reports are fixtures;
//! reading them must neither open a port nor start an installation.

use serde_json::{json, Value};

use super::tests::{act_json, result};

fn device(id: &str, finds: &Value) -> String {
    json!({"event":"device","id":id,"finds":finds}).to_string()
}

fn serial(port: &str, vid: u16, pid: u16) -> Value {
    json!({
        "protocol":"serial","source":"port_listing","confidence":"confirmed",
        "identity":{"bus":"usb","port":port,"usb":{
            "manufacturer":"Espressif", "product":"USB JTAG", "serial_number":"not-for-display",
            "vid":vid,"pid":pid
        }},
        "params":{"port":port}
    })
}

fn board() -> Value {
    json!({
        "protocol":"computer","source":"usb_network","confidence":"confirmed",
        "identity":{"via":"usb_network","name":"BeagleBone_Black","address":"192.168.7.2",
            "ssh":"SSH-2.0-OpenSSH"},
        "params":{"ssh":"192.168.7.2:22"}
    })
}

fn controller() -> Value {
    json!({
        "protocol":"trust_runtime","source":"mdns","confidence":"confirmed",
        "identity":{"name":"Mixer","id":"not-for-display","control":"tcp://192.0.2.3:9901"}
    })
}

#[test]
fn device_search_stream() {
    // The BeagleBone console and USB network adapter identify one device. The separate
    // Espressif port must need confirmation, and the Pi's own UART is not another host.
    let mut uart = serial("/dev/ttyAMA10", 0, 0);
    uart["identity"]["bus"] = json!("other");
    let reply = act_json(json!({"op":"device_search","args":{"lines":[
        json!({"event":"source","id":"computer","state":"searching","count":0}).to_string(),
        device("discarded",&json!([controller()])),
        device("BBB",&json!([serial("/dev/ttyACM0",0x1234,0x5678)])),
        device("not-for-display",&json!([serial("/dev/ttyACM1",0x303a,0x1001)])),
        device("UART",&json!([uart])),
        json!({"event":"merged","id":"discarded","into":"BBB"}).to_string(),
        device("BBB",&json!([serial("/dev/ttyACM0",0x1234,0x5678),
            {"protocol":"usb","identity":{"product":"Board"}},board()])),
        device("runtime",&json!([controller()])), "not JSON",
        json!({"event":"source","id":"computer","state":"found","count":1}).to_string(),
        json!({"event":"source","id":"gpio","state":"skipped","reason":"Choose a running runtime."}).to_string(),
        json!({"event":"source","id":"trust_runtime","state":"timed_out","count":1}).to_string(),
        json!({"event":"end"}).to_string()
    ]}}));
    assert!(!reply.applied && !reply.refresh);
    let summary = result(&reply);
    assert!(!summary.to_string().contains("not-for-display"));
    let cards = summary["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 3);
    assert_eq!(cards[0]["label"], "BeagleBone Black");
    assert_eq!(cards[0]["via"], "USB network");
    assert_eq!(cards[0]["address"], "192.168.7.2 · /dev/ttyACM0");
    assert_eq!(cards[0]["protocols"], json!(["Serial", "USB", "SSH"]));
    assert_eq!(
        cards[0]["actions"],
        json!([{"label":"Add host","kind":"computer","ssh":"192.168.7.2:22"}])
    );
    assert_eq!(cards[1]["via"], "USB serial");
    assert_eq!(cards[1]["label"], "Espressif USB JTAG");
    assert_eq!(cards[1]["address"], "/dev/ttyACM1");
    assert_eq!(cards[1]["actions"][0]["endpoint"], "serial:///dev/ttyACM1");
    assert!(cards[1]["note"].as_str().unwrap().contains("not confirmed"));
    assert_eq!(cards[2]["via"], "Network");
    assert_eq!(cards[2]["address"], "192.0.2.3:9901");
    assert_eq!(cards[2]["actions"][0]["endpoint"], "tcp://192.0.2.3:9901");
    assert_eq!(
        summary["sources"],
        json!([
            {"label":"Computers","status":"1 found"},
            {"label":"GPIO","status":"skipped · Choose a running runtime."},
            {"label":"truST runtimes","status":"timed out · 1 found"}
        ])
    );
}

#[test]
fn device_search_details_use_only_observed_transports_and_answers() {
    // A likely network host is not an SSH answer. A transport requires evidence,
    // and confidence concerns only the observation beside it.
    let mut likely = board();
    likely["identity"]["ssh"] = Value::Null;
    likely["confidence"] = json!("likely");
    likely["identity"]["via"] = json!("mdns");
    likely["source"] = json!("mdns");
    let mut wired = controller();
    wired["identity"]["medium"] = json!("ethernet");
    let mut wireless = controller();
    wireless["identity"]["via"] = json!("wifi");
    wireless["identity"]["control"] = json!("tcp://192.0.2.4:9901");
    let mut usb = serial("/dev/ttyACM1", 0x303a, 0x1001);
    usb["warnings"] = json!([
        "Check the chip model.",
        "not-for-display found",
        "token=private"
    ]);
    let report = json!({"event":"device","id":"usb","last_seen_ms":1_200_000,"finds":[usb]});
    let reply = act_json(json!({"op":"device_search","args":{"lines":[
        device("announced", &json!([likely])), device("wired",&json!([wired])),
        device("wireless",&json!([wireless])), report.to_string()
    ]}}));
    let cards = &result(&reply)["cards"];
    assert_eq!(cards[0]["protocols"], json!(["Computer"]));
    assert_eq!(cards[0]["via"], "Network");
    assert_eq!(
        cards[0]["details"],
        json!(["Computer · Network discovery · Likely"])
    );
    assert!(cards[0].get("seenMs").is_none());
    assert_eq!(cards[1]["via"], "Ethernet");
    assert_eq!(cards[2]["via"], "Wi-Fi");
    assert_eq!(cards[3]["seenMs"], 1_200_000);
    assert_eq!(
        cards[3]["details"],
        json!(["Serial · Port listing · Confirmed", "Check the chip model."])
    );
}

#[test]
fn device_search_actions_have_an_explicit_compatible_owner() {
    // A service must not be sent to a different runtime or receive a login from discovery.
    let line = device(
        "server",
        &json!([
            {"protocol":"mqtt","source":"mqtt_connack","confidence":"confirmed",
             "params":{"broker":"host:8883","tls":true,"password":"do-not-return","credentials":{"token":"hidden"}}},
            {"protocol":"opcua","source":"opcua_get_endpoints","confidence":"confirmed",
             "params":{"endpoint_url":"opc.tcp://host:4840","private_key":"do-not-return"}}
        ]),
    );
    let search = |options: &Value| {
        act_json(json!({
            "op":"device_search","args":{"lines":[line],"add_options":options}
        }))
    };
    let reply = search(&json!({
        "a":{"destination":"Press","groups":[{"entries":[{"protocol":"mqtt"}]}]},
        "b":{"destination":"Line","can_save":true,"groups":[{"entries":[{"protocol":"opcua_client"}]}]}
    }));
    let actions = &result(&reply)["cards"][0]["actions"];
    assert_eq!(actions.as_array().unwrap().len(), 2);
    assert_eq!(actions[0]["label"], "Add MQTT to Press");
    assert_eq!(actions[0]["kind"], "service");
    assert_eq!(actions[0]["runtimeId"], "a");
    assert_eq!(
        actions[0]["candidate"]["params"],
        json!({"broker":"host:8883","tls":true})
    );
    assert_eq!(actions[1]["runtimeId"], "b");
    assert_eq!(actions[1]["candidate"]["protocol"], "opcua_client");
    assert!(!result(&reply).to_string().contains("do-not-return"));
    let missing = search(&json!({}));
    let card = &result(&missing)["cards"][0];
    assert_eq!(card["actions"], json!([]));
    assert!(card["note"]
        .as_str()
        .unwrap()
        .contains("No available runtime"));
}

#[test]
fn device_search_duplicates_do_not_offer_another_host_or_runtime() {
    // Repeated reports update their existing card. Existing equipment remains marked, and
    // only explicitly choosing Add host can change the stored list.
    let first = device("host", &json!([board()]));
    let reply = act_json(json!({"op":"device_search","args":{
        "lines":[first,first,device("program",&json!([controller()]))],
        "computers":[{"ssh":"192.168.7.2"}],"endpoints":["192.0.2.3:9901"]
    }}));
    let cards = result(&reply)["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 2);
    for card in cards {
        assert_eq!(card["note"], "Already on canvas");
        assert_eq!(card["actions"], json!([]));
    }
}

#[test]
fn firmware_choices_require_a_real_supported_usb_identity() {
    // An ESP32-C6 name alone cannot authorize setup on an unrelated adapter or simulated port.
    let mut mock = serial("/dev/ttyUSB0", 0x303a, 0x1001);
    mock["simulated"] = json!(true);
    let reply = act_json(json!({"op":"firmware_choices","args":{"lines":[
        device("wrong-product",&json!([serial("/dev/ttyACM0",0x303a,0x1002)])),
        device("wrong-vendor",&json!([serial("/dev/ttyACM2",0x0483,0x1001)])),
        device("simulated",&json!([mock])),
        device("esp",&json!([serial("/dev/ttyACM1",0x303a,0x1001)]))
    ]}}));
    assert_eq!(
        result(&reply),
        &json!({"items":[{
            "label":"ESP32-C6","description":"/dev/ttyACM1","chip":"esp32c6","port":"/dev/ttyACM1"
        }]})
    );
    assert!(!reply.applied && !reply.refresh);
}

#[test]
fn a_program_announcement_cannot_rename_its_usb_computer() {
    // Real control discovery can announce the program without a public endpoint.
    // The USB host is still the target of Add host, regardless of record order.
    let announced = json!({"protocol":"trust_runtime","identity":{"name":"plc"}});
    for finds in [json!([announced, board()]), json!([board(), announced])] {
        let reply =
            act_json(json!({"op":"device_search","args":{"lines":[device("host",&finds)]}}));
        let card = &result(&reply)["cards"][0];
        assert_eq!(card["label"], "BeagleBone Black");
        assert!(card["protocols"]
            .as_array()
            .unwrap()
            .contains(&json!("truST runtime plc")));
        assert_eq!(
            card["actions"],
            json!([{"label":"Add host","kind":"computer","ssh":"192.168.7.2:22"}])
        );
    }
}

#[test]
fn preview_chooses_tags_only_on_the_named_runtime_and_a_responding_port() {
    // Specification 25 §2. Both programs support ADS. Only B has imported a tag.
    // The device's previously requested 851 did not answer.
    let line = device(
        "mixer",
        &json!([{"protocol":"ads","source":"ads_identify","confidence":"confirmed",
        "params":{"host":"192.0.2.7","name":"Mixer","ams_net_id":"5.1.2.3.1.1","ams_port":851,
        "responding_ads_ports":[853,852,853],"private":"do-not-return"}}]),
    );
    let groups = json!([{"entries":[{"protocol":"ads"}]}]);
    let reply = act_json(
        json!({"op":"device_search","args":{"lines":[line],"add_options":{
            "a":{"destination":"Press","can_save":true,"groups":groups},
            "b":{"destination":"Sort","can_save":true,"groups":groups,"ads_routes":[{
                "name":"existing","host":"192.0.2.7","target_net_id":"5.1.2.3.1.1","ams_port":852,
                "points":[{"symbol":"MAIN.Speed","extra":"do-not-return"}],"private":"do-not-return"
            }]}
        }}}),
    );
    let actions = &result(&reply)["cards"][0]["actions"];
    assert_eq!(actions[0]["label"], "Choose ADS tags for Press");
    assert_eq!(actions[0]["runtimeId"], "a");
    assert!(actions[0]["candidate"]["params"]
        .get("imported_ads_symbols")
        .is_none());
    assert_eq!(actions[1]["label"], "Manage ADS tags for Sort");
    assert_eq!(actions[1]["runtimeId"], "b");
    let params = &actions[1]["candidate"]["params"];
    assert_eq!(params["responding_ads_ports"], json!([852, 853]));
    assert_eq!(params["ams_port"], 852);
    assert_eq!(params["name"], "Mixer");
    assert_eq!(params["connections"][0]["name"], "existing");
    assert_eq!(
        params["imported_ads_symbols"],
        json!([{"port":852,"paths":["MAIN.Speed"]}])
    );
    assert!(!actions.to_string().contains("do-not-return"));
    assert!(!reply.applied && !reply.refresh);
}

#[test]
fn discovery_imports_require_the_owning_project_but_modbus_can_still_test_live() {
    // Specification 25 §2, §5.9. A reachable controller without files cannot
    // own an import. Adding a local program must not enable that peer's button.
    for (kind, protocol, params, reason) in [
        (
            "ads",
            "ads",
            json!({"host":"192.0.2.7","ams_net_id":"5.1.2.3.1.1","responding_ads_ports":[851]}),
            "import ADS tags",
        ),
        (
            "opcua",
            "opcua_client",
            json!({"endpoint_url":"opc.tcp://host:4840"}),
            "import OPC UA nodes",
        ),
        (
            "ethercat",
            "ethercat",
            json!({"adapter":"eth1","slot":1}),
            "add EtherCAT channels",
        ),
    ] {
        let line = device(
            "service",
            &json!([{"protocol":kind,"source":"scan","confidence":"confirmed","params":params}]),
        );
        let groups = json!([{"entries":[{"protocol":protocol}]}]);
        let mut input = json!({"op":"device_search","args":{"lines":[line],"add_options":{
            "peer":{"destination":"Remote","reachable":true,"can_save":false,"groups":groups}
        }}});
        let reply = act_json(input.clone());
        let card = &result(&reply)["cards"][0];
        assert_eq!(card["actions"], json!([]), "{protocol}");
        assert!(
            card["note"].as_str().is_some_and(|n| n.contains(reason)),
            "{card}"
        );
        input["args"]["add_options"]["local"] =
            json!({"destination":"Local","can_save":true,"groups":groups});
        let eligible = act_json(input);
        let actions = &result(&eligible)["cards"][0]["actions"];
        assert_eq!(actions.as_array().unwrap().len(), 1);
        assert_eq!(actions[0]["runtimeId"], "local");
    }
    let line = device(
        "meter",
        &json!([{"protocol":"modbus_tcp","source":"tcp_connect","confidence":"port_reachable",
        "params":{"address":"192.0.2.5:502","unit_id":1}}]),
    );
    let modbus = act_json(
        json!({"op":"device_search","args":{"lines":[line],"add_options":{
            "peer":{"destination":"Remote","reachable":true,"can_save":false,
              "groups":[{"entries":[{"protocol":"modbus_tcp"}]}]}
        }}}),
    );
    assert_eq!(
        result(&modbus)["cards"][0]["actions"][0]["runtimeId"],
        "peer"
    );
}
