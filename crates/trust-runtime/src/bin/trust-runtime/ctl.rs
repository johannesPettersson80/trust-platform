//! Control CLI helpers.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use serde_json::{json, Value as JsonValue};
use trust_runtime::config::RuntimeConfig;
use trust_runtime::control::endpoint::socket_client::{self, ConnectFailed};
use trust_runtime::control::endpoint::{control_token_from_env, ControlTarget};
use trust_runtime::control::ControlEndpoint;
use trust_runtime_client::{
    parse_certificate_sha256, ControlClient, ControlEndpoint as ClientEndpoint, VersionAdvice,
};

use crate::cli::ControlAction;
use config_value::parse_config_value;

#[path = "ctl/config_value.rs"]
mod config_value;
#[path = "ctl/device.rs"]
mod device;
#[path = "ctl/diagnose.rs"]
mod diagnose;
#[path = "ctl/endpoint_command.rs"]
mod endpoint_command;
#[path = "ctl/expressions.rs"]
mod expressions;
#[path = "ctl/firmware.rs"]
mod firmware;
#[path = "ctl/install.rs"]
mod install;
#[path = "ctl/record.rs"]
mod record;
#[path = "ctl/service_token.rs"]
mod service_token;
#[path = "ctl/stats.rs"]
mod stats;
#[path = "ctl/traffic.rs"]
mod traffic;
#[path = "ctl/write.rs"]
mod write;

/// The waits and the response limit of a runtime's socket on this computer, which every client of
/// one shares (specification 11, 6.8.1).
const CONTROL_CONNECT_TIMEOUT: Duration = socket_client::CONNECT_WAIT;
const CONTROL_IO_TIMEOUT: Duration = socket_client::REPLY_WAIT;
/// How long a chip's serial port may take to answer one request (specification 11, 6.8.1).
const SERIAL_IO_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a chip on the network may take to accept the connection and to answer one request: as
/// long as its serial port (specification 11, 6.8.1).
const NETWORK_IO_TIMEOUT: Duration = SERIAL_IO_TIMEOUT;
/// The environment variable that holds the SHA-256 sum of the certificate of a `tls://` endpoint,
/// which `--cert-sha256` overrides (specification 11, 6.8.0b).
const CERT_SHA256_ENV: &str = "TRUST_CTL_CERT_SHA256";
const MAX_CONTROL_RESPONSE_BYTES: usize = socket_client::MAX_RESPONSE_BYTES;

/// Where `ctl` sends its requests (specification 11, 6.8.1).
#[derive(Debug, Clone)]
pub(crate) enum CtlEndpoint {
    /// A runtime's socket on this computer: loopback TCP or a Unix socket.
    Socket(ControlEndpoint),
    /// A chip's USB serial port, reached through the shared control client (specification 34,
    /// PORT-05).
    Serial(ClientEndpoint),
    /// A runtime on another host, a chip's control connection over its network, reached through
    /// the shared control client as the serial port is (specification 34 ARCH-12).
    Network(ClientEndpoint),
    /// A runtime at a `tls://` endpoint, on this computer or another, reached through the shared
    /// control client over TLS (specification 11, 6.8.0b). `cert_sha256` is the SHA-256 sum of the
    /// certificate to trust, 64 lowercase hexadecimal digits; without it the certificate is
    /// verified against the computer's trusted roots and the host name.
    Tls {
        endpoint: ClientEndpoint,
        cert_sha256: Option<String>,
    },
}

impl CtlEndpoint {
    /// Reads `--endpoint`. A `serial://` endpoint, a `tls://` endpoint and a `tcp://` endpoint on
    /// another host are read by the shared client; the others are a runtime's own endpoints on
    /// this computer.
    fn parse(text: &str) -> anyhow::Result<Self> {
        if text.starts_with("tls://") {
            let tls = ClientEndpoint::parse(text).with_context(|| {
                format!("'{text}' is not a tls endpoint (tls://host:port, or tls://[::1]:port)")
            })?;
            return Ok(Self::Tls {
                endpoint: tls,
                cert_sha256: None,
            });
        }
        if text.starts_with("serial://") {
            let serial = ClientEndpoint::parse(text).with_context(|| {
                format!(
                    "'{text}' is not a serial endpoint (serial:///dev/ttyACM0, or serial://COM5 \
                     on Windows)"
                )
            })?;
            return Ok(Self::Serial(serial));
        }
        match ControlEndpoint::parse(text) {
            Ok(socket) => Ok(Self::Socket(socket)),
            Err(local) => match text.strip_prefix("tcp://").map(str::trim) {
                Some(host) if !host.is_empty() => {
                    Ok(Self::Network(ClientEndpoint::Tcp(host.to_string())))
                }
                _ => Err(local.into()),
            },
        }
    }
}

/// Where a request goes and the token it carries (specification 11, sections 6.8.0a and 6.8.1).
pub(crate) struct ResolvedControlTarget {
    pub(crate) endpoint: CtlEndpoint,
    pub(crate) auth_token: Option<String>,
    /// How the runtime's socket on this computer was found, so that a connection that nothing
    /// answers reads as a runtime that is not running (specification 11, section 6.8.0a); `None`
    /// for a chip's serial port or a runtime on another host.
    local: Option<ControlTarget>,
}

impl ResolvedControlTarget {
    /// A failed connection to the runtime's socket on this computer, reported through the target
    /// that found it, which tells a runtime that is not running from another failure
    /// (specification 11, section 6.8.0a). Any other error is kept as it is.
    fn reported(&self, error: anyhow::Error) -> anyhow::Error {
        match (&self.local, error.downcast_ref::<ConnectFailed>()) {
            (Some(local), Some(failed)) => anyhow::anyhow!(local.connect_error(&failed.error)),
            _ => error,
        }
    }
}

