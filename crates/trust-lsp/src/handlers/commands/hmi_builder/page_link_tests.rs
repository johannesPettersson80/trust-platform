//! The Link section's link and QR code (specification 39, §11.2 item 6). Every expected link is
//! written out from the specification: the address, `/hmi/<page>` or `/hmi?instance=<path>` with
//! `[`, `]` and `,` percent-encoded.

use serde_json::{json, Value};
use trust_runtime::hmi::page_link::qr_svg;

use super::answer;

fn ask(request: Value) -> Value {
    let reply = answer(request).expect("an answer");
    assert_eq!(reply["ok"], json!(true), "{reply}");
    reply
}

fn page(file: &str, address: &str) -> Value {
    ask(json!({ "action": "page", "file": file, "address": address }))
}

fn equipment(object: Value, address: &str) -> Value {
    ask(json!({ "action": "equipment", "object": object, "address": address }))
}

fn object(extra: Value) -> Value {
    let mut object = json!({ "id": "p", "type": "pump", "at": [0, 0], "size": [128, 108], "rotation": 0, "bind": {} });
    for (key, value) in extra.as_object().expect("an object") {
        object[key] = value.clone();
    }
    object
}

fn qr_of(reply: &Value) -> String {
    reply["qr"].as_str().expect("a QR code").to_string()
}

/// §11.2 item 6: a page's link is the address and `/hmi/<page>`, and its QR code holds that text
/// and nothing else. The address is written as the link holds it (a typed slash and a capital
/// scheme are gone). It catches a code of the page name, of the address alone or of the typed
/// text, a link built on the typed address, and a file named after anything but the page.
#[test]
fn a_page_has_a_link_and_a_qr_code_of_that_link() {
    let reply = page("hmi/pages/overview.toml", " HTTP://Plc.Local:8080/ ");
    assert_eq!(
        reply["subject"],
        json!({ "kind": "page", "name": "overview" })
    );
    assert_eq!(reply["address"], json!("http://Plc.Local:8080"));
    assert_eq!(reply["link"], json!("http://Plc.Local:8080/hmi/overview"));
    assert_eq!(reply["fileName"], json!("overview-link.svg"));
    assert_eq!(reply["problem"], Value::Null);
    let code = qr_of(&reply);
    assert!(code.contains("<svg"), "an SVG image");
    assert_eq!(
        code,
        qr_svg("http://Plc.Local:8080/hmi/overview").expect("a code"),
        "the code of the link"
    );
    for other in [
        "http://Plc.Local:8080",
        "overview",
        " HTTP://Plc.Local:8080/ /hmi/overview",
    ] {
        assert_ne!(code, qr_svg(other).expect("a code"), "{other}");
    }
}

/// §11.2 item 6: without an address the section has a subject and no link, no code and no reason
/// (it asks for an address). It catches a link made on an empty address, and an error that is
/// shown before anything is typed.
#[test]
fn without_an_address_there_is_a_subject_and_no_link() {
    for typed in ["", "   ", "\t\n"] {
        assert_eq!(
            page("hmi/pages/overview.toml", typed),
            json!({
                "ok": true,
                "subject": { "kind": "page", "name": "overview" },
                "address": null,
                "link": null,
                "qr": null,
                "fileName": null,
                "problem": null,
            }),
            "{typed:?}"
        );
    }
    let missing = ask(json!({ "action": "page", "file": "hmi/pages/overview.toml" }));
    assert_eq!(missing["link"], Value::Null, "no address given at all");
}

/// §11.2 item 6: an address with a credential, no scheme, or more than the server is refused with
/// its reason, and then there is no link and no code; what was typed does not come back. It
/// catches a link that carries a user name or a password, an address that is cleaned into a link
/// instead of refused, and a refusal without its reason.
#[test]
fn an_address_the_link_cannot_hold_gives_its_reason_and_no_link() {
    for (typed, reason) in [
        (
            "http://operator:secret@plc.local:8080",
            "The address holds no user name or password: a link never carries a credential.",
        ),
        (
            "plc.local:8080",
            "The address starts with http:// or https://, for example http://plc.local:8080.",
        ),
        (
            "http://plc.local:8080/hmi",
            "The address names the server only, such as http://plc.local:8080: no path, query or fragment.",
        ),
        ("http://plc.local:99999", "The port is a number from 1 to 65535."),
    ] {
        let reply = page("hmi/pages/overview.toml", typed);
        assert_eq!(reply["problem"], json!(reason), "{typed}");
        for key in ["address", "link", "qr", "fileName"] {
            assert_eq!(reply[key], Value::Null, "{typed}: {key}");
        }
        assert_eq!(reply["subject"], json!({ "kind": "page", "name": "overview" }));
        for secret in ["operator", "secret"] {
            assert!(!reply.to_string().contains(secret), "{typed}: {reply}");
        }
    }
}

/// §11.2 item 6: only a page file under `hmi/pages/` has a page link; a popup, a panel, the screen
/// file, a file in a folder of the pages, a file that is no `.toml` and the program have none. The
/// answer is then the subject null alone. It catches a link to a popup or a panel, which the
/// runtime's display does not serve as a page.
#[test]
fn only_a_page_file_has_a_page_link() {
    for file in [
        "hmi/popups/alarm.toml",
        "hmi/panels/pump.toml",
        "hmi/screen.toml",
        "hmi/pages/area/overview.toml",
        "hmi/pages/.toml",
        "hmi/pages/overview.txt",
        "hmi/pages/overview",
        "pages/overview.toml",
        "src/main.st",
        "",
    ] {
        assert_eq!(
            page(file, "http://plc.local:8080"),
            json!({ "ok": true, "subject": null }),
            "{file:?}"
        );
    }
}

