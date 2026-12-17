//! Specification 39, §11.2: a link to an HMI page or to equipment. The display asks
//! `/api/hmi/page?link=<path and query of its address>` and the runtime answers the page the link
//! chooses with what the link was: followed, unknown, or refused. Every expected value below is
//! worked out from the specification, not read from the runtime.

use serde_json::{json, Value};
use trust_runtime::config::WebAuthMode;

#[allow(dead_code)]
#[path = "web_hmi_display/support.rs"]
mod support;
use support::*;

/// The project's languages are English and Swedish, so a link can fix either (§14.5 item 2).
const SCREEN_LANGUAGES: &str = "format = 1\nsize = [1280, 720]\ntheme = \"dark\"\nsymbols = \"flat\"\nlanguages = [\"en\", \"sv\"]\n";

/// The navigation's first page (order 0), though the last by name.
const ZETA: &str = r#"format = 1
title = "Zeta"
order = 0

[[object]]
id = "zeta-pump"
type = "pump"
at = [40, 40]
size = [128, 108]

[object.click]
faceplate = "pump"
instance = "Main.P102"

[[object]]
id = "zeta-array"
type = "pump"
at = [240, 40]
size = [128, 108]

[object.click]
faceplate = "pump"
instance = "Main.Pumps[2]"
"#;

/// The second page: it opens Main.P102 too, and Main.P101 by what its object binds.
const ALPHA: &str = r#"format = 1
title = "Alpha"
order = 1

[[object]]
id = "alpha-pump"
type = "pump"
at = [40, 40]
size = [128, 108]

[object.click]
faceplate = "pump"
instance = "Main.P102"

[[object]]
id = "alpha-p101"
type = "pump"
at = [240, 40]
size = [128, 108]

[object.bind]
running = "Main.P101.Running"

[object.click]
faceplate = "pump"
"#;

/// The third page: a click to a page and a placed panel open no panel for an instance.
const PUMPS: &str = r#"format = 1
title = "Pumps"
order = 2

[[object]]
id = "to-alpha"
type = "pump"
instance = "Main.P105"
at = [40, 40]
size = [128, 108]

[object.click]
page = "alpha"

[[object]]
id = "placed"
type = "faceplate"
faceplate = "pump"
instance = "Main.P103"
at = [200, 40]
size = [400, 300]
"#;

/// A page left out of the navigation: a link reaches it all the same (§4 item 6).
const SHELF: &str = r#"format = 1
title = "Shelf"
hidden = true

[[object]]
id = "shelf-pump"
type = "pump"
at = [40, 40]
size = [128, 108]

[object.click]
faceplate = "pump"
instance = "Main.P104"
"#;

const FACEPLATE: &str = r#"format = 1
title = "Pump"
size = [400, 300]

[fields.Speed]
accepts = ["number"]

[[object]]
id = "speed"
type = "value"
at = [24, 24]
size = [200, 48]

[object.bind]
value = "$Speed"
"#;

fn links_project(name: &str) -> std::path::PathBuf {
    project(
        name,
        &[
            ("hmi/screen.toml", SCREEN_LANGUAGES),
            ("hmi/pages/zeta.toml", ZETA),
            ("hmi/pages/alpha.toml", ALPHA),
            ("hmi/pages/pumps.toml", PUMPS),
            ("hmi/pages/shelf.toml", SHELF),
            ("hmi/panels/pump.toml", FACEPLATE),
        ],
    )
}

