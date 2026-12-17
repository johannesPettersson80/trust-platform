//! Links to an HMI page or to equipment (specification 39, §11.2).
//!
//! A link is the runtime's web address followed by `/hmi`, `/hmi/<page>` or
//! `/hmi?instance=<path>`; `lang` and `focus` are its only view parameters. This module is the one
//! place that knows that form: the runtime reads the link the display forwards ([`parse`]), and the
//! language server makes a link and its QR code for the HMI Builder ([`link`], [`qr_svg`]). A link
//! names a page or a machine and never a PLC address, a tag or a value, so what a link can open is
//! only what the project's pages offer.

use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};

use crate::hmi::faceplate_fit::opened_instance;
use crate::hmi::member_paths::MemberPath;
use crate::hmi::page_files::{is_language_tag, HmiPage};

mod address;

pub use address::address;

#[cfg(test)]
mod tests;

/// The longest link that is read, in characters (§11.2 item 2).
const MAX_LINK: usize = 2048;
/// The longest page name or object id (§11.1 item 1).
const MAX_NAME: usize = 64;
/// The longest instance path (§11.2 item 1).
const MAX_PATH: usize = 256;

/// What a link names (§11.2 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// `/hmi`: the start page.
    Start,
    /// `/hmi/<page>`, with the object to outline.
    Page {
        /// The page's file name without `.toml`.
        name: String,
        /// The object the page outlines for five seconds.
        focus: Option<String>,
    },
    /// `/hmi?instance=<path>`: the panel of a function block instance.
    Equipment {
        /// The instance's member path.
        instance: String,
    },
}

/// A link that is followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLink {
    /// What it names.
    pub target: LinkTarget,
    /// The language it fixes, a well-formed language tag.
    pub language: Option<String>,
}

/// Why a link is refused (§11.2 item 2). The display never shows a refused link or its reason; the
/// reasons tell the tests apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// More than 2,048 characters.
    TooLong,
    /// A `#` fragment.
    Fragment,
    /// A path that is not `/hmi` or `/hmi/<page>`.
    Path,
    /// A parameter other than `lang`, `focus` and `instance`, or one without `=`.
    Parameter,
    /// A parameter without a value.
    Empty,
    /// A parameter given twice.
    Repeated,
    /// A value that does not fit its form.
    Value,
    /// `focus` without a page, or `instance` with a page or with `focus`.
    Combination,
}

/// Reads a link: the path and query of the address a browser was sent to, such as
/// `/hmi/overview?lang=sv`.
///
/// # Errors
///
/// The [`Refusal`] of a link that is not one of the forms of §11.2 item 1.
pub fn parse(link: &str) -> Result<PageLink, Refusal> {
    if link.len() > MAX_LINK {
        return Err(Refusal::TooLong);
    }
    if link.contains('#') {
        return Err(Refusal::Fragment);
    }
    let (path, query) = match link.split_once('?') {
        Some((path, query)) => (path, query),
        None => (link, ""),
    };
    let page = match path {
        "/hmi" | "/hmi/" => None,
        _ => Some(
            path.strip_prefix("/hmi/")
                .filter(|name| is_name(name))
                .ok_or(Refusal::Path)?,
        ),
    };
    let (mut language, mut focus, mut instance) = (None, None, None);
    // `/hmi?` has no parameters; `/hmi?a=1&` has an empty one, which is refused.
    let parts: Vec<&str> = if query.is_empty() {
        Vec::new()
    } else {
        query.split('&').collect()
    };
    for part in parts {
        let (key, value) = part.split_once('=').ok_or(Refusal::Parameter)?;
        let (slot, fits): (&mut Option<String>, fn(&str) -> bool) = match key {
            "lang" => (&mut language, is_language_tag),
            "focus" => (&mut focus, is_name),
            "instance" => (&mut instance, is_instance_path),
            _ => return Err(Refusal::Parameter),
        };
        if value.is_empty() {
            return Err(Refusal::Empty);
        }
        if slot.is_some() {
            return Err(Refusal::Repeated);
        }
        let value = decode(value).filter(|value| fits(value));
        *slot = Some(value.ok_or(Refusal::Value)?);
    }
    let target = match (page, focus, instance) {
        (None, None, None) => LinkTarget::Start,
        (None, None, Some(instance)) => LinkTarget::Equipment { instance },
        (Some(name), focus, None) => LinkTarget::Page {
            name: name.to_string(),
            focus,
        },
        _ => return Err(Refusal::Combination),
    };
    Ok(PageLink { target, language })
}

