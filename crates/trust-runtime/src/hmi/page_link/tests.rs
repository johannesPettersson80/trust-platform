//! Specification 39, §11.2: the form of a link, what is refused, the link and the QR code the HMI
//! Builder offers, and which object opens the panel of an instance.

use super::*;
use crate::hmi::page_files::parse_page;

fn page(name: &str, focus: Option<&str>) -> LinkTarget {
    LinkTarget::Page {
        name: name.to_string(),
        focus: focus.map(str::to_string),
    }
}

fn equipment(instance: &str) -> LinkTarget {
    LinkTarget::Equipment {
        instance: instance.to_string(),
    }
}

/// §11.2 item 1: each of the three forms is followed, its view parameters in either order. It
/// catches a form that is left out, a parameter order that matters, a `%5B` that is not read as
/// `[`, a start link that needs no slash, and a language that is dropped.
#[test]
fn every_form_of_a_link_is_followed() {
    let longest = "a".repeat(64);
    let cases = [
        ("/hmi".to_string(), LinkTarget::Start, None),
        ("/hmi/".to_string(), LinkTarget::Start, None),
        ("/hmi?".to_string(), LinkTarget::Start, None),
        ("/hmi/?lang=en".to_string(), LinkTarget::Start, Some("en")),
        ("/hmi/overview".to_string(), page("overview", None), None),
        ("/hmi/Pump_2-b".to_string(), page("Pump_2-b", None), None),
        (format!("/hmi/{longest}"), page(&longest, None), None),
        (
            "/hmi/overview?lang=sv".to_string(),
            page("overview", None),
            Some("sv"),
        ),
        (
            "/hmi/overview?focus=p-101".to_string(),
            page("overview", Some("p-101")),
            None,
        ),
        (
            "/hmi/overview?focus=p-101&lang=zh-Hans".to_string(),
            page("overview", Some("p-101")),
            Some("zh-Hans"),
        ),
        (
            "/hmi/overview?lang=pt-BR&focus=p-101".to_string(),
            page("overview", Some("p-101")),
            Some("pt-BR"),
        ),
        (
            "/hmi?instance=Main.P101".to_string(),
            equipment("Main.P101"),
            None,
        ),
        (
            "/hmi?instance=Plant.Pumps%5B2%5D".to_string(),
            equipment("Plant.Pumps[2]"),
            None,
        ),
        (
            "/hmi?instance=Plant.Pumps[1,2]".to_string(),
            equipment("Plant.Pumps[1,2]"),
            None,
        ),
        (
            "/hmi?instance=Plant.Pumps%5B1%2C2%5D&lang=de".to_string(),
            equipment("Plant.Pumps[1,2]"),
            Some("de"),
        ),
    ];
    for (link, target, language) in cases {
        assert_eq!(
            parse(&link),
            Ok(PageLink {
                target,
                language: language.map(str::to_string)
            }),
            "{link}"
        );
    }
}