pub fn run_control(
    bundle: Option<PathBuf>,
    endpoint: Option<String>,
    token: Option<String>,
    cert_sha256: Option<String>,
    action: ControlAction,
) -> anyhow::Result<()> {
    if let ControlAction::Endpoint { json } = &action {
        return endpoint_command::print_control_endpoint(bundle, endpoint, token, *json);
    }
    if let ControlAction::CompileExpression { expr } = &action {
        return expressions::print_compiled(expr, bundle.as_deref());
    }
    if let ControlAction::ConfigSet { key, value } = &action {
        config_value::check_config_value(key, value)?;
    }
    let project = bundle.clone();
    let target = resolve_pinned_control_target(bundle, endpoint, token, cert_sha256)?;
    match action {
        ControlAction::Install {
            container,
            restart,
            accept_broken_bindings,
        } => install::run(
            &target,
            &container,
            restart.as_deref(),
            accept_broken_bindings,
        ),
        ControlAction::FaultTrace { out } => record::run_fault(&target, out.as_deref()),
        ControlAction::Record {
            cycles,
            duration,
            task,
            out,
        } => record::run(
            &target,
            cycles,
            duration.as_deref(),
            task.as_deref(),
            out.as_deref(),
        ),
        ControlAction::Firmware { image, wait } => {
            firmware::run(&target, &image, std::time::Duration::from_secs(wait))
        }
        ControlAction::DeviceGet | ControlAction::DeviceSet { .. } | ControlAction::DeviceReset => {
            device::run(&target, &action)
        }
        ControlAction::ServiceToken { name, role, out } => {
            service_token::run(&target, &name, role.as_deref(), &out)
        }
        ControlAction::Write { assignments } => write::run(&target, &assignments),
        ControlAction::Traffic { link, pcapng } => match pcapng {
            None => traffic::run(&target, &link),
            Some(out) => traffic::capture(&target, &link, out.as_deref()),
        },
        ControlAction::Diagnose { link } => diagnose::run(&target, &link),
        action => send_control_request(&target, &action, project.as_deref()),
    }
}

/// Resolves the endpoint and token a request uses (specification 11, sections 6.8.0a and 6.8.1),
/// for a certificate that `TRUST_CTL_CERT_SHA256` may pin.
pub(crate) fn resolve_control_target(
    bundle: Option<PathBuf>,
    endpoint: Option<String>,
    token: Option<String>,
) -> anyhow::Result<ResolvedControlTarget> {
    resolve_pinned_control_target(bundle, endpoint, token, None)
}

/// The certificate sum that pins a `tls://` endpoint: `--cert-sha256`, else
/// `TRUST_CTL_CERT_SHA256`, as 64 lowercase hexadecimal digits. A sum of any other shape is
/// refused here, before any connection is made (specification 11, 6.8.0b).
fn pinned_certificate(flag: Option<String>) -> anyhow::Result<Option<String>> {
    let (text, name) = match flag {
        Some(text) => (text, "--cert-sha256"),
        None => match std::env::var(CERT_SHA256_ENV) {
            Ok(text) => (text, CERT_SHA256_ENV),
            Err(_) => return Ok(None),
        },
    };
    parse_certificate_sha256(&text).map(Some).with_context(|| {
        format!("{name} must be 64 hexadecimal digits, the SHA-256 sum of the certificate")
    })
}

/// Resolves the endpoint and token a request uses (specification 11, sections 6.8.0a and 6.8.1).
/// The explicit or environment token is merged first, so that an explicit token needs no project.
/// A `serial://` endpoint, a `tls://` endpoint and a `tcp://` endpoint on another host reach a chip
/// or another computer: the project then supplies only a token the caller did not give, its
/// configured `auth_token`, because its endpoint file names the project's own runtime on this
/// computer. Every other target is resolved by the runtime's resolver: the explicit endpoint, else
/// the endpoint file, the configured endpoint and the platform default. A project's runtime at a
/// `tls://` endpoint is reached with the certificate sum that its endpoint file names, unless
/// `cert_sha256` or `TRUST_CTL_CERT_SHA256` names another; a `tls://` endpoint given without a sum
/// with the sum that truST's known runtimes record for it (specification 11, 6.8.0b).
pub(crate) fn resolve_pinned_control_target(
    bundle: Option<PathBuf>,
    endpoint: Option<String>,
    token: Option<String>,
    cert_sha256: Option<String>,
) -> anyhow::Result<ResolvedControlTarget> {
    let token = token.or_else(control_token_from_env);
    let pin = pinned_certificate(cert_sha256)?;
    let explicit_socket = match endpoint.as_deref().map(CtlEndpoint::parse).transpose()? {
        Some(CtlEndpoint::Socket(socket)) => Some(socket),
        Some(chip) => {
            let auth_token = match token {
                Some(token) => Some(token),
                None => configured_token(bundle.as_deref())?,
            };
            // Without a sum, the client pins the one that truST's known runtimes record for the
            // endpoint (specification 11, 6.8.0b).
            let endpoint = match chip {
                CtlEndpoint::Tls { endpoint: tls, .. } => CtlEndpoint::Tls {
                    endpoint: tls,
                    cert_sha256: pin,
                },
                other => other,
            };
            return Ok(ResolvedControlTarget {
                endpoint,
                auth_token,
                local: None,
            });
        }
        None => None,
    };
    let local = trust_runtime::control::endpoint::resolve_control_target(
        bundle.as_deref(),
        explicit_socket,
        token.as_deref(),
    )?;
    let endpoint = match &local.endpoint {
        ControlEndpoint::Tls(address) => CtlEndpoint::Tls {
            endpoint: ClientEndpoint::Tls(address.to_string()),
            cert_sha256: pin.or_else(|| local.cert_sha256.clone()),
        },
        socket => CtlEndpoint::Socket(socket.clone()),
    };
    Ok(ResolvedControlTarget {
        endpoint,
        auth_token: local.auth_token.clone(),
        local: Some(local),
    })
}

