//! Program/source + IDE HTTP route handlers for web server.

#![allow(missing_docs)]

use super::*;

mod analysis;
mod analysis_language;
mod basic;
mod deploy;
mod files;
mod settings;
mod sync_status;
mod tasks;

pub(super) struct IdeRouteContext<'a> {
    pub auth_mode: WebAuthMode,
    pub auth_token: &'a Arc<Mutex<Option<SmolStr>>>,
    pub pairing: Option<&'a PairingStore>,
    pub control_state: &'a Arc<ControlState>,
    pub bundle_root: &'a Option<PathBuf>,
    pub ide_state: &'a Arc<WebIdeState>,
    pub ide_task_store: &'a Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    pub ide_task_seq: &'a Arc<AtomicU64>,
    /// The web server's mode: the standalone IDE server runs no program to deploy to.
    pub mode: WebServerMode,
    /// The TLS settings for another runtime that the IDE deploys to.
    pub peer_tls: &'a ureq::tls::TlsConfig,
    /// The HMI that a deployment to this runtime is checked against (specification 39, §16.4).
    pub hmi_store: &'a Arc<crate::hmi::bundle::store::BundleStore>,
    pub hmi_access: &'a Arc<crate::hmi::access::config::HmiAccessConfig>,
    pub hmi_generation: &'a Arc<AtomicU64>,
}

pub(super) enum IdeRouteOutcome {
    Handled,
    NotHandled(tiny_http::Request),
}

pub(super) fn handle_ide_route(
    request: tiny_http::Request,
    method: &Method,
    url: &str,
    ctx: IdeRouteContext<'_>,
) -> IdeRouteOutcome {
    // Every POST of the Web IDE carries JSON and takes the POST admission rules before its
    // session or authentication check (specification 11, section 6.9.7; checklist G419c).
    if *method == Method::Post
        && url.starts_with("/api/ide/")
        && let Err(response) = api_post_policy_check(&request, request.secure(), true)
    {
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    }
    let request = match basic::handle_basic_route(request, method, url, &ctx) {
        IdeRouteOutcome::Handled => return IdeRouteOutcome::Handled,
        IdeRouteOutcome::NotHandled(request) => request,
    };
    let request = match files::handle_file_route(request, method, url, &ctx) {
        IdeRouteOutcome::Handled => return IdeRouteOutcome::Handled,
        IdeRouteOutcome::NotHandled(request) => request,
    };
    let request = match analysis::handle_analysis_route(request, method, url, &ctx) {
        IdeRouteOutcome::Handled => return IdeRouteOutcome::Handled,
        IdeRouteOutcome::NotHandled(request) => request,
    };
    let request = match settings::handle_settings_route(request, method, url, &ctx) {
        IdeRouteOutcome::Handled => return IdeRouteOutcome::Handled,
        IdeRouteOutcome::NotHandled(request) => request,
    };
    let request = match sync_status::handle_sync_status_route(request, method, url, &ctx) {
        IdeRouteOutcome::Handled => return IdeRouteOutcome::Handled,
        IdeRouteOutcome::NotHandled(request) => request,
    };
    let request = match deploy::handle_deploy_route(request, method, url, &ctx) {
        IdeRouteOutcome::Handled => return IdeRouteOutcome::Handled,
        IdeRouteOutcome::NotHandled(request) => request,
    };
    tasks::handle_task_route(request, method, url, &ctx)
}