/// §11.2 item 2: everything else is refused, each for its own reason. It catches a form that is
/// read too loosely (a slash after a page, a dot, a decoded path, a parameter that only looks like
/// one of ours), a direct address, a runtime identity or a space in a path, a value that is
/// decoded wrongly (`%+5`, a lone `%`, a byte that is no UTF-8), and a combination of
/// parameters the spec does not allow. Each refusal has its own reason, so a link refused for the
/// wrong reason, such as a length limit that hides a missing check, is found.
#[test]
fn every_other_link_is_refused_for_its_own_reason() {
    use Refusal::{Combination, Empty, Fragment, Parameter, Path, Repeated, TooLong, Value};
    let name_of_65 = format!("/hmi/{}", "a".repeat(65));
    let path_of_257 = format!("/hmi?instance={}", "a".repeat(257));
    let too_long = format!("/hmi/overview?focus={}", "a".repeat(2100));
    let cases = [
        // Another path.
        ("", Path),
        ("/", Path),
        ("/hmio", Path),
        ("hmi/overview", Path),
        ("/HMI/overview", Path),
        ("/api/hmi/page", Path),
        ("http://plc.local:8080/hmi", Path),
        ("/hmi/a/b", Path),
        ("/hmi/overview/", Path),
        ("/hmi/over.view", Path),
        ("/hmi/..", Path),
        ("/hmi/%2e%2e", Path),
        ("/hmi/over%76iew", Path),
        ("/hmi/über", Path),
        (name_of_65.as_str(), Path),
        // Another parameter, or one without a value sign.
        ("/hmi?path=Main.Speed", Parameter),
        ("/hmi/overview?value=5", Parameter),
        ("/hmi/overview?write=Main.X&value=1", Parameter),
        ("/hmi/overview?address=%25MW0", Parameter),
        ("/hmi?%25IX0.0", Parameter),
        ("/hmi/overview?lang", Parameter),
        ("/hmi/overview?lang=sv&", Parameter),
        ("/hmi/overview?&lang=sv", Parameter),
        ("/hmi/overview?LANG=sv", Parameter),
        ("/hmi/overview?l%61ng=sv", Parameter),
        // A parameter without a value, or given twice.
        ("/hmi/overview?lang=", Empty),
        ("/hmi/overview?focus=", Empty),
        ("/hmi?instance=", Empty),
        ("/hmi/overview?lang=sv&lang=de", Repeated),
        ("/hmi/overview?focus=a&focus=b", Repeated),
        ("/hmi?instance=Main.A&instance=Main.B", Repeated),
        // A fragment, and a link that is too long.
        ("/hmi/overview#top", Fragment),
        ("/hmi/overview?lang=sv#top", Fragment),
        (too_long.as_str(), TooLong),
        // A value that does not fit its form.
        ("/hmi?instance=%25IX0.0", Value),
        ("/hmi?instance=%IX0.0", Value),
        ("/hmi?instance=peer:Main.X", Value),
        ("/hmi?instance=Main.P101%20", Value),
        ("/hmi?instance=Main.P101%22", Value),
        ("/hmi?instance=Main+P101", Value),
        ("/hmi?instance=Main..P101", Value),
        ("/hmi?instance=Main.P101[", Value),
        ("/hmi?instance=1Main", Value),
        ("/hmi?instance=Main.P%00", Value),
        ("/hmi?instance=Main.P%C3%A5", Value),
        ("/hmi?instance=Main.P%C3", Value),
        ("/hmi?instance=Main.P%zz", Value),
        ("/hmi?instance=Main.P%4", Value),
        ("/hmi?instance=Main.P%+5", Value),
        (path_of_257.as_str(), Value),
        ("/hmi/overview?lang=sv_SE", Value),
        ("/hmi/overview?lang=x", Value),
        ("/hmi/overview?focus=a%20b", Value),
        ("/hmi/overview?focus=a.b", Value),
        // Parameters that do not go together.
        ("/hmi/overview?instance=Main.P101", Combination),
        ("/hmi?focus=p-101", Combination),
        ("/hmi/?focus=p-101", Combination),
        ("/hmi?instance=Main.P101&focus=p-101", Combination),
    ];
    for (link, reason) in cases {
        assert_eq!(parse(link), Err(reason), "{link}");
    }
}

/// §11.2 item 1: an instance path is a member path of names and array indices. It catches a path
/// that names a direct address, a runtime's identity, a space or a quotation mark, an empty
/// name, a missing bracket, a name that starts with a digit, and one past 256 characters.
#[test]
fn an_instance_path_is_a_member_path_and_nothing_else() {
    for path in [
        "Main.P101",
        "main.p101",
        "Plant.Line1.Pump_3",
        "Plant.Pumps[2]",
        "Plant.Pumps[1,2]",
        "Plant.Pumps[-1]",
        "_hidden.x",
        "a",
    ] {
        assert!(is_instance_path(path), "{path}");
    }
    let too_long = "a".repeat(257);
    for path in [
        "",
        "%IX0.0",
        "%MW10",
        "peer:Main.P101",
        "Main.P101.",
        ".Main",
        "Main..P101",
        "Main P101",
        "Main.\"P101\"",
        "Main.P101[",
        "Main.P101[x]",
        "1Main",
        "Main/P101",
        too_long.as_str(),
    ] {
        assert!(!is_instance_path(path), "{path}");
    }
}