/// The `[runtime.control] auth_token` of the project's runtime.toml, when a project is named.
fn configured_token(project: Option<&Path>) -> anyhow::Result<Option<String>> {
    let Some(project) = project else {
        return Ok(None);
    };
    Ok(RuntimeConfig::load(project.join("runtime.toml"))?
        .control_auth_token
        .map(|token| token.to_string()))
}

fn send_control_request(
    target: &ResolvedControlTarget,
    action: &ControlAction,
    project: Option<&Path>,
) -> anyhow::Result<()> {
    let mut request = build_request(action, target.auth_token.as_deref());
    expressions::attach(&mut request, action, project)?;
    let response = match &target.endpoint {
        CtlEndpoint::Socket(socket) => {
            // The version check goes over a connection of its own (specification 11, 6.8.1).
            advise_version(
                socket_client::connect(socket, target.auth_token.as_deref())
                    .and_then(|mut client| client.version_check().map_err(anyhow::Error::from)),
            );
            send_control_request_value(socket, &request).map_err(|error| target.reported(error))?
        }
        CtlEndpoint::Serial(endpoint) => checked_exchange(
            &mut connect_client(endpoint, &request, SERIAL_IO_TIMEOUT, None)?,
            &request,
        )?,
        CtlEndpoint::Network(endpoint) => checked_exchange(
            &mut connect_client(endpoint, &request, NETWORK_IO_TIMEOUT, None)?,
            &request,
        )?,
        CtlEndpoint::Tls {
            endpoint,
            cert_sha256,
        } => checked_exchange(
            &mut connect_client(
                endpoint,
                &request,
                NETWORK_IO_TIMEOUT,
                cert_sha256.as_deref(),
            )?,
            &request,
        )?,
    };
    ensure_control_response_ok(&response)?;
    print_control_response(action, &response)?;
    if matches!(action, ControlAction::ConfigSet { .. })
        && let Some(note) = config_value::restart_required_note(&response)
    {
        eprintln!("{note}");
    }
    Ok(())
}

/// The version check and then `request`, over one connection to a chip: a chip serves one control
/// connection at a time, and a second connection opened while it still closes the first is told
/// that the chip is busy (specification 34 PORT-06). The check is request 0, so that `request`
/// keeps `id = 1` as over a socket (specification 11, 6.8.1).
fn checked_exchange(client: &mut ControlClient, request: &JsonValue) -> anyhow::Result<JsonValue> {
    advise_version(client.version_check().map_err(anyhow::Error::from));
    exchange_with(client, request)
}

/// Says which update is needed when the runtime's truST version, in its answer to `status`, is not
/// these tools' (specification 34 TARGET-05). A runtime that does not answer `status` is left to
/// the request itself, which reports why.
fn advise_version(status: anyhow::Result<JsonValue>) {
    let Ok(response) = status else {
        return;
    };
    if let Some(version) = response
        .pointer("/result/version")
        .and_then(JsonValue::as_str)
        && let Some(advice) = VersionAdvice::for_versions(env!("CARGO_PKG_VERSION"), version)
    {
        eprintln!("warning: {advice}");
    }
}

/// Sends one request to `endpoint` and returns the whole response object.
pub(crate) fn send_request(
    endpoint: &CtlEndpoint,
    request: &JsonValue,
) -> anyhow::Result<JsonValue> {
    match endpoint {
        CtlEndpoint::Socket(socket) => send_control_request_value(socket, request),
        CtlEndpoint::Serial(serial) => {
            send_client_request(serial, request, SERIAL_IO_TIMEOUT, None)
        }
        CtlEndpoint::Network(host) => send_client_request(host, request, NETWORK_IO_TIMEOUT, None),
        CtlEndpoint::Tls {
            endpoint,
            cert_sha256,
        } => send_client_request(
            endpoint,
            request,
            NETWORK_IO_TIMEOUT,
            cert_sha256.as_deref(),
        ),
    }
}

/// Sends one request to a chip, over its serial port or its network, or to a runtime at a `tls://`
/// endpoint, through the shared control client, which waits at most `wait` for the connection and
/// for the reply: it opens a port without resetting the chip, keeps the request within the link's
/// frame, and reads a reply that is longer than the frame whole (specification 34, PORT-05).
fn send_client_request(
    endpoint: &ClientEndpoint,
    request: &JsonValue,
    wait: Duration,
    cert_sha256: Option<&str>,
) -> anyhow::Result<JsonValue> {
    exchange_with(
        &mut connect_client(endpoint, request, wait, cert_sha256)?,
        request,
    )
}

/// The shared client connected to a chip or a runtime at `endpoint` with the token of `request`,
/// waiting at most `wait` for the connection and for each reply. A `tls://` endpoint trusts the
/// certificate whose SHA-256 sum is `cert_sha256`, when there is one.
fn connect_client(
    endpoint: &ClientEndpoint,
    request: &JsonValue,
    wait: Duration,
    cert_sha256: Option<&str>,
) -> anyhow::Result<ControlClient> {
    let auth = request.get("auth").and_then(JsonValue::as_str);
    Ok(connect_shared(endpoint, auth, wait, cert_sha256)?
        .with_response_limit(MAX_CONTROL_RESPONSE_BYTES))
}

/// The shared client connected to `endpoint`: pinned to the certificate with the SHA-256 sum
/// `cert_sha256` when there is one (specification 11, 6.8.0b), else as the endpoint says.
fn connect_shared(
    endpoint: &ClientEndpoint,
    auth: Option<&str>,
    wait: Duration,
    cert_sha256: Option<&str>,
) -> Result<ControlClient, trust_runtime_client::ControlError> {
    match cert_sha256 {
        Some(sum) => ControlClient::connect_pinned(endpoint, auth, wait, sum),
        None => ControlClient::connect(endpoint, auth, wait),
    }
}