/// §11.2 item 1 (`<page>` has letters, digits, `-` and `_` only): a page file whose name a link
/// cannot hold still has a section, which says why there is no link. It catches a link to a page
/// the runtime would refuse, and a section that vanishes without a word.
#[test]
fn a_page_name_a_link_cannot_hold_has_a_subject_and_a_reason() {
    let reply = page("hmi/pages/my page.toml", "http://plc.local:8080");
    assert_eq!(
        reply["subject"],
        json!({ "kind": "page", "name": "my page" })
    );
    assert_eq!(reply["address"], json!("http://plc.local:8080"));
    for key in ["link", "qr", "fileName"] {
        assert_eq!(reply[key], Value::Null, "{key}");
    }
    let problem = reply["problem"].as_str().expect("a reason");
    assert!(problem.contains("cannot name a page"), "{problem}");
}

/// §11.2 items 1 and 6: an object whose click opens a panel for an instance has the link to that
/// equipment, `<address>/hmi?instance=<path>`, whether its click names the instance, its own
/// `faceplate` and `instance` do, or its bindings do (§8.7 item 3); `[`, `]` and `,` are encoded
/// and the file name writes them `_`. It catches a path left unencoded, an instance read from the
/// wrong place, and a file named with brackets.
#[test]
fn an_object_that_opens_a_panel_for_an_instance_has_an_equipment_link() {
    let address = "http://10.0.0.5:8080";
    let bound = object(json!({
        "bind": {
            "running": { "path": "Main.P103.Running", "direction": "read" },
            "fault": { "path": "Main.P103.Fault", "direction": "read" },
        },
        "click": { "faceplate": "pump" },
    }));
    for (object, name, link, file) in [
        (
            object(json!({ "click": { "faceplate": "pump", "instance": "Main.P101" } })),
            "Main.P101",
            "http://10.0.0.5:8080/hmi?instance=Main.P101",
            "Main.P101-link.svg",
        ),
        (
            object(json!({ "faceplate": "pump", "instance": "Main.P102" })),
            "Main.P102",
            "http://10.0.0.5:8080/hmi?instance=Main.P102",
            "Main.P102-link.svg",
        ),
        (
            bound,
            "Main.P103",
            "http://10.0.0.5:8080/hmi?instance=Main.P103",
            "Main.P103-link.svg",
        ),
        (
            object(json!({ "click": { "faceplate": "pump", "instance": "Plant.Pumps[2]" } })),
            "Plant.Pumps[2]",
            "http://10.0.0.5:8080/hmi?instance=Plant.Pumps%5B2%5D",
            "Plant.Pumps_2_-link.svg",
        ),
        (
            object(json!({ "click": { "faceplate": "pump", "instance": "Plant.Grid[1,2]" } })),
            "Plant.Grid[1,2]",
            "http://10.0.0.5:8080/hmi?instance=Plant.Grid%5B1%2C2%5D",
            "Plant.Grid_1_2_-link.svg",
        ),
    ] {
        let reply = equipment(object, address);
        assert_eq!(
            reply["subject"],
            json!({ "kind": "equipment", "name": name })
        );
        assert_eq!(reply["link"], json!(link));
        assert_eq!(reply["fileName"], json!(file));
        assert_eq!(reply["address"], json!(address));
        assert_eq!(reply["problem"], Value::Null);
        assert_eq!(qr_of(&reply), qr_svg(link).expect("a code"), "{link}");
    }
}

/// §8.7 item 3, §8.9 and §11.2 item 6: an object that opens no panel for an instance has no
/// equipment link: no click, a click to a page or a popup, a panel placed on the page, and a panel
/// that needs no instance when nothing the object binds names one. It catches a link to equipment
/// that no click on the page opens.
#[test]
fn an_object_that_opens_no_panel_for_an_instance_has_no_equipment_link() {
    for object in [
        object(json!({})),
        object(json!({ "instance": "Main.P101" })),
        object(json!({ "click": { "page": "overview" }, "instance": "Main.P101" })),
        object(json!({ "click": { "popup": "alarms" } })),
        object(json!({ "type": "faceplate", "faceplate": "pump", "instance": "Main.P101" })),
        object(json!({ "click": { "faceplate": "settings" } })),
    ] {
        assert_eq!(
            equipment(object.clone(), "http://plc.local:8080"),
            json!({ "ok": true, "subject": null }),
            "{object}"
        );
    }
}

/// A request that is neither of the two is refused, so the editor shows the refusal and not an
/// empty section.
#[test]
fn a_request_of_another_kind_is_refused() {
    for request in [
        json!({ "action": "nothing" }),
        json!({ "file": "hmi/pages/overview.toml" }),
        json!({ "action": "page" }),
        json!({ "action": "page", "file": 5 }),
        json!({ "action": "equipment", "address": "http://plc.local" }),
    ] {
        let reason = answer(request.clone()).expect_err(&request.to_string());
        assert!(reason.starts_with("Invalid arguments"), "{reason}");
    }
}