/// §11.2 item 6: the runtime's address is the server alone, and never holds a credential. It
/// catches an address that keeps a user name or a password, a path or a query, a port that is not
/// one, a host that is empty, and an IPv6 address without brackets.
#[test]
fn the_address_is_the_web_server_alone() {
    for (typed, written) in [
        ("http://plc.local:8080", "http://plc.local:8080"),
        ("  http://plc.local:8080/  ", "http://plc.local:8080"),
        ("HTTPS://Plc.Local", "https://Plc.Local"),
        ("http://10.0.0.5:80", "http://10.0.0.5:80"),
        ("http://10.0.0.5:0080", "http://10.0.0.5:80"),
        (
            "https://line-1_a.example.com:8443",
            "https://line-1_a.example.com:8443",
        ),
        ("http://[::1]:8080", "http://[::1]:8080"),
        ("http://[fd00::1]", "http://[fd00::1]"),
    ] {
        assert_eq!(address(typed).as_deref(), Ok(written), "{typed}");
    }
    let credential = address("http://operator:secret@plc.local:8080").expect_err("a credential");
    assert_eq!(
        credential,
        "The address holds no user name or password: a link never carries a credential."
    );
    assert_eq!(
        address("http://plc.local:8080@elsewhere").as_ref(),
        Err(&credential)
    );
    for typed in [
        "plc.local:8080",
        "ftp://plc.local",
        "//plc.local",
        "",
        "http://",
        "http://:8080",
        "http://plc.local/hmi",
        "http://plc.local//",
        "http://plc.local?x=1",
        "http://plc.local#top",
        "http://pl c.local",
        "http://plc.local:",
        "http://plc.local:0",
        "http://plc.local:65536",
        "http://plc.local:80a",
        "http://plc.local:+80",
        "http://::1",
        "http://[::1",
        "http://[::1]8080",
        "http://[]:80",
        "http://[fe80::1%eth0]",
        "http://-plc.local",
        "http://plc..local",
    ] {
        assert!(address(typed).is_err(), "{typed}");
    }
}

/// §11.2 item 6: the link the Builder shows is the address and one of the two forms, with `[`, `]`
/// and `,` of a path encoded, and a link it makes is read back as the subject it was made for. It
/// catches a path that is left unencoded, a subject that is made into another one, and a page or
/// an instance that cannot be linked but is not refused.
#[test]
fn the_builder_makes_links_that_are_read_back_as_their_subject() {
    let address = "http://plc.local:8080";
    let cases = [
        (
            Subject::Page("overview"),
            "http://plc.local:8080/hmi/overview",
            page("overview", None),
        ),
        (
            Subject::Equipment("Main.P101"),
            "http://plc.local:8080/hmi?instance=Main.P101",
            equipment("Main.P101"),
        ),
        (
            Subject::Equipment("Plant.Pumps[2]"),
            "http://plc.local:8080/hmi?instance=Plant.Pumps%5B2%5D",
            equipment("Plant.Pumps[2]"),
        ),
        (
            Subject::Equipment("Plant.Pumps[1,2]"),
            "http://plc.local:8080/hmi?instance=Plant.Pumps%5B1%2C2%5D",
            equipment("Plant.Pumps[1,2]"),
        ),
    ];
    for (subject, expected, target) in cases {
        let made = link(address, subject).expect("a link");
        assert_eq!(made, expected);
        let read = parse(made.strip_prefix(address).expect("starts with the address"));
        assert_eq!(
            read,
            Ok(PageLink {
                target,
                language: None
            })
        );
    }
    let name_of_65 = "a".repeat(65);
    for page in ["", "a b", "over.view", "a/b", name_of_65.as_str()] {
        let reason = link(address, Subject::Page(page)).expect_err(page);
        assert!(reason.contains("cannot name a page"), "{page}: {reason}");
    }
    for path in ["", "%IX0.0", "peer:Main.X", "Main P101"] {
        let reason = link(address, Subject::Equipment(path)).expect_err(path);
        assert!(
            reason.contains("is not an instance path"),
            "{path}: {reason}"
        );
    }
}