/// Sends `request`, a request of the command's shape (`type`, and `params` when the action has
/// any), through `client` and returns the whole response object. The client numbers the requests
/// of its connection, and the command checks that the response carries this request's id, as it
/// does for a socket.
fn exchange_with(client: &mut ControlClient, request: &JsonValue) -> anyhow::Result<JsonValue> {
    let request_id = client.next_id();
    let kind = request
        .get("type")
        .and_then(JsonValue::as_str)
        .context("control request missing string 'type'")?;
    let response = client.exchange(kind, request.get("params").cloned())?;
    socket_client::ensure_response_id(&response, request_id)?;
    Ok(response)
}

pub(crate) fn ensure_control_response_ok(response: &JsonValue) -> anyhow::Result<()> {
    match response.get("ok").and_then(JsonValue::as_bool) {
        Some(true) => Ok(()),
        Some(false) => {
            let message = response
                .get("error")
                .and_then(JsonValue::as_str)
                .unwrap_or("control request failed");
            if let Some(code) = response.get("error_code").and_then(JsonValue::as_str) {
                anyhow::bail!("{message} ({code})");
            }
            anyhow::bail!("{message}");
        }
        None => anyhow::bail!("control response missing boolean 'ok'"),
    }
}

/// Sends one request to a runtime's socket on this computer and returns the whole response object,
/// through the shared control client, as a request to a chip goes (specification 11, 6.8.1).
pub(crate) fn send_control_request_value(
    endpoint: &ControlEndpoint,
    request: &JsonValue,
) -> anyhow::Result<JsonValue> {
    socket_client::request(endpoint, request)
}

fn print_control_response(action: &ControlAction, response: &JsonValue) -> anyhow::Result<()> {
    match action {
        ControlAction::Status => {
            let result = response
                .get("result")
                .and_then(JsonValue::as_object)
                .context("status response missing object 'result'")?;
            let state = result
                .get("state")
                .and_then(JsonValue::as_str)
                .context("status result missing string 'state'")?;
            // A runtime without a fault reports `"fault": null`.
            let fault = match result.get("fault") {
                None | Some(JsonValue::Null) => "none",
                Some(value) => value
                    .as_str()
                    .context("status result 'fault' must be a string or null")?,
            };
            let (rt_profile, rt_active) = match result.get("realtime") {
                Some(value) => {
                    let realtime = value
                        .as_object()
                        .context("status result 'realtime' must be an object")?;
                    let profile = match realtime.get("profile") {
                        Some(value) => value
                            .as_str()
                            .context("status realtime 'profile' must be a string")?,
                        None => "disabled",
                    };
                    let active = match realtime.get("active") {
                        Some(value) => value
                            .as_bool()
                            .context("status realtime 'active' must be a boolean")?,
                        None => false,
                    };
                    (profile, active)
                }
                None => ("disabled", false),
            };
            outln!("state={state} fault={fault} rt_profile={rt_profile} rt_active={rt_active}");
        }
        ControlAction::Capabilities => {
            let result = response
                .get("result")
                .context("capabilities reply missing 'result'")?;
            outln!("{}", serde_json::to_string_pretty(result)?);
        }
        ControlAction::Health => {
            let ok = response
                .get("result")
                .and_then(|result| result.get("ok"))
                .and_then(JsonValue::as_bool)
                .context("health result missing boolean 'ok'")?;
            outln!("ok={ok}");
        }
        ControlAction::Stats => {
            let tasks = response
                .get("result")
                .and_then(|result| result.get("tasks"))
                .and_then(JsonValue::as_array)
                .context("stats result missing array 'tasks'")?;
            if tasks.is_empty() {
                outln!("tasks=0");
            }
            for task in tasks {
                let name = task
                    .get("name")
                    .and_then(JsonValue::as_str)
                    .context("task result missing string 'name'")?;
                let min = task
                    .get("min_ms")
                    .and_then(JsonValue::as_f64)
                    .context("task result missing numeric 'min_ms'")?;
                let avg = task
                    .get("avg_ms")
                    .and_then(JsonValue::as_f64)
                    .context("task result missing numeric 'avg_ms'")?;
                let max = task
                    .get("max_ms")
                    .and_then(JsonValue::as_f64)
                    .context("task result missing numeric 'max_ms'")?;
                let last = task
                    .get("last_ms")
                    .and_then(JsonValue::as_f64)
                    .context("task result missing numeric 'last_ms'")?;
                let overruns = task
                    .get("overruns")
                    .and_then(JsonValue::as_u64)
                    .context("task result missing non-negative integer 'overruns'")?;
                outln!(
                    "task={name} min_ms={min:.3} avg_ms={avg:.3} max_ms={max:.3} last_ms={last:.3} overruns={overruns}"
                );
            }
            stats::print_rust_pous(response)?;
        }
        ControlAction::Read { .. } => print_variables(response)?,
        ControlAction::BreakpointsSet { .. }
        | ControlAction::BreakpointsList
        | ControlAction::Location
        | ControlAction::Stack
        | ControlAction::Scopes { .. } => {
            let mut response = response.clone();
            if let Some(result) = response.get_mut("result") {
                one_based_positions(result);
            }
            outln!("{}", serde_json::to_string(&response)?);
        }
        _ => outln!("{}", serde_json::to_string(response)?),
    }
    Ok(())
}

/// Prints a `variables.read` reply: the scan, its logical time, the state and the quality, then one
/// line per variable with its path, its type and its value as the reply's JSON gives it.
fn print_variables(response: &JsonValue) -> anyhow::Result<()> {
    let result = response
        .get("result")
        .and_then(JsonValue::as_object)
        .context("variables.read response missing object 'result'")?;
    let field = |name: &str| result.get(name).cloned().unwrap_or(JsonValue::Null);
    outln!(
        "scan={} time_ns={} state={} quality={}",
        field("scan"),
        field("time_ns"),
        field("state").as_str().unwrap_or("?"),
        field("quality").as_str().unwrap_or("?"),
    );
    let values = result
        .get("values")
        .and_then(JsonValue::as_array)
        .context("variables.read result missing array 'values'")?;
    for value in values {
        outln!(
            "{} : {} = {}",
            value.get("path").and_then(JsonValue::as_str).unwrap_or("?"),
            value.get("type").and_then(JsonValue::as_str).unwrap_or("?"),
            value.get("value").cloned().unwrap_or(JsonValue::Null)
        );
    }
    Ok(())
}

