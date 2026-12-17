//! A page's or equipment's link and its QR code (specification 39, §11.2 item 6): what the HMI
//! Builder's **Link** section shows, copies and saves. The extension passes the runtime's address as
//! it was typed (or the web server of the selected run target) and what the link is for; the answer
//! is the link and the code. The editor keeps no rule of its own (AGENTS.md).
//!
//! - `page { file, address }`: the page being edited, `file` being its path in the project,
//!   `hmi/pages/<name>.toml`. A popup or a panel file has no page link.
//! - `equipment { object, address }`: an object of the page, as the page model gives it. It has an
//!   equipment link when its click opens a panel for an instance (§8.7 item 3); a panel placed on
//!   the page (§8.9) opens nothing.
//!
//! Both answer `{ ok: true, subject, address, link, qr, fileName, problem }`:
//! - `subject`: `{ kind: "page" | "equipment", name }`, or null when nothing can be linked, and
//!   then nothing else is given;
//! - `address`: the runtime's address as the link holds it (`http://plc.local:8080`), null when none
//!   was given or the one given is refused;
//! - `link`, `qr` and `fileName`: the link, its QR code as an SVG image, and the name the code is
//!   saved under, `<page or instance>-link.svg` with `[`, `]` and `,` written `_`; null while there
//!   is no link;
//! - `problem`: why there is no link although there is a subject, in words (the address is
//!   refused, or the page's name cannot be part of a link); null when there is a link, or no
//!   address yet.

use serde::Deserialize;
use serde_json::{json, Value};
use trust_runtime::hmi::faceplate_fit::opened_instance;
use trust_runtime::hmi::page_files::HmiObject;
use trust_runtime::hmi::page_link::{self as runtime_link, Subject};

use super::decode;

/// Where a project's page files are.
const PAGES_FOLDER: &str = "hmi/pages/";

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Args {
    Page {
        file: String,
        #[serde(default)]
        address: String,
    },
    Equipment {
        object: Box<HmiObject>,
        #[serde(default)]
        address: String,
    },
}

/// What a link is made for.
enum Target {
    /// A page, by its file name without `.toml`.
    Page(String),
    /// The panel of an instance, by its member path.
    Equipment(String),
}

impl Target {
    fn kind(&self) -> &'static str {
        match self {
            Self::Page(_) => "page",
            Self::Equipment(_) => "equipment",
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Page(name) | Self::Equipment(name) => name,
        }
    }

    fn subject(&self) -> Subject<'_> {
        match self {
            Self::Page(name) => Subject::Page(name),
            Self::Equipment(path) => Subject::Equipment(path),
        }
    }

    /// The name of the file the QR code is saved to: the subject's name, where `[`, `]` and `,` of
    /// an instance path are written `_`.
    fn file_name(&self) -> String {
        let name: String = self
            .name()
            .chars()
            .map(|character| match character {
                '[' | ']' | ',' => '_',
                other => other,
            })
            .collect();
        format!("{name}-link.svg")
    }
}

/// The answer of `trust-lsp.hmiPageLink`.
pub(super) fn answer(argument: Value) -> Result<Value, String> {
    let (target, typed) = match decode(argument)? {
        Args::Page { file, address } => (page_of(&file).map(Target::Page), address),
        Args::Equipment { object, address } => {
            (opened_instance(&object).map(Target::Equipment), address)
        }
    };
    Ok(match target {
        Some(target) => made(&target, &typed),
        None => json!({ "ok": true, "subject": null }),
    })
}

/// The page whose file is `file`, `hmi/pages/<name>.toml`; none for any other file.
fn page_of(file: &str) -> Option<String> {
    let name = file.strip_prefix(PAGES_FOLDER)?.strip_suffix(".toml")?;
    (!name.is_empty() && !name.contains('/')).then(|| name.to_string())
}

/// The answer for `target` at the address `typed`.
fn made(target: &Target, typed: &str) -> Value {
    let subject = json!({ "kind": target.kind(), "name": target.name() });
    let without_link = |address: Option<&str>, problem: Option<String>| {
        json!({
            "ok": true,
            "subject": subject,
            "address": address,
            "link": null,
            "qr": null,
            "fileName": null,
            "problem": problem,
        })
    };
    if typed.trim().is_empty() {
        return without_link(None, None);
    }
    let address = match runtime_link::address(typed) {
        Ok(address) => address,
        Err(reason) => return without_link(None, Some(reason)),
    };
    let link = match runtime_link::link(&address, target.subject()) {
        Ok(link) => link,
        Err(reason) => return without_link(Some(&address), Some(reason)),
    };
    let qr = match runtime_link::qr_svg(&link) {
        Ok(qr) => qr,
        Err(reason) => return without_link(Some(&address), Some(reason)),
    };
    json!({
        "ok": true,
        "subject": subject,
        "address": address,
        "link": link,
        "qr": qr,
        "fileName": target.file_name(),
        "problem": null,
    })
}

#[cfg(test)]
#[path = "page_link_tests.rs"]
mod tests;
