//! Remote control client helpers for attach sessions.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::protocol::{
    AttachArguments, Breakpoint, BreakpointLocation, BreakpointLocationsResponseBody,
    EvaluateResponseBody, IoStateEventBody, Scope, Source, StackFrame, Variable,
    VariablesArguments,
};
use trust_runtime::control::endpoint::{
    control_token_from_env, resolve_client_target, ClientTarget, ControlTargetError,
};
use trust_runtime_client::{ConnectFailed, ControlClient, ControlError, Lender};

#[cfg(test)]
mod client_tests;
pub(in crate::adapter) mod writes;

type RemoteResult<T> = std::result::Result<T, String>;

/// How often an exchange that waits for the connection looks whether it is free.
const LOOK: Duration = Duration::from_millis(1);

/// What a request of the debugger says that gave up waiting for the connection.
const BUSY: &str =
    "Another part of truST is using the connection to this runtime, for example for a \
     Download. Try again in a moment.";

/// The endpoint of a session: the one control client's, any kind that the client reaches
/// (specification 11, 6.8.0b "One control client").
pub use trust_runtime_client::ControlEndpoint as RemoteEndpoint;

#[derive(Debug, Deserialize)]
struct ControlResponse {
    #[allow(dead_code)]
    id: u64,
    ok: bool,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<String>,
    /// The stable code of a refusal that has one (specification 11).
    #[serde(default)]
    error_code: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RemoteStop {
    pub reason: String,
    pub thread_id: Option<u32>,
    pub file_id: Option<u32>,
    pub breakpoint_generation: Option<u64>,
}

/// A logpoint's message that `debug.stops` returned (specification 11 §6.13.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLog {
    pub text: String,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct RemoteDebugState {
    pub paused: bool,
    pub last_stop: Option<RemoteStop>,
}

#[derive(Debug)]
pub struct RemoteSession {
    /// Lends the connection to truST's other programs on this computer, when the session does
    /// (specification 34 PORT-05). It ends before the connection does.
    _lender: Option<Lender>,
    /// The session's one connection, on which the adapter's pollers ask too ([`Self::share`]): a
    /// runtime that serves one client at a time, as a chip does on its serial port or its network
    /// link, answers them on it (specification 11, 6.8.0b).
    connection: Arc<Connection>,
    /// How long a request waits for a connection that is lent, which another program's install can
    /// keep for minutes (specification 34 PORT-05); none for one that only this session uses.
    patience: Option<Duration>,
}

impl RemoteSession {
    /// Connects to `endpoint` through the one control client; every request carries `token`.
    pub fn connect(endpoint: RemoteEndpoint, token: Option<String>) -> RemoteResult<Self> {
        Self::open(endpoint, token, None)
    }

    /// Connects to `endpoint` as [`Self::connect`] does, trusting a `tls://` runtime by
    /// `cert_sha256` when there is one (specification 11, 6.8.0b).
    pub fn open(
        endpoint: RemoteEndpoint,
        token: Option<String>,
        cert_sha256: Option<String>,
    ) -> RemoteResult<Self> {
        let connection =
            Connection::open(endpoint, token, cert_sha256).map_err(|failed| failed.to_string())?;
        Ok(Self {
            connection: Arc::new(connection),
            _lender: None,
            patience: None,
        })
    }

    /// Connects to a resolved target. Nothing listening at the endpoint file's endpoint or at the
    /// platform default means that the runtime is not running (spec 11, section 6.8.0a).
    ///
    /// The session lends its connection to truST's other programs through a file in the folder
    /// `links` until it ends (specification 34 PORT-05), but not to a runtime's socket on this
    /// computer, which serves any number of clients. One that cannot lend it debugs all the same.
    fn connect_target(target: &ClientTarget, links: Option<&Path>) -> RemoteResult<Self> {
        let connection = Connection::open(
            target.endpoint.clone(),
            target.auth_token.clone(),
            target.cert_sha256.clone(),
        )
        .map_err(|failed| target.connect_error(&failed))?;
        let connection = Arc::new(connection);
        // The lender does not keep a connection open whose session has ended.
        let lent = Arc::downgrade(&connection);
        let lender = links
            .filter(|_| !target.endpoint.is_local_socket())
            .and_then(|links| {
                Lender::start(links, &target.endpoint, move |request, still_waits| {
                    let connection = lent.upgrade()?;
                    let relayed = connection.exchange(None, |client| {
                        still_waits().then(|| client.relay(request)).transpose()
                    });
                    relayed.ok().flatten()
                })
                .ok()
            });
        Ok(Self {
            connection,
            patience: lender.as_ref().map(|_| target.endpoint.waits().1),
            _lender: lender,
        })
    }