/// Turns the zero-based lines and columns of a breakpoint reply into the one-based ones an editor
/// shows (specification 11, 6.8.1), wherever they stand in it.
fn one_based_positions(value: &mut JsonValue) {
    match value {
        JsonValue::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                match (name.as_str(), field.as_u64()) {
                    ("line" | "column" | "end_line" | "end_column", Some(position)) => {
                        *field = JsonValue::from(position.saturating_add(1));
                    }
                    _ => one_based_positions(field),
                }
            }
        }
        JsonValue::Array(items) => items.iter_mut().for_each(one_based_positions),
        _ => {}
    }
}

fn build_request(action: &ControlAction, auth_token: Option<&str>) -> serde_json::Value {
    let auth = auth_token.map(|value| value.to_string());
    match action {
        ControlAction::Endpoint { .. } | ControlAction::CompileExpression { .. } => {
            unreachable!("ctl endpoint and compile-expression print without sending a request")
        }
        ControlAction::Status => json!({"id": 1, "type": "status", "auth": auth}),
        ControlAction::Health => json!({"id": 1, "type": "health", "auth": auth}),
        ControlAction::Stats => json!({"id": 1, "type": "tasks.stats", "auth": auth}),
        ControlAction::Pause => json!({"id": 1, "type": "pause", "auth": auth}),
        ControlAction::Resume => json!({"id": 1, "type": "resume", "auth": auth}),
        ControlAction::StepIn => json!({"id": 1, "type": "step_in", "auth": auth}),
        ControlAction::StepOver => json!({"id": 1, "type": "step_over", "auth": auth}),
        ControlAction::StepOut => json!({"id": 1, "type": "step_out", "auth": auth}),
        // The protocol's lines are zero-based (specification 11, 6.13.3); the command's are
        // one-based, as an editor shows them.
        ControlAction::BreakpointsSet { source, lines, .. } => json!({
            "id": 1,
            "type": "breakpoints.set",
            "auth": auth,
            "params": {
                "source": source,
                "lines": lines.iter().map(|line| line.saturating_sub(1)).collect::<Vec<_>>(),
            }
        }),
        ControlAction::BreakpointsClear { source } => json!({
            "id": 1,
            "type": "breakpoints.clear",
            "auth": auth,
            "params": { "source": source, "lines": [] }
        }),
        ControlAction::BreakpointsList => {
            json!({"id": 1, "type": "breakpoints.list", "auth": auth})
        }
        ControlAction::Location => json!({"id": 1, "type": "debug.state", "auth": auth}),
        ControlAction::Stack => json!({"id": 1, "type": "debug.stack", "auth": auth}),
        ControlAction::Scopes { frame_id } => json!({
            "id": 1,
            "type": "debug.scopes",
            "auth": auth,
            "params": { "frame_id": frame_id }
        }),
        ControlAction::Variables { reference } => json!({
            "id": 1,
            "type": "debug.variables",
            "auth": auth,
            "params": { "variables_reference": reference }
        }),
        ControlAction::IoRead => json!({"id": 1, "type": "io.read", "auth": auth}),
        ControlAction::Read { paths } => json!({
            "id": 1,
            "type": "variables.read",
            "auth": auth,
            "params": { "paths": paths }
        }),
        ControlAction::IoWrite { address, value } => json!({
            "id": 1,
            "type": "io.write",
            "auth": auth,
            "params": { "address": address, "value": value }
        }),
        ControlAction::IoForce { address, value } => json!({
            "id": 1,
            "type": "io.force",
            "auth": auth,
            "params": { "address": address, "value": value }
        }),
        ControlAction::IoUnforce { address } => json!({
            "id": 1,
            "type": "io.unforce",
            "auth": auth,
            "params": { "address": address }
        }),
        ControlAction::Eval { expr } => json!({
            "id": 1,
            "type": "eval",
            "auth": auth,
            "params": { "expr": expr }
        }),
        // The compiled expression is added by `expressions::attach`.
        ControlAction::Evaluate { frame, .. } => json!({
            "id": 1,
            "type": "debug.evaluate",
            "auth": auth,
            "params": { "frame_id": frame }
        }),
        ControlAction::Set { target, value } => json!({
            "id": 1,
            "type": "set",
            "auth": auth,
            "params": { "target": target, "value": value }
        }),
        ControlAction::Restart { mode } => json!({
            "id": 1,
            "type": "restart",
            "auth": auth,
            "params": { "mode": mode }
        }),
        ControlAction::Install { .. }
        | ControlAction::Record { .. }
        | ControlAction::FaultTrace { .. }
        | ControlAction::Firmware { .. }
        | ControlAction::DeviceGet
        | ControlAction::DeviceSet { .. }
        | ControlAction::DeviceReset
        | ControlAction::ServiceToken { .. }
        | ControlAction::Traffic { .. }
        | ControlAction::Diagnose { .. }
        | ControlAction::Write { .. } => {
            unreachable!("run_control sends these through their own modules")
        }
        ControlAction::Shutdown { exit } => {
            let mut request = json!({"id": 1, "type": "shutdown", "auth": auth});
            if *exit {
                request["params"] = json!({ "exit": true });
            }
            request
        }
        ControlAction::ConfigGet => json!({"id": 1, "type": "config.get", "auth": auth}),
        ControlAction::Capabilities => json!({"id": 1, "type": "capabilities", "auth": auth}),
        ControlAction::ConfigSet { key, value } => {
            let mut params = serde_json::Map::new();
            params.insert(key.clone(), parse_config_value(value));
            json!({
                "id": 1,
                "type": "config.set",
                "auth": auth,
                "params": params
            })
        }
        ControlAction::Events { limit } => limited_request("events.tail", auth, *limit),
        ControlAction::Faults { limit } => limited_request("faults", auth, *limit),
    }
}