/// Whether `name` can be a page name or an object id in a link: letters, digits, `-` and `_`, at
/// most 64 (§4 item 6, §11.1 item 1).
#[must_use]
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Whether `path` can name an instance in a link: a member path (§7.2) of names and array indices,
/// at most 256 characters, with no direct address (`%IX0.0`), no runtime identity (`peer:Main.X`)
/// and no space.
#[must_use]
pub fn is_instance_path(path: &str) -> bool {
    path.len() <= MAX_PATH
        && path.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'[' | b']' | b',' | b'-')
        })
        && MemberPath::parse(path).is_ok()
}

/// The text a query's value stands for: `%XX` is a byte, and the bytes must be UTF-8. `None` for a
/// `%` without two hexadecimal digits.
fn decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digits = bytes.get(at + 1..at + 3)?;
            if !digits.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            let digits = std::str::from_utf8(digits).ok()?;
            decoded.push(u8::from_str_radix(digits, 16).ok()?);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// What a link is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject<'a> {
    /// A page, by its file name without `.toml`.
    Page(&'a str),
    /// The panel of an instance, by its member path.
    Equipment(&'a str),
}

/// The link to `subject` at `address`, as the HMI Builder offers it (§11.2 item 6):
/// `<address>/hmi/<page>` or `<address>/hmi?instance=<path>` with `[`, `]` and `,` in the path
/// percent-encoded. `address` is one [`address`] accepts.
///
/// # Errors
///
/// A page name or an instance path that a link cannot hold, in words.
pub fn link(address: &str, subject: Subject<'_>) -> Result<String, String> {
    match subject {
        Subject::Page(name) if is_name(name) => Ok(format!("{address}/hmi/{name}")),
        Subject::Page(name) => Err(format!(
            "\"{name}\" cannot name a page: a page name has letters, digits, - and _ only, up to {MAX_NAME}."
        )),
        Subject::Equipment(path) if is_instance_path(path) => {
            let encoded: String = path
                .chars()
                .map(|character| match character {
                    '[' => "%5B".to_string(),
                    ']' => "%5D".to_string(),
                    ',' => "%2C".to_string(),
                    other => other.to_string(),
                })
                .collect();
            Ok(format!("{address}/hmi?instance={encoded}"))
        }
        Subject::Equipment(path) => Err(format!(
            "\"{path}\" is not an instance path, such as Main.P101 or Plant.Pumps[2]."
        )),
    }
}

/// The QR code of `text` as an SVG image, with error correction level Q so that a scuffed sticker
/// still scans (§11.2 item 6). The code holds `text` and nothing else.
///
/// # Errors
///
/// The reason `text` does not fit a QR code.
pub fn qr_svg(text: &str) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::Q)
        .map_err(|error| format!("The link does not fit a QR code: {error}."))?;
    Ok(code.render::<svg::Color>().min_dimensions(256, 256).build())
}

/// The id of the first object of `page` whose click opens a panel for `instance` (§11.2 item 3),
/// the instances compared without regard to case (IEC 61131-3 §6.1.2). An object whose id a
/// faceplate address cannot hold is passed over: the display could not open it.
#[must_use]
pub fn opens_panel_for<'a>(page: &'a HmiPage, instance: &str) -> Option<&'a str> {
    page.objects
        .iter()
        .find(|object| {
            is_name(&object.id)
                && opened_instance(object)
                    .is_some_and(|opened| opened.eq_ignore_ascii_case(instance))
        })
        .map(|object| object.id.as_str())
}
