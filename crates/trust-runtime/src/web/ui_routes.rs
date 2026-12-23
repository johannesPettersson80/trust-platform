//! The files of the web IDE and of the ADS setup page.

use tiny_http::{Header, Method, Request, Response, StatusCode};

use super::stored_text::{stored_text, StoredText};

const IDE_HTML: &str = include_str!("ui/ide.html");
const ADS_SETUP_HTML: &str = include_str!("ui/ads_setup.html");
const LOGO_SVG: &str = include_str!("ui/assets/logo.svg");

const HTML: &str = "text/html";

macro_rules! texts {
    ($($path:literal => $file:literal,)+) => { &[$(($path, stored_text!($file))),+] };
}

/// The scripts and style sheets, each by the path that a page asks for.
const TEXTS: &[(&str, StoredText)] = texts![
    "/setup/ads.css" => "ads_setup.css",
    "/setup/ads.js" => "ads_setup.js",
    "/ide/base.css" => "chunks/base-css.css",
    "/ide/ide.css" => "chunks/ide-css.css",
    "/ide/ide.js" => "ide.js",
    "/ide/modules/ide-tabs.js" => "modules/ide-tabs.js",
    "/ide/modules/ide-shell.js" => "modules/ide-shell.js",
    "/ide/modules/ide-editor.js" => "modules/ide-editor.js",
    "/ide/modules/ide-editor-language.js" => "modules/ide-editor-language.js",
    "/ide/modules/ide-editor-runtime.js" => "modules/ide-editor-runtime.js",
    "/ide/modules/ide-editor-pane.js" => "modules/ide-editor-pane.js",
    "/ide/modules/ide-workspace.js" => "modules/ide-workspace.js",
    "/ide/modules/ide-workspace-tree.js" => "modules/ide-workspace-tree.js",
    "/ide/modules/ide-workspace-files.js" => "modules/ide-workspace-files.js",
    "/ide/modules/ide-workspace-browse.js" => "modules/ide-workspace-browse.js",
    "/ide/modules/ide-observability.js" => "modules/ide-observability.js",
    "/ide/modules/ide-commands.js" => "modules/ide-commands.js",
    "/ide/modules/ide-hardware.js" => "modules/ide-hardware.js",
    "/ide/modules/cytoscape.min.js" => "modules/cytoscape.min.js",
    "/ide/modules/ide-online.js" => "modules/ide-online.js",
    "/ide/modules/ide-debug.js" => "modules/ide-debug.js",
    "/ide/modules/ide-settings.js" => "modules/ide-settings.js",
    "/ide/modules/ide-logs.js" => "modules/ide-logs.js",
    "/ide/assets/ide-monaco.20260215.js" => "assets/ide-monaco.20260215.js",
    "/ide/assets/ide-monaco.20260215.css" => "assets/ide-monaco.20260215.css",
];

pub(super) enum UiRouteOutcome {
    Handled,
    NotHandled(Request),
}

pub(super) fn handle_ui_route(request: Request, method: &Method, url: &str) -> UiRouteOutcome {
    if *method != Method::Get {
        return UiRouteOutcome::NotHandled(request);
    }
    if let Some((path, text)) = TEXTS.iter().find(|(path, _)| *path == url) {
        let answer = text.answer(&request);
        return respond(request, answer, content_type(path));
    }
    match url {
        "/" => redirect(request, "/ide"),
        "/setup" | "/setup/" => redirect(request, "/setup/ads"),
        "/setup/ads" | "/setup/ads/" => {
            respond(request, Response::from_string(ADS_SETUP_HTML), HTML)
        }
        "/ide" | "/ide/" | "/ide/code" | "/ide/code/" | "/ide/hardware" | "/ide/hardware/"
        | "/ide/settings" | "/ide/settings/" | "/ide/logs" | "/ide/logs/" => {
            respond(request, Response::from_string(IDE_HTML), HTML)
        }
        "/ide/assets/logo.svg" => {
            respond(request, Response::from_string(LOGO_SVG), "image/svg+xml")
        }
        _ => UiRouteOutcome::NotHandled(request),
    }
}

fn respond<R: std::io::Read>(
    request: Request,
    response: Response<R>,
    kind: &str,
) -> UiRouteOutcome {
    let response = response
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("Content-Type", kind));
    let _ = request.respond(response);
    UiRouteOutcome::Handled
}

/// The content type of the text that a page asks for at `path`.
fn content_type(path: &str) -> &'static str {
    if path.ends_with(".js") {
        "application/javascript"
    } else {
        "text/css"
    }
}

fn redirect(request: Request, target: &str) -> UiRouteOutcome {
    let response = Response::from_string("")
        .with_status_code(StatusCode(302))
        .with_header(header("Location", target));
    let _ = request.respond(response);
    UiRouteOutcome::Handled
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("an ASCII header")
}

#[cfg(test)]
mod tests;