/// A request with an optional `limit` parameter. Without `--limit` it carries no parameters, so
/// the runtime's default applies (spec 11, section 6.8.1).
fn limited_request(
    request_type: &str,
    auth: Option<String>,
    limit: Option<u64>,
) -> serde_json::Value {
    let mut request = json!({"id": 1, "type": request_type, "auth": auth});
    if let Some(limit) = limit {
        request["params"] = json!({ "limit": limit });
    }
    request
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use trust_runtime::control::endpoint::EndpointSource;

    #[test]
    fn shutdown_with_exit_sends_the_explicit_exit_and_nothing_else() {
        // Specification 11 section 6.8.1 and 34 STATE-08: `--exit` adds the parameter
        // `{"exit": true}` to `shutdown`, and the request without it carries no parameters.
        // Wrong behaviour: the flag is ignored, so the process stays up as after a plain
        // `shutdown`, or the plain request carries `exit`.
        assert_eq!(
            build_request(&ControlAction::Shutdown { exit: true }, Some("token")),
            json!({"id": 1, "type": "shutdown", "auth": "token", "params": {"exit": true}}),
        );
        assert_eq!(
            build_request(&ControlAction::Shutdown { exit: false }, Some("token")),
            json!({"id": 1, "type": "shutdown", "auth": "token"}),
        );
    }

    #[test]
    fn control_actions_map_to_the_registered_wire_contract() {
        let cases = vec![
            (
                ControlAction::Status,
                json!({"id": 1, "type": "status", "auth": "token"}),
            ),
            (
                ControlAction::Health,
                json!({"id": 1, "type": "health", "auth": "token"}),
            ),
            (
                ControlAction::Stats,
                json!({"id": 1, "type": "tasks.stats", "auth": "token"}),
            ),
            (
                ControlAction::Pause,
                json!({"id": 1, "type": "pause", "auth": "token"}),
            ),
            (
                ControlAction::Resume,
                json!({"id": 1, "type": "resume", "auth": "token"}),
            ),
            (
                ControlAction::IoRead,
                json!({"id": 1, "type": "io.read", "auth": "token"}),
            ),
            (
                ControlAction::Read {
                    paths: vec!["Main.count".into(), "Speed".into()],
                },
                json!({
                    "id": 1,
                    "type": "variables.read",
                    "auth": "token",
                    "params": { "paths": ["Main.count", "Speed"] }
                }),
            ),
            (
                ControlAction::IoWrite {
                    address: "%QX0.0".into(),
                    value: "TRUE".into(),
                },
                json!({
                    "id": 1,
                    "type": "io.write",
                    "auth": "token",
                    "params": { "address": "%QX0.0", "value": "TRUE" }
                }),
            ),
            (
                ControlAction::IoForce {
                    address: "%QX0.1".into(),
                    value: "FALSE".into(),
                },
                json!({
                    "id": 1,
                    "type": "io.force",
                    "auth": "token",
                    "params": { "address": "%QX0.1", "value": "FALSE" }
                }),
            ),
            (
                ControlAction::IoUnforce {
                    address: "%QX0.1".into(),
                },
                json!({
                    "id": 1,
                    "type": "io.unforce",
                    "auth": "token",
                    "params": { "address": "%QX0.1" }
                }),
            ),
            (
                ControlAction::Eval {
                    expr: "Counter + 1".into(),
                },
                json!({
                    "id": 1,
                    "type": "eval",
                    "auth": "token",
                    "params": { "expr": "Counter + 1" }
                }),
            ),
            (
                ControlAction::Set {
                    target: "Counter".into(),
                    value: "7".into(),
                },
                json!({
                    "id": 1,
                    "type": "set",
                    "auth": "token",
                    "params": { "target": "Counter", "value": "7" }
                }),
            ),
            (
                ControlAction::Restart {
                    mode: "warm".into(),
                },
                json!({
                    "id": 1,
                    "type": "restart",
                    "auth": "token",
                    "params": { "mode": "warm" }
                }),
            ),
            (
                ControlAction::Shutdown { exit: false },
                json!({"id": 1, "type": "shutdown", "auth": "token"}),
            ),
            (
                ControlAction::ConfigGet,
                json!({"id": 1, "type": "config.get", "auth": "token"}),
            ),
            (
                ControlAction::Capabilities,
                json!({"id": 1, "type": "capabilities", "auth": "token"}),
            ),
            (
                ControlAction::ConfigSet {
                    key: "discovery.enabled".into(),
                    value: "true".into(),
                },
                json!({
                    "id": 1,
                    "type": "config.set",
                    "auth": "token",
                    "params": { "discovery.enabled": true }
                }),
            ),
            (
                ControlAction::Events { limit: None },
                json!({"id": 1, "type": "events.tail", "auth": "token"}),
            ),
            (
                ControlAction::Events { limit: Some(5) },
                json!({
                    "id": 1,
                    "type": "events.tail",
                    "auth": "token",
                    "params": { "limit": 5 }
                }),
            ),
            (
                ControlAction::Faults { limit: None },
                json!({"id": 1, "type": "faults", "auth": "token"}),
            ),
            (
                ControlAction::Faults { limit: Some(1) },
                json!({
                    "id": 1,
                    "type": "faults",
                    "auth": "token",
                    "params": { "limit": 1 }
                }),
            ),
        ];

        for (action, expected) in cases {
            assert_eq!(build_request(&action, Some("token")), expected);
        }
        assert_eq!(
            build_request(&ControlAction::Status, None),
            json!({"id": 1, "type": "status", "auth": null})
        );
    }

    /// The debugger's actions (specification 11, 6.8.1): stepping, breakpoints with their lines counted from 1 here and from 0 on
    /// the wire, and the reads of a held program, each one request of the debug table.
    #[test]
    fn debugger_actions_map_to_the_registered_wire_contract() {
        let cases = vec![
            (
                ControlAction::StepIn,
                json!({"id": 1, "type": "step_in", "auth": "token"}),
            ),
            (
                ControlAction::StepOver,
                json!({"id": 1, "type": "step_over", "auth": "token"}),
            ),
            (
                ControlAction::StepOut,
                json!({"id": 1, "type": "step_out", "auth": "token"}),
            ),
            (
                // Lines 3 and 8 as an editor shows them are the protocol's zero-based 2 and 7.
                ControlAction::BreakpointsSet {
                    source: "main.st".into(),
                    lines: vec![3, 8],
                    condition: None,
                    hit_condition: None,
                    log_message: None,
                },
                json!({
                    "id": 1,
                    "type": "breakpoints.set",
                    "auth": "token",
                    "params": { "source": "main.st", "lines": [2, 7] }
                }),
            ),
            (
                ControlAction::BreakpointsClear {
                    source: "main.st".into(),
                },
                json!({
                    "id": 1,
                    "type": "breakpoints.clear",
                    "auth": "token",
                    "params": { "source": "main.st", "lines": [] }
                }),
            ),
            (
                ControlAction::BreakpointsList,
                json!({"id": 1, "type": "breakpoints.list", "auth": "token"}),
            ),
            (
                ControlAction::Location,
                json!({"id": 1, "type": "debug.state", "auth": "token"}),
            ),
            (
                ControlAction::Stack,
                json!({"id": 1, "type": "debug.stack", "auth": "token"}),
            ),
            (
                ControlAction::Scopes { frame_id: 2 },
                json!({
                    "id": 1,
                    "type": "debug.scopes",
                    "auth": "token",
                    "params": { "frame_id": 2 }
                }),
            ),
            (
                ControlAction::Variables { reference: 7 },
                json!({
                    "id": 1,
                    "type": "debug.variables",
                    "auth": "token",
                    "params": { "variables_reference": 7 }
                }),
            ),
        ];

        for (action, expected) in cases {
            assert_eq!(build_request(&action, Some("token")), expected);
        }
    }

    /// A runtime's socket on this computer that answers one request with exactly `answer` and
    /// closes the connection; gives its endpoint and the request line it read.
    fn answering_once(answer: Vec<u8>) -> (ControlEndpoint, std::thread::JoinHandle<JsonValue>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a local port");
        let endpoint = ControlEndpoint::Tcp(listener.local_addr().expect("local address"));
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept the request");
            let mut writer = stream.try_clone().expect("clone the connection");
            let mut line = String::new();
            BufReader::new(stream)
                .read_line(&mut line)
                .expect("read the request");
            writer.write_all(&answer).expect("write the answer");
            serde_json::from_str(&line).expect("a JSON request line")
        });
        (endpoint, server)
    }

    #[test]
    fn a_runtimes_socket_gets_one_json_line_and_an_invalid_answer_is_refused() {
        // Specification 11, 6.8.1: the request is one JSON line with the action's `id`, `type` and
        // `auth`; the command accepts exactly one JSON response line, which ends with a newline,
        // carries the request's id and is at most 1 MiB long. An empty, malformed, unterminated,
        // foreign or oversized answer is a protocol failure. Wrong behaviour: any of them taken as
        // the runtime's answer, or the request reaching the runtime changed.
        let request = json!({"id": 1, "type": "status", "auth": "token"});
        let (endpoint, server) = answering_once(b"{\"id\":1,\"ok\":true}\n".to_vec());
        let response = send_control_request_value(&endpoint, &request)
            .unwrap_or_else(|error| panic!("a valid exchange: {error:#}"));
        assert_eq!(response, json!({"id": 1, "ok": true}));
        assert_eq!(server.join().expect("the runtime"), request);

        for (answer, refusal) in [
            (b"".to_vec(), "closed the connection"),
            (b"not-json\n".to_vec(), "not a control response"),
            (
                b"{\"id\":1,\"ok\":true}".to_vec(),
                "ends before its line end",
            ),
            (
                b"{\"ok\":true}\n".to_vec(),
                "control response id is missing or does not match request id 1",
            ),
            (
                b"{\"id\":2,\"ok\":true}\n".to_vec(),
                "carries id 2 instead of 1",
            ),
            (vec![b'x'; 1024 * 1024 + 1], "longer than 1048576 bytes"),
        ] {
            let (endpoint, server) = answering_once(answer);
            let error = send_control_request_value(&endpoint, &request)
                .expect_err("an invalid answer is refused");
            server.join().expect("the runtime");
            assert!(
                format!("{error:#}").contains(refusal),
                "{refusal}: {error:#}"
            );
        }
    }

    #[test]
    fn config_values_and_control_results_cover_closed_scalar_partitions() {
        let cases = [
            (" null ", JsonValue::Null),
            ("TRUE", JsonValue::Bool(true)),
            (" false ", JsonValue::Bool(false)),
            ("-17", json!(-17)),
            ("1.5", json!("1.5")),
            (" value ", json!("value")),
        ];
        for (raw, expected) in cases {
            assert_eq!(parse_config_value(raw), expected, "{raw}");
        }

        assert!(ensure_control_response_ok(&json!({"ok": true})).is_ok());
        let rejected = ensure_control_response_ok(&json!({
            "ok": false,
            "error": "denied",
            "error_code": "insufficient_role"
        }))
        .expect_err("rejected response must fail");
        assert_eq!(rejected.to_string(), "denied (insufficient_role)");
        assert_eq!(
            ensure_control_response_ok(&json!({"ok": false}))
                .expect_err("default rejection must fail")
                .to_string(),
            "control request failed"
        );
        assert!(ensure_control_response_ok(&json!({"ok": "true"}))
            .expect_err("non-boolean ok must fail")
            .to_string()
            .contains("missing boolean 'ok'"));
    }

    #[cfg(unix)]
    #[test]
    fn control_value_exchange_supports_the_unix_endpoint_variant() {
        use std::os::unix::net::UnixListener;
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let root =
            std::path::PathBuf::from("/tmp").join(format!("trt-{}-{unique}", std::process::id()));
        std::fs::create_dir(&root).expect("create Unix control test directory");
        let socket = root.join("control.sock");
        let listener = UnixListener::bind(&socket).expect("bind Unix control socket");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept Unix control request");
            let mut request = String::new();
            BufReader::new(stream.try_clone().expect("clone Unix control stream"))
                .read_line(&mut request)
                .expect("read Unix control request");
            // No token: the request carries no `auth`, as over a serial endpoint.
            assert_eq!(
                serde_json::from_str::<JsonValue>(request.trim_end()).expect("request JSON"),
                json!({"id": 1, "type": "health"})
            );
            writeln!(
                stream,
                "{}",
                json!({"id": 1, "ok": true, "result": {"ok": true}})
            )
            .expect("write Unix control response");
        });

        let response = send_control_request_value(
            &ControlEndpoint::Unix(socket.clone()),
            &json!({"id": 1, "type": "health", "auth": null}),
        )
        .expect("Unix control exchange");
        server.join().expect("Unix control server");
        assert_eq!(
            response,
            json!({"id": 1, "ok": true, "result": {"ok": true}})
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn control_value_exchange_enforces_the_established_read_timeout() {
        use std::net::TcpListener;
        use std::sync::mpsc;
        use std::time::Instant;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind timeout control listener");
        let endpoint =
            ControlEndpoint::Tcp(listener.local_addr().expect("timeout listener address"));
        let (release_tx, release_rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept timeout control request");
            let mut request = String::new();
            BufReader::new(stream.try_clone().expect("clone timeout control stream"))
                .read_line(&mut request)
                .expect("read timeout control request");
            release_rx
                .recv_timeout(Duration::from_secs(3))
                .expect("client must release the held response connection");
        });

        let started = Instant::now();
        let error = send_control_request_value(
            &endpoint,
            &json!({"id": 1, "type": "status", "auth": null}),
        )
        .expect_err("missing response must hit the read timeout");
        let elapsed = started.elapsed();
        release_tx.send(()).expect("release timeout server");
        server.join().expect("timeout control server");

        assert!(
            elapsed >= Duration::from_millis(500) && elapsed < Duration::from_secs(2),
            "control read timeout elapsed {elapsed:?}: {error:#}"
        );
    }

    /// The target of a runtime's socket on this computer, found as `target` says.
    fn local_target(target: ControlTarget) -> ResolvedControlTarget {
        ResolvedControlTarget {
            endpoint: CtlEndpoint::Socket(target.endpoint.clone()),
            auth_token: target.auth_token.clone(),
            local: Some(target),
        }
    }

    #[test]
    fn a_refused_endpoint_file_endpoint_reports_the_runtime_as_not_running() {
        let refused = trust_test_support::refused_loopback_port();
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], refused.port()));
        let target = ControlTarget {
            endpoint: ControlEndpoint::Tcp(addr),
            endpoint_text: format!("tcp://{addr}"),
            source: EndpointSource::EndpointFile,
            auth_token: None,
            cert_sha256: None,
            endpoint_file_skipped: None,
        };

        let error = send_control_request(&local_target(target), &ControlAction::Status, None)
            .expect_err("a refused connection must fail");

        assert!(
            error.to_string().starts_with("runtime is not running"),
            "{error:#}"
        );
    }

    #[test]
    fn a_refused_configured_endpoint_reports_the_connection_error() {
        let refused = trust_test_support::refused_loopback_port();
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], refused.port()));
        let target = ControlTarget {
            endpoint: ControlEndpoint::Tcp(addr),
            endpoint_text: format!("tcp://{addr}"),
            source: EndpointSource::Configured,
            auth_token: None,
            cert_sha256: None,
            endpoint_file_skipped: None,
        };

        let error = send_control_request(&local_target(target), &ControlAction::Status, None)
            .expect_err("a refused connection must fail");

        assert!(
            error
                .to_string()
                .starts_with(&format!("connect control endpoint tcp://{addr}")),
            "{error:#}"
        );
    }
}

