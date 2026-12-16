//! Following a link (specification 39, §11.2): the display sends the path and query of its address,
//! and the runtime answers with the page data of §11.1 for the page the link chooses, with what
//! the link was and what the display does with it. A link that names a page or equipment the
//! project lacks, or that is refused, chooses the start page and says so; nothing of a refused
//! link is used.

use serde_json::{json, Value};

use crate::hmi::access::config::WriteRule;
use crate::hmi::page_link::{self, LinkTarget};

use super::data::page_data;
use super::files::HmiFiles;

/// The page data for the link `link` (§11.2 item 4): the page it chooses, else the start page,
/// and `link`, which says `kind` (`start`, `page` or `faceplate` when it was followed;
/// `unknown_page`, `unknown_instance` or `refused` when it was not), what an unknown link named
/// (`name`), the object a page link asks to outline (`focus`), the panel an instance link opens
/// (`faceplate`, `<page>/<object id>`), and whether its `lang` fixed the language (`pinned`).
/// `language` is the one the browser asked for; a language the link fixes and the project has is
/// used instead.
pub(super) fn linked_page_data(
    files: &HmiFiles,
    link: &str,
    language: Option<&str>,
    policy: &[WriteRule],
    type_of: &dyn Fn(&str) -> Option<String>,
) -> (u16, Value) {
    let followed = page_link::parse(link).ok();
    let pinned = followed
        .as_ref()
        .and_then(|followed| followed.language.as_deref())
        .filter(|tag| has_language(files, tag))
        .map(str::to_string);
    let (page, mut outcome) = match followed.map(|followed| followed.target) {
        None => (None, json!({ "kind": "refused" })),
        Some(LinkTarget::Start) => (None, json!({ "kind": "start" })),
        Some(LinkTarget::Page { name, focus }) if files.page(&name).is_some() => {
            let mut answer = json!({ "kind": "page" });
            if let Some(focus) = focus {
                answer["focus"] = json!(focus);
            }
            (Some(name), answer)
        }
        Some(LinkTarget::Page { name, .. }) => {
            (None, json!({ "kind": "unknown_page", "name": name }))
        }
        Some(LinkTarget::Equipment { instance }) => match opening_object(files, &instance) {
            Some((page, object)) => {
                let address = format!("{page}/{object}");
                let opened = json!({ "kind": "faceplate", "faceplate": address, "name": instance });
                (Some(page), opened)
            }
            None => (
                None,
                json!({ "kind": "unknown_instance", "name": instance }),
            ),
        },
    };
    if pinned.is_some() {
        outcome["pinned"] = json!(true);
    }
    let language = pinned.as_deref().or(language);
    let (status, mut data) = page_data(files, page.as_deref(), language, policy, type_of);
    data["link"] = outcome;
    (status, data)
}

/// Whether the project's screen lists the language `tag` (§14.5 item 2).
fn has_language(files: &HmiFiles, tag: &str) -> bool {
    files
        .screen()
        .is_ok_and(|screen| screen.languages.iter().any(|known| known == tag))
}

/// The page and the object that open the panel of `instance`: the first page in the navigation's
/// order (§4 item 6) and then the hidden ones by name, and on it the first object that opens it
/// (§11.2 item 3).
fn opening_object(files: &HmiFiles, instance: &str) -> Option<(String, String)> {
    let mut names: Vec<String> = files
        .navigation()
        .iter()
        .filter_map(|entry| entry["name"].as_str().map(str::to_string))
        .collect();
    for name in files.page_names() {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.into_iter().find_map(|name| {
        let page = files.page(&name)?.ok()?;
        let object = page_link::opens_panel_for(&page, instance)?.to_string();
        Some((name, object))
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::super::files::{is_page_name, HmiFiles};
    use super::linked_page_data;
    use crate::hmi::page_link::is_name;

    /// §11.2 items 3 and 4, on the shipped HMI equipment example: the links of the HMI guide
    /// ("Links and QR codes") are followed as it says. The start page is `overview`, the first of
    /// the navigation (order 0); each of its five equipment objects opens the panel of its
    /// instance, `overview/<object id>`; an instance no page opens a panel for and a page the
    /// project lacks show the start page and say so. It catches an example whose pages or
    /// equipment a link cannot reach, and a guide that describes links the runtime does not follow.
    #[test]
    fn the_links_of_the_hmi_equipment_example_reach_its_pages_and_equipment() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/hmi_equipment");
        let files = HmiFiles::new(root);
        let follow = |link: &str| {
            let (status, data) = linked_page_data(&files, link, None, &[], &|_| None);
            assert_eq!(status, 200, "{link}");
            let page = data["page"]["name"].as_str().map(str::to_string);
            (page, data["link"].clone())
        };
        let overview = || Some("overview".to_string());
        assert_eq!(follow("/hmi"), (overview(), json!({ "kind": "start" })));
        assert_eq!(
            follow("/hmi/alarms"),
            (Some("alarms".to_string()), json!({ "kind": "page" }))
        );
        assert_eq!(
            follow("/hmi/overview?focus=lic-101"),
            (overview(), json!({ "kind": "page", "focus": "lic-101" }))
        );
        for (instance, object) in [
            ("Main.P101", "p-101"),
            ("Main.FV101", "fv-101"),
            ("Main.T101", "t-101"),
            ("Main.LT101", "lt-101"),
            ("Main.LIC101", "lic-101"),
        ] {
            assert_eq!(
                follow(&format!("/hmi?instance={instance}")),
                (
                    overview(),
                    json!({
                        "kind": "faceplate",
                        "faceplate": format!("overview/{object}"),
                        "name": instance,
                    })
                ),
                "{instance}"
            );
        }
        assert_eq!(
            follow("/hmi?instance=Main.Pump7"),
            (
                overview(),
                json!({ "kind": "unknown_instance", "name": "Main.Pump7" })
            )
        );
        assert_eq!(
            follow("/hmi/nowhere"),
            (
                overview(),
                json!({ "kind": "unknown_page", "name": "nowhere" })
            )
        );
    }

    /// §11.1 item 1: the name a link holds is a page name by the rule the runtime's page files
    /// follow. It catches the link grammar and the files' rule drifting apart, so that a link
    /// names a page the runtime does not serve, or the runtime serves a page no link can name.
    #[test]
    fn a_link_names_a_page_by_the_rule_of_the_page_files() {
        let longest = "a".repeat(64);
        let too_long = "a".repeat(65);
        for name in [
            "overview",
            "Pump_2-b",
            "9",
            "-",
            "_",
            "",
            "a b",
            "a.b",
            "a/b",
            "über",
            "a%20b",
            longest.as_str(),
            too_long.as_str(),
        ] {
            assert_eq!(is_name(name), is_page_name(name), "{name:?}");
        }
    }
}
