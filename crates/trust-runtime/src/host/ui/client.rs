use super::*;
use crate::control::endpoint::{resolve_client_target, ClientTarget};

/// The console's connection to a runtime: the one control client, with the waits of the runtime's
/// endpoint, its response limit and its checks of a response (spec 11, sections 6.8.0b and 6.8.1).
pub(super) struct ControlClient(trust_runtime_client::ControlClient);

impl ControlClient {
    /// Sends `payload`, a request with its `type` and its `params`, and returns the whole
    /// response. The reply to `bytecode.reload` is awaited as long as the runtime may take to
    /// answer it, every other reply as long as the endpoint's wait (spec 11, section 6.8.1).
    pub(super) fn request(
        &mut self,
        payload: serde_json::Value,
    ) -> anyhow::Result<serde_json::Value> {
        Ok(self.0.send(&payload)?)
    }
}

/// What the console connects to: the project folder, an explicit endpoint, the caller's token and
/// the certificate sum that the caller gives (spec 11, sections 6.8.0a, 6.8.0b and 6.8.1). The
/// target is resolved again for every connection attempt, so the console follows a runtime that
/// restarted on another port or with another token. An explicit endpoint may be any that the one
/// control client reaches, a runtime at a `tls://` endpoint on another computer included.
pub(super) struct ConsoleTarget {
    project: Option<PathBuf>,
    explicit: Option<String>,
    token: Option<String>,
    cert_sha256: Option<String>,
}

impl ConsoleTarget {
    /// `token` is the explicit `--token` or `TRUST_CTL_TOKEN`, merged by the caller, and
    /// `cert_sha256` the sum of the certificate that a `tls://` runtime presents, which a runtime
    /// gives the console that it starts for its own endpoint. Without an endpoint, the console
    /// finds its project from `--project` or the working directory. With an endpoint, the project is
    /// the one named by `--project`, if any. It is read only for the endpoint file and for a token
    /// that the caller did not give.
    pub(super) fn new(
        bundle: Option<PathBuf>,
        endpoint: Option<String>,
        token: Option<String>,
        cert_sha256: Option<String>,
    ) -> anyhow::Result<Self> {
        let project = match (bundle, endpoint.is_some()) {
            (Some(project), _) => Some(project),
            (None, true) => None,
            (None, false) => Some(detect_bundle_path(None).map_err(anyhow::Error::from)?),
        };
        let target = Self {
            project,
            explicit: endpoint,
            token,
            cert_sha256,
        };
        // An endpoint that does not read is refused before the console starts.
        if target.explicit.is_some() {
            target.resolve()?;
        }
        Ok(target)
    }

    /// The project folder, when the console has one.
    pub(super) fn project(&self) -> Option<&Path> {
        self.project.as_deref()
    }

    /// Resolves the endpoint and the token now, from the current endpoint file.
    pub(super) fn resolve(&self) -> anyhow::Result<ClientTarget> {
        resolve_client_target(
            self.project.as_deref(),
            self.explicit.as_deref(),
            self.token.as_deref(),
            self.cert_sha256.as_deref(),
        )
    }

    /// Resolves the target again and connects to it. A runtime that is not running is reported
    /// as such (spec 11, section 6.8.0a).
    pub(super) fn connect(&self) -> anyhow::Result<ControlClient> {
        connect_console(&self.resolve()?)
    }
}

/// Connects the console to a resolved target through the one control client. Nothing listening at
/// the endpoint file's endpoint or at the platform default means that the runtime is not running
/// (spec 11, section 6.8.0a).
pub(super) fn connect_console(target: &ClientTarget) -> anyhow::Result<ControlClient> {
    Ok(ControlClient(target.open()?))
}

/// The console's connection to `endpoint`, without a token or a certificate sum, for the tests of
/// the console.
#[cfg(test)]
pub(super) fn connect_to(
    endpoint: crate::control::ControlEndpoint,
) -> anyhow::Result<ControlClient> {
    connect_console(&ClientTarget {
        endpoint: endpoint.client_endpoint(),
        auth_token: None,
        cert_sha256: None,
        local: None,
    })
}

pub(super) fn load_console_config(root: &Path) -> ConsoleConfig {
    let path = root.join("runtime.toml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => return ConsoleConfig::default(),
    };
    let value: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(_) => return ConsoleConfig::default(),
    };
    let console = match value.get("console") {
        Some(console) => console,
        None => return ConsoleConfig::default(),
    };
    let layout = console
        .get("layout")
        .and_then(|value| value.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| entry.as_str())
                .filter_map(PanelKind::parse)
                .collect::<Vec<_>>()
        })
        .filter(|layout| !layout.is_empty());
    let refresh_ms = console
        .get("refresh_ms")
        .and_then(|value| value.as_integer())
        .and_then(|value| u64::try_from(value).ok())
        .filter(|value| *value > 0);
    ConsoleConfig { layout, refresh_ms }
}

pub(super) fn fetch_data(client: &mut ControlClient) -> anyhow::Result<UiData> {
    let status = client.request(json!({"id": 1, "type": "status"}))?;
    let tasks = client.request(json!({"id": 2, "type": "tasks.stats"}))?;
    let io = client.request(json!({"id": 3, "type": "io.list"}))?;
    let events =
        client.request(json!({"id": 4, "type": "events.tail", "params": { "limit": 20 }}))?;
    let settings = client.request(json!({"id": 5, "type": "config.get"}))?;
    Ok(UiData {
        status: parse_status(&status),
        tasks: parse_tasks(&tasks),
        io: parse_io(&io),
        events: parse_events(&events),
        settings: parse_settings(&settings),
    })
}

#[cfg(test)]
mod tests;