#[cfg(test)]
mod breakpoint_line_tests {
    use super::*;
    use clap::Parser;

    // Specification 11, 6.8.1: the replies of the breakpoint actions are printed with one-based
    // lines and columns. A statement the protocol places at zero-based line 2, column 0 is the
    // editor's line 3, column 1; everything else in the reply is left as it is. Catches the reply
    // printed as the protocol gives it, and other numbers (the file, the generation) changed too.
    #[test]
    fn breakpoint_replies_print_one_based_lines_and_columns() {
        let mut set = json!({
            "status": "ok",
            "file_id": 0,
            "resolved": [{"line": 2, "column": 0}, {"line": 7, "column": 4}],
            "generation": 5,
        });
        one_based_positions(&mut set);
        assert_eq!(
            set,
            json!({
                "status": "ok",
                "file_id": 0,
                "resolved": [{"line": 3, "column": 1}, {"line": 8, "column": 5}],
                "generation": 5,
            })
        );
        let mut list = json!({"breakpoints": [
            {"file_id": 1, "line": 2, "column": 0, "end_line": 2, "end_column": 9, "start": 40},
        ]});
        one_based_positions(&mut list);
        assert_eq!(
            list,
            json!({"breakpoints": [
                {"file_id": 1, "line": 3, "column": 1, "end_line": 3, "end_column": 10, "start": 40},
            ]})
        );
    }

    // Specification 11, 6.8.1: a line 0 is no line an editor shows, so the command refuses it
    // before it sends anything. Catches it sent as the protocol's line -1 or 0.
    #[test]
    fn breakpoints_set_refuses_line_zero() {
        let error = crate::cli::Cli::try_parse_from([
            "trust-runtime",
            "ctl",
            "breakpoints-set",
            "main.st",
            "0",
        ])
        .expect_err("a line counts from 1");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::ValueValidation,
            "{error}"
        );
    }
}

#[cfg(test)]
#[path = "ctl/serial_tests.rs"]
mod serial_tests;