    /// A session on this session's connection, for the adapter's stop and I/O pollers
    /// (specification 11, 6.8.0b): each request holds the connection for its own exchange only, so
    /// that a runtime that serves one client at a time answers the pollers too.
    #[must_use]
    pub fn share(&self) -> Self {
        Self {
            connection: Arc::clone(&self.connection),
            _lender: None,
            patience: self.patience,
        }
    }

    /// Ends the wait of every exchange for the connection, also of the pollers': another program's
    /// install can keep it for minutes (specification 34 PORT-05).
    pub fn end(&self) {
        self.connection.ended.store(true, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub fn endpoint(&self) -> &RemoteEndpoint {
        &self.connection.endpoint
    }

    /// The certificate sum by which the session trusts a `tls://` runtime, when it was given one.
    #[cfg(test)]
    pub fn cert_sha256(&self) -> Option<&str> {
        self.connection.cert_sha256.as_deref()
    }

    pub fn debug_state(&mut self) -> RemoteResult<RemoteDebugState> {
        let payload = self.request("debug.state", None)?;
        let paused = payload
            .get("paused")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let last_stop = payload.get("last_stop").and_then(parse_stop);
        Ok(RemoteDebugState { paused, last_stop })
    }

    /// The stops and the logpoint messages since the last call (specification 11 §6.13.2,
    /// §6.13.3).
    pub fn debug_stops(&mut self) -> RemoteResult<(Vec<RemoteStop>, Vec<RemoteLog>)> {
        let payload = self.request("debug.stops", None)?;
        let stops = payload
            .get("stops")
            .and_then(|value| value.as_array())
            .map(|stops| stops.iter().filter_map(parse_stop).collect())
            .unwrap_or_default();
        let logs = payload
            .get("logs")
            .and_then(|value| value.as_array())
            .map(|logs| logs.iter().filter_map(parse_log).collect())
            .unwrap_or_default();
        Ok((stops, logs))
    }

    /// `breakpoints.set` of the zero-based `lines` of `source`, with each line's `options` when
    /// any line has some (specification 11 §6.13.2).
    pub fn set_breakpoints(
        &mut self,
        source: &str,
        lines: Vec<u32>,
        options: Option<Vec<Value>>,
    ) -> RemoteResult<(Vec<Breakpoint>, Option<u32>, Option<u64>)> {
        let mut params = json!({
            "source": resolved_source(source),
            "lines": lines,
        });
        if let Some(options) = options {
            params["options"] = Value::Array(options);
        }
        let payload = self.request("breakpoints.set", Some(params))?;
        let resolved = payload
            .get("resolved")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
        let breakpoints = resolved
            .into_iter()
            .filter_map(|entry| {
                let line = entry.get("line")?.as_u64()? as u32;
                let column = entry
                    .get("column")
                    .and_then(|value| value.as_u64())
                    .map(|v| v as u32);
                Some(Breakpoint {
                    id: None,
                    verified: true,
                    message: None,
                    source: Some(Source {
                        name: None,
                        path: Some(source.to_string()),
                        source_reference: None,
                    }),
                    line: Some(line),
                    column,
                    end_line: None,
                    end_column: None,
                })
            })
            .collect::<Vec<_>>();
        let file_id = payload
            .get("file_id")
            .and_then(|value| value.as_u64())
            .map(|v| v as u32);
        let generation = payload.get("generation").and_then(|value| value.as_u64());
        Ok((breakpoints, file_id, generation))
    }

    pub fn clear_breakpoints(&mut self, source: &str) -> RemoteResult<()> {
        let params = json!({
            "source": resolved_source(source),
            "lines": [],
        });
        let _payload = self.request("breakpoints.clear", Some(params))?;
        Ok(())
    }

    pub fn breakpoint_locations(
        &mut self,
        source: &str,
        line: u32,
        column: Option<u32>,
        end_line: Option<u32>,
        end_column: Option<u32>,
    ) -> RemoteResult<BreakpointLocationsResponseBody> {
        let params = json!({
            "source": resolved_source(source),
            "line": line,
            "column": column,
            "end_line": end_line,
            "end_column": end_column,
        });
        let payload = self.request("debug.breakpoint_locations", Some(params))?;
        let breakpoints = payload
            .get("breakpoints")
            .and_then(|value| value.as_array())
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| {
                        let line = entry.get("line")?.as_u64()? as u32;
                        let column = entry
                            .get("column")
                            .and_then(|value| value.as_u64())
                            .map(|v| v as u32);
                        Some(BreakpointLocation {
                            line,
                            column,
                            end_line: None,
                            end_column: None,
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(BreakpointLocationsResponseBody { breakpoints })
    }

    pub fn stack_trace(&mut self) -> RemoteResult<Vec<StackFrame>> {
        let payload = self.request("debug.stack", None)?;
        let frames = payload
            .get("stack_frames")
            .cloned()
            .unwrap_or_else(|| json!([]));
        let stack_frames =
            serde_json::from_value::<Vec<StackFrame>>(frames).map_err(|err| err.to_string())?;
        Ok(stack_frames)
    }

    pub fn scopes(&mut self, frame_id: u32) -> RemoteResult<Vec<Scope>> {
        let payload = self.request("debug.scopes", Some(json!({ "frame_id": frame_id })))?;
        let scopes = payload.get("scopes").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value::<Vec<Scope>>(scopes).map_err(|err| err.to_string())
    }

    /// The children of `args.variables_reference`. The client's `filter`, `start` and `count` go
    /// to the runtime as they are, and an argument the client left out is left out: the runtime
    /// cuts the page, and its entries carry their `indexedVariables` and `namedVariables`
    /// (specification 13, "Variables / Evaluate").
    pub fn variables(&mut self, args: &VariablesArguments) -> RemoteResult<Vec<Variable>> {
        let mut params = json!({ "variables_reference": args.variables_reference });
        if let Some(filter) = args.filter {
            params["filter"] = json!(filter);
        }
        if let Some(start) = args.start {
            params["start"] = json!(start);
        }
        if let Some(count) = args.count {
            params["count"] = json!(count);
        }
        let payload = self.request("debug.variables", Some(params))?;
        let vars = payload
            .get("variables")
            .cloned()
            .unwrap_or_else(|| json!([]));
        serde_json::from_value::<Vec<Variable>>(vars).map_err(|err| err.to_string())
    }

    /// `debug.evaluate` of the compiled expression `expr`, version 1 (specification 11 §6.13.2).
    pub fn evaluate_compiled(
        &mut self,
        expr: &[u8],
        frame_id: Option<u32>,
    ) -> RemoteResult<EvaluateResponseBody> {
        let mut params = compiled_expression(expr);
        params["frame_id"] = json!(frame_id);
        let payload = self.request("debug.evaluate", Some(params))?;
        evaluate_body(payload)
    }

    /// `bytecode.reload` with the program `image`: the runtime changes its running program online
    /// (specification 44 §12).
    pub fn reload_program(&mut self, image: &[u8]) -> RemoteResult<()> {
        use base64::Engine as _;
        let params = json!({ "bytes": base64::engine::general_purpose::STANDARD.encode(image) });
        let _ = self.request("bytecode.reload", Some(params))?;
        Ok(())
    }

    pub fn pause(&mut self) -> RemoteResult<()> {
        let _ = self.request("pause", None)?;
        Ok(())
    }

    pub fn resume(&mut self) -> RemoteResult<()> {
        let _ = self.request("resume", None)?;
        Ok(())
    }

    pub fn step_in(&mut self) -> RemoteResult<()> {
        let _ = self.request("step_in", None)?;
        Ok(())
    }

    pub fn step_over(&mut self) -> RemoteResult<()> {
        let _ = self.request("step_over", None)?;
        Ok(())
    }

    pub fn step_out(&mut self) -> RemoteResult<()> {
        let _ = self.request("step_out", None)?;
        Ok(())
    }

    pub fn io_state(&mut self) -> RemoteResult<IoStateEventBody> {
        let payload = self.request("io.read", None)?;
        Ok(IoStateEventBody::from_read(&payload))
    }

    /// `io.write` of `value` at `address`, sent again while the runtime is busy
    /// (`write_request`).
    pub fn io_write(&mut self, address: &str, value: &str) -> RemoteResult<()> {
        let params = json!({
            "address": address,
            "value": value,
        });
        let _ = self.write_request("io.write", &params)?;
        Ok(())
    }

    /// `io.force` of `value` at `address`, sent again while the runtime is busy
    /// (`write_request`).
    pub fn io_force(&mut self, address: &str, value: &str) -> RemoteResult<()> {
        let params = json!({
            "address": address,
            "value": value,
        });
        let _ = self.write_request("io.force", &params)?;
        Ok(())
    }

    /// `io.unforce` of `address`, sent again while the runtime is busy
    /// (`write_request`).
    pub fn io_unforce(&mut self, address: &str) -> RemoteResult<()> {
        let params = json!({
            "address": address,
        });
        let _ = self.write_request("io.unforce", &params)?;
        Ok(())
    }

    fn request(&mut self, kind: &str, params: Option<Value>) -> RemoteResult<Value> {
        let response = self.exchange(kind, params)?;
        answer(response)
    }

    /// Sends the request `kind` with `params` and reads the runtime's response. The reply to
    /// `bytecode.reload` is awaited as long as the runtime may take to answer it, every other reply
    /// as long as the endpoint's wait (specification 11, 6.8.1).
    fn exchange(&mut self, kind: &str, params: Option<Value>) -> RemoteResult<ControlResponse> {
        let request = json!({"type": kind, "params": params});
        let response = self
            .connection
            .exchange(self.patience, |client| client.send(&request))?;
        serde_json::from_value(response).map_err(|error| error.to_string())
    }
}

/// A session's connection to its runtime: the one control client, with the waits of the runtime's
/// endpoint, its response limit and its checks of a response (specification 11, 6.8.0b and 6.8.1).
#[derive(Debug)]
struct Connection {
    endpoint: RemoteEndpoint,
    token: Option<String>,
    /// The certificate sum by which a `tls://` runtime is trusted, when the session was given one:
    /// the sum that the runtime's endpoint file names (specification 11, 6.8.0b).
    cert_sha256: Option<String>,
    /// `None` after an exchange that failed, until the next one opens the connection again.
    client: Mutex<Option<ControlClient>>,
    /// Whether the session has ended.
    ended: AtomicBool,
}

impl Connection {
    fn open(
        endpoint: RemoteEndpoint,
        token: Option<String>,
        cert_sha256: Option<String>,
    ) -> Result<Self, ConnectFailed> {
        let connection = Self {
            endpoint,
            token,
            cert_sha256,
            client: Mutex::new(None),
            ended: AtomicBool::new(false),
        };
        let client = connection.new_client()?;
        Ok(Self {
            client: Mutex::new(Some(client)),
            ..connection
        })
    }

    fn new_client(&self) -> Result<ControlClient, ConnectFailed> {
        ControlClient::open_to_lend(
            &self.endpoint,
            self.token.as_deref(),
            self.cert_sha256.as_deref(),
        )
    }

    /// The connection, once no other exchange is on it. An error when the session ends before that, or
    /// when the wait is longer than `patience`.
    fn held(
        &self,
        patience: Option<Duration>,
    ) -> RemoteResult<MutexGuard<'_, Option<ControlClient>>> {
        let began = Instant::now();
        loop {
            match self.client.try_lock() {
                Ok(held) => return Ok(held),
                // A thread that panicked leaves the connection to the others as it is.
                Err(TryLockError::Poisoned(held)) => return Ok(held.into_inner()),
                Err(TryLockError::WouldBlock) => {}
            }
            if self.ended.load(Ordering::Relaxed) {
                return Err("the session has ended".to_string());
            }
            if patience.is_some_and(|patience| began.elapsed() >= patience) {
                return Err(BUSY.to_string());
            }
            std::thread::sleep(LOOK);
        }
    }

    /// Does `exchange` on the connection, one at a time, once it is free, for which it waits at most
    /// `patience`.
    ///
    /// After an exchange that failed, the next one opens a new connection, since a reply that came
    /// too late may still wait on the old one; the failed request is not sent again (specification
    /// 11, 6.8.1).
    fn exchange<T>(
        &self,
        patience: Option<Duration>,
        exchange: impl FnOnce(&mut ControlClient) -> Result<T, ControlError>,
    ) -> RemoteResult<T> {
        let mut held = self.held(patience)?;
        let mut client = match held.take() {
            Some(client) => client,
            None => self.new_client().map_err(|failed| failed.to_string())?,
        };
        let response = exchange(&mut client).map_err(|error| error.to_string())?;
        *held = Some(client);
        Ok(response)
    }
}

/// The result of the runtime's `response`, or the text of its refusal.
fn answer(response: ControlResponse) -> RemoteResult<Value> {
    if !response.ok {
        let message = response
            .error
            .unwrap_or_else(|| "request failed".to_string());
        return Err(message);
    }
    Ok(response.result.unwrap_or_else(|| json!({})))
}

/// A compiled expression, version 1, as a control request carries it: `expr_version` and the base64
/// of its bytes (specification 11 §6.13.2).
pub fn compiled_expression(bytes: &[u8]) -> Value {
    use base64::Engine as _;
    json!({
        "expr_version": 1,
        "expr": base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// A `debug.evaluate` answer as the control protocol carries it, in snake case (specification 11
/// §6.13.2).
#[derive(Debug, Deserialize)]
struct EvaluateReply {
    result: String,
    #[serde(default, rename = "type")]
    type_name: Option<String>,
    #[serde(default)]
    variables_reference: u32,
}

/// The DAP body of the `debug.evaluate` answer `payload`.
fn evaluate_body(payload: Value) -> RemoteResult<EvaluateResponseBody> {
    let reply = serde_json::from_value::<EvaluateReply>(payload).map_err(|err| err.to_string())?;
    Ok(EvaluateResponseBody {
        result: reply.result,
        r#type: reply.type_name,
        variables_reference: reply.variables_reference,
        named_variables: None,
        indexed_variables: None,
    })
}

/// Attaches to a running runtime (spec 13 attach arguments; spec 11, sections 6.8.0a and 6.8.1).
/// The explicit `endpoint` argument is used as it is. Without one, the project folder named by
/// `runtimeRoot` resolves the endpoint: the endpoint file, then the configured endpoint, then the
/// platform default. The token is the explicit `authToken`, else `TRUST_CTL_TOKEN`, else the
/// project's token.
pub fn attach_from_args(
    args: &AttachArguments,
) -> RemoteResult<(RemoteSession, Option<RemoteDebugState>)> {
    attach_with(args, control_token_from_env(), Lender::folder().as_deref())
}

/// [`attach_from_args`] with the `TRUST_CTL_TOKEN` value and the folder of the lent links given, so
/// that tests do not depend on the environment.
pub(super) fn attach_with(
    args: &AttachArguments,
    env_token: Option<String>,
    links: Option<&Path>,
) -> RemoteResult<(RemoteSession, Option<RemoteDebugState>)> {
    let target = resolve_attach_target(args, env_token)?;
    let mut session = RemoteSession::connect_target(&target, links)?;
    let state = session.debug_state().ok();
    let _ = session.debug_stops();
    Ok((session, state))
}

/// The endpoint and token that an attach request names (spec 13).
pub(super) fn resolve_attach_target(
    args: &AttachArguments,
    env_token: Option<String>,
) -> RemoteResult<ClientTarget> {
    let explicit = args
        .additional
        .get("endpoint")
        .and_then(|value| value.as_str());
    let project = args
        .additional
        .get("runtimeRoot")
        .and_then(|value| value.as_str())
        .map(PathBuf::from);
    let token = args
        .additional
        .get("authToken")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .or(env_token);
    resolve_client_target(project.as_deref(), explicit, token.as_deref(), None).map_err(|error| {
        match error.downcast_ref::<ControlTargetError>() {
            Some(ControlTargetError::NoTarget) => {
                "attach requires endpoint or runtimeRoot".to_string()
            }
            _ => format!("{error:#}"),
        }
    })
}

fn parse_log(value: &Value) -> Option<RemoteLog> {
    let number = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|number| u32::try_from(number).ok())
    };
    Some(RemoteLog {
        text: value.get("text")?.as_str()?.to_string(),
        path: value
            .get("path")
            .and_then(Value::as_str)
            .map(str::to_string),
        line: number("line"),
        column: number("column"),
    })
}

fn parse_stop(value: &Value) -> Option<RemoteStop> {
    let reason = value.get("reason")?.as_str()?.to_string();
    let thread_id = value
        .get("thread_id")
        .and_then(|value| value.as_u64())
        .map(|value| value as u32);
    let file_id = value
        .get("file_id")
        .and_then(|value| value.as_u64())
        .map(|value| value as u32);
    let breakpoint_generation = value
        .get("breakpoint_generation")
        .and_then(|value| value.as_u64());
    Some(RemoteStop {
        reason,
        thread_id,
        file_id,
        breakpoint_generation,
    })
}

/// The client's path of a file the runtime names by `path` (specification 13, "Stack Trace and
/// Navigation"): a label, the path relative to the project root that a compiled program's file table
/// holds, under `root`, the folder the program was built from; a path under the root as the build
/// resolved it through symbolic links, under `root` as the client named it; any other path, or one
/// with no root to resolve it against, stays as it is.
pub(super) fn client_source_path(root: Option<&std::path::Path>, path: String) -> String {
    let Some(root) = root else {
        return path;
    };
    let file = std::path::Path::new(&path);
    if file.is_relative() {
        let mut file = root.to_path_buf();
        file.extend(path.split('/'));
        return file.to_string_lossy().into_owned();
    }
    let resolved_root = trust_runtime::runtime_sources::canonicalize_lossy(root);
    match file.strip_prefix(&resolved_root) {
        Ok(rest) if resolved_root != root => root.join(rest).to_string_lossy().into_owned(),
        _ => path,
    }
}

/// `source` as the runtime's build named it: through the symbolic links of this computer, as the
/// build reads the project's files (`trust_runtime::runtime_sources`), so that a project opened
/// through a link finds its sources (specification 13, "Breakpoint evaluation, source resolution,
/// and hook contract"). A path that does not resolve is sent as given.
fn resolved_source(source: &str) -> String {
    trust_runtime::runtime_sources::canonicalize_lossy(std::path::Path::new(source))
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod client_source_path_tests {
    use std::path::Path;

    use super::client_source_path;

    /// Specification 13, "Stack Trace and Navigation": a label, relative to the project root with `/`
    /// separators, becomes the file under the root; an absolute path, and a label with no root to
    /// resolve it against, stay as they are. Catches frames that keep the label, which the editor
    /// cannot open, and paths that the adapter would move although the runtime named the file.
    #[test]
    fn a_label_resolves_under_the_project_root_and_a_path_stays() {
        let root = trust_test_support::unique_temp_path("project");
        assert_eq!(
            client_source_path(Some(&root), String::from("src/lib/Main.st")),
            root.join("src")
                .join("lib")
                .join("Main.st")
                .to_string_lossy()
        );
        let absolute = root
            .join("src")
            .join("Main.st")
            .to_string_lossy()
            .into_owned();
        assert_eq!(client_source_path(Some(&root), absolute.clone()), absolute);
        assert_eq!(
            client_source_path(None::<&Path>, String::from("src/Main.st")),
            "src/Main.st"
        );
    }

    /// Specification 13, "Stack Trace and Navigation" rule 5: a project the client opened through a
    /// symbolic link, as macOS's temporary folder `/var` links to `/private/var`, keeps the client's
    /// path for a file the build named through the link's target, so the editor opens the file it
    /// has open. A path outside the project stays. Catches frames that name the resolved path, which
    /// the editor opens as a second file.
    #[cfg(unix)]
    #[test]
    fn a_file_the_build_resolved_through_a_link_keeps_the_clients_path() {
        let folder = trust_test_support::unique_temp_path("trust-dap-link");
        let target = folder.join("target");
        std::fs::create_dir_all(target.join("src")).expect("project folder");
        let link = folder.join("link");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link).expect("symbolic link");
        let resolved = std::fs::canonicalize(&target)
            .expect("resolved project")
            .join("src")
            .join("Main.st");
        assert_eq!(
            client_source_path(Some(&link), resolved.to_string_lossy().into_owned()),
            link.join("src").join("Main.st").to_string_lossy()
        );
        let elsewhere = std::fs::canonicalize(&folder)
            .expect("resolved folder")
            .join("Other.st")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            client_source_path(Some(&link), elsewhere.clone()),
            elsewhere
        );
        std::fs::remove_dir_all(&folder).expect("remove the project folder");
    }
}