/// A link as a browser's display sends it: percent-encoded, as the value of `link`.
fn encoded(link: &str) -> String {
    link.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// The page data the runtime answers for `link`, with the display's remembered language `lang`.
fn answer(base: &str, link: &str, lang: Option<&str>) -> Value {
    let language = lang.map(|tag| format!("&lang={tag}")).unwrap_or_default();
    let path = format!("/api/hmi/page?link={}{language}", encoded(link));
    let (status, data, _) = http_request("GET", base, &path, None, None);
    assert_eq!(status, 200, "{link}: {data}");
    data
}

fn get_status(base: &str, path: &str) -> (u16, String) {
    let mut response = ureq::get(&format!("{base}{path}"))
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .unwrap_or_else(|error| panic!("GET {path}: {error}"));
    let status = response.status().as_u16();
    (
        status,
        response.body_mut().read_to_string().unwrap_or_default(),
    )
}

fn page_name(data: &Value) -> &str {
    data["page"]["name"]
        .as_str()
        .unwrap_or_else(|| panic!("a page: {data}"))
}

/// §11.2 items 1 and 3: `/hmi`, `/hmi/` and `/hmi?` are the start link. It catches a start link
/// that is refused for its slash or its empty query, one that shows the first page by name
/// (`alpha`) and not the navigation's first (`zeta`, order 0), or one that says it was a page link.
#[test]
fn a_start_link_shows_the_start_page() {
    let running = start(&links_project("links-start"), WebAuthMode::Local, None);
    for link in ["/hmi", "/hmi/", "/hmi?"] {
        let data = answer(&running.base, link, None);
        assert_eq!(page_name(&data), "zeta", "{link}");
        assert_eq!(data["link"], json!({ "kind": "start" }), "{link}");
        assert_eq!(data["language"], json!("en"), "{link}");
    }
}

/// §11.2 items 1, 3 and 4: a page link shows that page, a hidden one too, and gives the `focus`
/// back for the display to outline; a focus that names no object is passed on and outlines
/// nothing. It catches a hidden page that a link cannot reach, a `focus` that is dropped, and a
/// page link that shows another page.
#[test]
fn a_page_link_shows_that_page_and_gives_its_focus_back() {
    let running = start(&links_project("links-page"), WebAuthMode::Local, None);
    for (link, page, outcome) in [
        ("/hmi/pumps", "pumps", json!({ "kind": "page" })),
        (
            "/hmi/pumps?focus=placed",
            "pumps",
            json!({ "kind": "page", "focus": "placed" }),
        ),
        (
            "/hmi/pumps?focus=nothing-here",
            "pumps",
            json!({ "kind": "page", "focus": "nothing-here" }),
        ),
        ("/hmi/shelf", "shelf", json!({ "kind": "page" })),
        (
            "/hmi/alpha?focus=alpha-pump&lang=en",
            "alpha",
            json!({ "kind": "page", "focus": "alpha-pump", "pinned": true }),
        ),
    ] {
        let data = answer(&running.base, link, None);
        assert_eq!(page_name(&data), page, "{link}");
        assert_eq!(data["link"], outcome, "{link}");
        assert_eq!(
            data["pages"],
            json!(["alpha", "pumps", "shelf", "zeta"]),
            "the page list is the project's, whatever the link names"
        );
    }
}

/// §11.2 item 3: a link to a page the project lacks shows the start page and says which page it
/// named, and the runtime answers 200, not "not found". It catches a 404, a missing `name`, and a
/// start page that is not the start page.
#[test]
fn a_link_to_a_page_the_project_lacks_shows_the_start_page_and_names_the_page() {
    let running = start(
        &links_project("links-unknown-page"),
        WebAuthMode::Local,
        None,
    );
    let data = answer(&running.base, "/hmi/nowhere", None);
    assert_eq!(page_name(&data), "zeta");
    assert_eq!(
        data["link"],
        json!({ "kind": "unknown_page", "name": "nowhere" })
    );
    // The same link with a focus names the same page, and the focus is not followed.
    let data = answer(&running.base, "/hmi/nowhere?focus=zeta-pump", None);
    assert_eq!(
        data["link"],
        json!({ "kind": "unknown_page", "name": "nowhere" })
    );
}

/// §11.2 item 3: an instance link shows the page of the first object that opens a panel for the
/// instance, the pages in the navigation's order and the hidden ones after them by name,
/// instances compared without regard to case, a name given as the link wrote it. It catches an
/// order by name (`alpha` before `zeta`), a case-sensitive comparison, a click to a page or a
/// placed panel that counts as opening a panel, an instance named only by bindings that is
/// missed, a hidden page that is not searched, and a `[`, `]` that is not read back.
#[test]
fn an_instance_link_opens_the_panel_of_the_first_object_that_opens_it() {
    let running = start(&links_project("links-instance"), WebAuthMode::Local, None);
    for (link, faceplate, name) in [
        ("/hmi?instance=Main.P102", "zeta/zeta-pump", "Main.P102"),
        ("/hmi?instance=main.p102", "zeta/zeta-pump", "main.p102"),
        ("/hmi?instance=Main.P101", "alpha/alpha-p101", "Main.P101"),
        ("/hmi?instance=Main.P104", "shelf/shelf-pump", "Main.P104"),
        (
            "/hmi?instance=Main.Pumps%5B2%5D",
            "zeta/zeta-array",
            "Main.Pumps[2]",
        ),
    ] {
        let data = answer(&running.base, link, None);
        let (page, _) = faceplate.split_once('/').expect("a page and an object");
        assert_eq!(page_name(&data), page, "{link}");
        assert_eq!(
            data["link"],
            json!({ "kind": "faceplate", "faceplate": faceplate, "name": name }),
            "{link}"
        );
        // The address is the one a click on that object opens (§8.7 item 4).
        let (status, popup, _) = http_request(
            "GET",
            &running.base,
            &format!("/api/hmi/popup?faceplate={faceplate}"),
            None,
            None,
        );
        assert_eq!(status, 200, "{link}: {popup}");
        assert_eq!(
            popup["popup"]["name"],
            json!(format!("faceplate:{faceplate}"))
        );
    }
}

/// §11.2 item 3: an instance that no page opens a panel for opens nothing: the start page with
/// the instance named. Main.P103 is only placed on a page (§8.9) and Main.P105 only shown by an
/// object that goes to a page, so neither is opened by a click. It catches a link that opens a
/// panel the project's pages never open.
#[test]
fn an_instance_no_page_opens_a_panel_for_shows_the_start_page_and_names_the_instance() {
    let running = start(
        &links_project("links-unknown-instance"),
        WebAuthMode::Local,
        None,
    );
    for instance in ["Main.Gone", "Main.P103", "Main.P105", "Main", "Main.P10"] {
        let data = answer(&running.base, &format!("/hmi?instance={instance}"), None);
        assert_eq!(page_name(&data), "zeta", "{instance}");
        assert_eq!(
            data["link"],
            json!({ "kind": "unknown_instance", "name": instance }),
            "{instance}"
        );
    }
}

/// §11.2 items 2 and 4: a refused link shows the start page and says `refused` and nothing more:
/// no name, no focus, no language, and nothing of its text anywhere in the answer; its `lang` is
/// not used either. It catches a refused link that is followed in part, one whose text comes back
/// (an address or a value), and one that fixes the language.
#[test]
fn a_refused_link_shows_the_start_page_and_nothing_of_the_link() {
    let running = start(&links_project("links-refused"), WebAuthMode::Local, None);
    for link in [
        "/hmi/a/b?probe=zzprobe1",
        "/hmi?path=zzprobe2",
        "/hmi/pumps?write=Main.P101.StartCmd&value=zzprobe3",
        "/hmi?instance=%25IX0.0",
        "/hmi?instance=zzprobe4:Main.X",
        "/hmi/pumps#zzprobe5",
        "/hmi/pumps?lang=sv&lang=de",
        "/hmi/pumps?lang=sv&zzprobe6=1",
        "/hmi/pumps?lang=sv&focus=",
        "/hmi?lang=sv&focus=zzprobe7",
        "/hmi/pumps?instance=Main.P102&lang=sv",
        "/hmi/zzprobe8.toml?lang=sv",
    ] {
        let data = answer(&running.base, link, None);
        assert_eq!(page_name(&data), "zeta", "{link}");
        assert_eq!(data["link"], json!({ "kind": "refused" }), "{link}");
        assert_eq!(
            data["language"],
            json!("en"),
            "{link}: its lang is not used"
        );
        assert!(
            !data.to_string().contains("zzprobe"),
            "{link}: nothing of the refused link comes back"
        );
    }
}

/// §11.2 item 4 and §14.5 item 5: `lang` fixes the language when it is one of the project's, and
/// the answer says so (`pinned`); it wins over the language the browser asked for. A `lang` the
/// project lacks fixes nothing: the browser's language applies if the project has it, else the
/// first. It catches a `lang` that is ignored, one that loses to the browser's choice, and one the
/// project lacks that is taken for a fixed language.
#[test]
fn lang_in_a_link_fixes_the_language_only_when_the_project_has_it() {
    let running = start(&links_project("links-lang"), WebAuthMode::Local, None);
    let english_key =
        "This link names the page \"{name}\", but this project has no such page. The start page is shown.";
    for (link, browser, language, pinned) in [
        ("/hmi/pumps?lang=sv", None, "sv", true),
        ("/hmi/pumps?lang=sv", Some("en"), "sv", true),
        ("/hmi/pumps?lang=en", Some("sv"), "en", true),
        ("/hmi?lang=sv", None, "sv", true),
        ("/hmi/pumps?lang=de", None, "en", false),
        ("/hmi/pumps?lang=de", Some("sv"), "sv", false),
        ("/hmi/pumps", Some("sv"), "sv", false),
        ("/hmi/pumps", Some("de"), "en", false),
        ("/hmi/pumps", None, "en", false),
    ] {
        let data = answer(&running.base, link, browser);
        assert_eq!(data["language"], json!(language), "{link} {browser:?}");
        assert_eq!(
            data["link"].get("pinned").is_some(),
            pinned,
            "{link} {browser:?}"
        );
    }
    // The message of an unknown page is one of truST's own words, in the language shown (§11.2
    // item 3, §14.5 item 1): its English wording is the key, and a language translates it.
    let data = answer(&running.base, "/hmi/nowhere?lang=sv", None);
    let swedish = data["texts"][english_key].as_str().expect("a Swedish text");
    assert_ne!(swedish, english_key, "translated");
    assert!(
        swedish.contains("{name}"),
        "the page's name goes in: {swedish}"
    );
    let data = answer(&running.base, "/hmi/nowhere", None);
    assert_eq!(data["texts"][english_key], json!(english_key));
}

/// §11.2 item 4: the answer's `link` holds a kind and, where it applies, a name, a focus, a
/// faceplate address and `pinned`, and no other key; no value of it holds a path, an address or a
/// value of the program. It catches a link answer that carries more of the PLC than the page the
/// link names.
#[test]
fn the_link_part_of_the_answer_holds_no_address_or_value() {
    let running = start(&links_project("links-keys"), WebAuthMode::Local, None);
    for link in [
        "/hmi",
        "/hmi/pumps?focus=placed&lang=sv",
        "/hmi/nowhere",
        "/hmi?instance=Main.P101&lang=sv",
        "/hmi?instance=Main.Gone",
        "/hmi/a/b",
    ] {
        let data = answer(&running.base, link, None);
        let outcome = data["link"].as_object().expect("a link outcome");
        for (key, value) in outcome {
            assert!(
                ["kind", "name", "focus", "faceplate", "pinned"].contains(&key.as_str()),
                "{link}: {key}"
            );
            let text = value.to_string();
            assert!(
                !text.contains('%') && !text.contains('='),
                "{link}: {key} = {text}"
            );
        }
    }
}

/// §11.2 item 4: `name` and `link` together are refused with 400, and the request without either
/// still answers as before. It catches a request that follows one and ignores the other.
#[test]
fn a_page_cannot_be_asked_for_by_name_and_by_link_at_once() {
    let running = start(&links_project("links-both"), WebAuthMode::Local, None);
    let (status, body) = get_status(&running.base, "/api/hmi/page?name=pumps&link=%2Fhmi");
    assert_eq!(status, 400, "{body}");
    assert!(!body.contains("zeta"), "{body}");
    let (status, _) = get_status(&running.base, "/api/hmi/page?name=pumps");
    assert_eq!(status, 200);
    let data = get_json_page(&running.base, "/api/hmi/page?name=pumps");
    assert!(data.get("link").is_none(), "no link without a link: {data}");
}

fn get_json_page(base: &str, path: &str) -> Value {
    http_request("GET", base, path, None, None).1
}

/// §11.2 item 4 and §11.1 item 4: the answer needs the Viewer role, checked before the link is
/// read, so a client that may not read learns nothing of the project's pages: the same refusal for
/// a link to a page that exists and for one to a page that does not. The HTML shell holds no data
/// and is served for any one segment. It catches a link that is read before the role is checked.
#[test]
fn the_link_answer_needs_the_viewer_role_before_the_link_is_read() {
    let running = start(
        &links_project("links-access"),
        WebAuthMode::Token,
        Some("secret"),
    );
    let mut refusals = Vec::new();
    for link in [
        "/hmi/pumps",
        "/hmi/nowhere",
        "/hmi?instance=Main.P102",
        "/hmi/a/b",
    ] {
        let path = format!("/api/hmi/page?link={}", encoded(link));
        let (status, body) = get_status(&running.base, &path);
        assert_eq!(status, 401, "{link}: {body}");
        refusals.push(body);
    }
    assert!(
        refusals.windows(2).all(|pair| pair[0] == pair[1]),
        "every refusal reads the same: {refusals:?}"
    );
    assert!(
        !refusals[0].contains("pumps") && !refusals[0].contains("zeta"),
        "{}",
        refusals[0]
    );
    let authorised = ureq::get(&format!(
        "{}/api/hmi/page?link={}",
        running.base,
        encoded("/hmi/pumps")
    ))
    .header("X-Trust-Token", "secret")
    .call()
    .expect("an authorised request");
    assert_eq!(authorised.status(), 200);
    for path in ["/hmi/nowhere", "/hmi/pumps", "/hmi"] {
        assert_eq!(get_status(&running.base, path).0, 200, "{path}");
    }
}

/// §11.2 item 3: the runtime serves the display at `/hmi`, `/hmi/` and `/hmi/<segment>` for one
/// segment without a dot, also when no page has that name, so that a link written wrongly shows
/// its message and not "not found"; a segment with a dot names a file, which the runtime does
/// not have, and a second slash is another path. It catches a display that is not served for an
/// unknown page, and one served for a path that is no link.
#[test]
fn the_display_is_served_for_one_segment_without_a_dot() {
    let running = start(&links_project("links-shell"), WebAuthMode::Local, None);
    for path in [
        "/hmi",
        "/hmi/",
        "/hmi/pumps",
        "/hmi/nowhere",
        "/hmi/NoWhere-2_x",
    ] {
        let (status, body) = get_status(&running.base, path);
        assert_eq!(status, 200, "{path}");
        assert!(body.contains("hmi-display.js"), "{path}: the display shell");
    }
    for path in ["/hmi/over.view", "/hmi/a/b", "/hmi/pumps/", "/hmio"] {
        let (status, body) = get_status(&running.base, path);
        assert_eq!(status, 404, "{path}: {body}");
    }
}

/// §11.1 item 1 and §11.2 item 3: a project without `hmi/screen.toml` has no HMI; a link to it
/// answers as the display does without a link, and a page file that does not load shows its
/// errors for the link that names it. It catches a link that hides the errors of a broken page.
#[test]
fn a_link_answers_as_the_display_does_without_a_page_or_with_a_broken_one() {
    let without = project("links-no-hmi", &[]);
    let running = start(&without, WebAuthMode::Local, None);
    let data = answer(&running.base, "/hmi/pumps", None);
    assert_eq!(data["screen"], Value::Null);
    assert_eq!(data["page"], Value::Null);

    let broken = project(
        "links-broken",
        &[
            ("hmi/screen.toml", SCREEN_LANGUAGES),
            ("hmi/pages/zeta.toml", ZETA),
            ("hmi/pages/broken.toml", "format = 1\n[[object]]\nid = 5\n"),
        ],
    );
    let running = start(&broken, WebAuthMode::Local, None);
    let data = answer(&running.base, "/hmi/broken", None);
    assert_eq!(data["link"], json!({ "kind": "page" }));
    assert_eq!(data["page"], Value::Null, "the page does not load");
    let errors = data["errors"].as_array().expect("its errors");
    assert!(
        errors
            .iter()
            .any(|error| error["file"] == json!("hmi/pages/broken.toml")),
        "{data}"
    );
}