/// §11.2 item 6: the QR code holds the link's text and nothing else, at error correction level Q.
/// The expected code is made here from the literal link, not from what `link` returns, so a code
/// of another text (the address alone, the path alone, another page, a trailing space) or of
/// another level differs.
#[test]
fn the_qr_code_holds_the_link_and_nothing_else() {
    let made = link("http://plc.local:8080", Subject::Page("overview")).expect("a link");
    assert_eq!(made, "http://plc.local:8080/hmi/overview");
    let expected =
        QrCode::with_error_correction_level(b"http://plc.local:8080/hmi/overview", EcLevel::Q)
            .expect("the link fits a code");
    let drawn = qr_svg(&made).expect("a code");
    assert_eq!(
        drawn,
        expected
            .render::<svg::Color>()
            .min_dimensions(256, 256)
            .build()
    );
    assert!(
        drawn.contains("<svg") && drawn.contains("viewBox"),
        "an image"
    );
    for other in [
        "http://plc.local:8080",
        "/hmi/overview",
        "http://plc.local:8080/hmi/trends",
        "http://plc.local:8080/hmi/overview ",
    ] {
        assert_ne!(qr_svg(other).expect("a code"), drawn, "{other}");
    }
    let medium = QrCode::with_error_correction_level(made.as_bytes(), EcLevel::M).expect("a code");
    assert_ne!(
        medium
            .render::<svg::Color>()
            .min_dimensions(256, 256)
            .build(),
        drawn,
        "level Q, not M"
    );
    let reason = qr_svg(&"a".repeat(1700)).expect_err("too much for a code");
    assert!(
        reason.starts_with("The link does not fit a QR code"),
        "{reason}"
    );
}

const PANELS: &str = r#"format = 1
title = "Pumps"

[[object]]
id = "bad id"
type = "pump"
instance = "Main.P201"
faceplate = "plant-run"
at = [0, 0]
size = [128, 108]

[[object]]
id = "p-201"
type = "pump"
instance = "Main.P201"
faceplate = "plant-run"
at = [0, 0]
size = [128, 108]

[[object]]
id = "p-201-again"
type = "pump"
instance = "Main.P201"
faceplate = "plant-run"
at = [200, 0]
size = [128, 108]

[[object]]
id = "fan"
type = "fan"
at = [400, 0]
size = [128, 108]

[object.bind]
running = "Main.P202.Running"
speed = "Main.P202.Speed"

[object.click]
faceplate = "plant-run"

[[object]]
id = "to-trends"
type = "pump"
instance = "Main.P203"
at = [600, 0]
size = [128, 108]

[object.click]
page = "trends"

[[object]]
id = "placed"
type = "faceplate"
faceplate = "plant-run"
instance = "Main.P204"
at = [800, 0]
size = [400, 300]

[[object]]
id = "plain"
type = "pump"
instance = "Main.P205"
at = [1200, 0]
size = [128, 108]
"#;

/// §11.2 item 3: the object that opens the panel of an instance is the first one in file order
/// whose click opens it, found without regard to case, by the instance its click names or else
/// by the one its bindings name. It catches an object whose id a faceplate address cannot hold, a
/// click that goes to a page, a panel that is placed on the page, an object that only shows an
/// instance, and a case-sensitive comparison.
#[test]
fn the_object_that_opens_an_instances_panel_is_found() {
    let page = parse_page("hmi/pages/pumps.toml", PANELS).expect("the page loads");
    for (instance, id) in [
        ("Main.P201", Some("p-201")),
        ("main.p201", Some("p-201")),
        ("MAIN.P201", Some("p-201")),
        ("Main.P202", Some("fan")),
        ("Main.P203", None),
        ("Main.P204", None),
        ("Main.P205", None),
        ("Main.P206", None),
        ("Main", None),
        ("Main.P20", None),
    ] {
        assert_eq!(opens_panel_for(&page, instance), id, "{instance}");
    }
}

/// §8.7 item 3: the instance a click opens a panel for is the one the click names, else the one
/// the object's bindings name. It catches a placed panel that opens something, and a click that
/// opens a popup or a page.
#[test]
fn a_click_opens_the_panel_of_the_instance_it_names_or_its_bindings_name() {
    let page = parse_page("hmi/pages/pumps.toml", PANELS).expect("the page loads");
    let opened: Vec<(&str, Option<String>)> = page
        .objects
        .iter()
        .map(|object| (object.id.as_str(), opened_instance(object)))
        .collect();
    assert_eq!(
        opened,
        [
            ("bad id", Some("Main.P201".to_string())),
            ("p-201", Some("Main.P201".to_string())),
            ("p-201-again", Some("Main.P201".to_string())),
            ("fan", Some("Main.P202".to_string())),
            ("to-trends", None),
            ("placed", None),
            ("plain", None),
        ]
    );
}
