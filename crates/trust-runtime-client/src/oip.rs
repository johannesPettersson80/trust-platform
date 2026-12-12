//! OIP Live Link v1 (specification 25 §6.11): pairing, the active program's hello, the observation
//! stream and mutations. Every request goes to the simulator's fixed desktop endpoint, through no
//! proxy and no redirect. Only pairing is unauthenticated, and a mutation is never retried.
//!
//! The pair's token lives only in [`Client`] and in the caller's secret storage: it is never part of
//! an error, a log or the hello that this module returns.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::BufRead;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

mod stream;
#[cfg(test)]
mod tests;
mod transport;

pub use stream::{Event as StreamEvent, Observations, Reader as StreamReader};

/// Where the desktop simulator answers (specification 25 §6.11).
pub const ENDPOINT: &str = "http://127.0.0.1:5190";
/// The only Live Link version that this client speaks.
pub const VERSION: u64 = 1;
/// The largest module that `/v1/program` carries: 16 MiB.
pub const MAX_PROGRAM_BYTES: usize = 16 * 1024 * 1024;
/// The most names that one `/v1/stream` subscription carries.
pub const MAX_STREAM_NAMES: usize = 5000;

/// How long pairing and the other requests wait.
const PAIR_TIMEOUT: Duration = Duration::from_secs(120);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// The speeds that `/v1/control` accepts with `speed`.
const SPEEDS: [f64; 5] = [0.5, 1.0, 2.0, 4.0, 8.0];

/// A permission that the engineer grants in OIP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    /// Replace the active program.
    Load,
    /// Run, pause, resume, stop, reload, step or change speed.
    Control,
    /// Write values.
    Write,
    /// Force and release values.
    Force,
}

impl Permission {
    const ALL: [Self; 4] = [Self::Load, Self::Control, Self::Write, Self::Force];

    /// The name that OIP and the pairing request use.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Control => "control",
            Self::Write => "write",
            Self::Force => "force",
        }
    }
}

/// Why a Live Link request has no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LiveLinkError {
    /// The endpoint could not be reached, or the exchange failed.
    #[error("the OIP Live Link did not answer: {message}")]
    Transport {
        /// What failed, as the client words it.
        message: String,
    },
    /// Live Link returned an unsuccessful HTTP status. The server body stays private.
    #[error("OIP refused the request (HTTP {0})")]
    Remote(u16),
    /// The stream ended with an application error.
    #[error("OIP ended the Live Link stream with an error")]
    Stream,
    /// OIP did not finish the requested operation.
    #[error("OIP interrupted the operation or did not confirm completion")]
    Incomplete,
    /// The answer is not the Live Link v1 that this client speaks.
    #[error("OIP's answer is not Live Link v1: {0}")]
    Protocol(String),
    /// The pair was not granted the permission that the mutation needs.
    #[error("OIP did not grant the {0} permission")]
    Permission(&'static str),
    /// OIP is not on the program that the caller expected.
    #[error("OIP is not on the expected program")]
    Program,
    /// The engineer did not confirm the load.
    #[error("the engineer did not confirm the program")]
    Unconfirmed,
    /// The module is larger than [`MAX_PROGRAM_BYTES`].
    #[error("the module is {size} bytes, more than the {limit}-byte limit")]
    TooLarge {
        /// The module's length.
        size: usize,
        /// The limit.
        limit: usize,
    },
    /// The module's SHA-256 is not the project's.
    #[error("the module, manifest and build digests disagree")]
    Digest {
        /// The project's digest.
        expected: String,
        /// The module's digest.
        actual: String,
    },
}

/// The permissions that a hello grants to this pairing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Allowed([bool; Permission::ALL.len()]);

impl Allowed {
    /// Whether the engineer granted this permission.
    #[must_use]
    pub fn allows(self, permission: Permission) -> bool {
        self.0[permission as usize]
    }

    fn from_json(value: &Value) -> Result<Self, LiveLinkError> {
        let mut granted = Self::default();
        for permission in Permission::ALL {
            granted.0[permission as usize] = truth(value, permission.as_str())?;
        }
        Ok(granted)
    }
}

/// The inventory of a single running program from Live Link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    /// OIP's program id.
    pub program: Option<String>,
    /// Declared names and corresponding PLC types.
    pub variables: BTreeMap<String, String>,
}

impl Inventory {
    fn parse(value: &Value) -> Result<Self, LiveLinkError> {
        let program = match value.get("program") {
            Some(Value::Null) => None,
            Some(Value::String(id)) if !id.is_empty() => Some(id.clone()),
            _ => return Err(LiveLinkError::Program),
        };
        let rows = value["variables"]
            .as_array()
            .ok_or_else(|| LiveLinkError::Protocol("missing variable list".into()))?;
        let mut variables = BTreeMap::new();
        for row in rows {
            let name = text(row, "name")?;
            let ty = text(row, "type")?;
            if name.is_empty() || ty.is_empty() || variables.insert(name, ty).is_some() {
                return Err(LiveLinkError::Protocol("invalid variable inventory".into()));
            }
        }
        if program.is_none() && !variables.is_empty() {
            return Err(LiveLinkError::Program);
        }
        Ok(Self { program, variables })
    }
}

/// The kind of the active OIP program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramKind {
    /// A module, whose values the stream may carry.
    Module,
    /// A text program.
    Text,
}

impl ProgramKind {
    fn parse(text: &str) -> Result<Self, LiveLinkError> {
        match text {
            "module" => Ok(Self::Module),
            "text" => Ok(Self::Text),
            _ => Err(LiveLinkError::Protocol("unknown program kind".into())),
        }
    }
}

/// The active program that a hello identifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramInfo {
    /// OIP's program id.
    pub id: String,
    /// A module or a text program.
    pub kind: ProgramKind,
    /// A module's source SHA-256, lower hex; `None` for a text program.
    pub source: Option<String>,
    /// The program's variable count, when OIP gives one.
    pub variables: Option<u64>,
}

impl ProgramInfo {
    fn from_json(value: &Value) -> Result<Self, LiveLinkError> {
        let id = text(value, "id")?;
        if id.is_empty() {
            return Err(LiveLinkError::Protocol("OIP's program has no id".into()));
        }
        let kind = ProgramKind::parse(&text(value, "kind")?)?;
        let source = match value.get("source") {
            Some(Value::Null) | None => None,
            Some(Value::String(source)) if is_digest(source) => Some(source.clone()),
            Some(_) => {
                return Err(LiveLinkError::Protocol(
                    "OIP's program source is not a lower-hex SHA-256".into(),
                ));
            }
        };
        let variables = match value.get("variables") {
            Some(Value::Number(number)) => number.as_u64(),
            Some(Value::Null) | None => None,
            Some(_) => {
                return Err(LiveLinkError::Protocol(
                    "OIP's variable count is not a number".into(),
                ));
            }
        };
        Ok(Self {
            id,
            kind,
            source,
            variables,
        })
    }
}

/// The program that a caller expects a mutation or observation to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramIdentity {
    /// OIP's program id.
    pub id: String,
    /// A module or a text program.
    pub kind: ProgramKind,
    /// A module's source SHA-256, lower hex.
    pub source: Option<String>,
}

impl ProgramIdentity {
    /// The identity that a hello's program gives.
    #[must_use]
    pub fn of(program: &ProgramInfo) -> Self {
        Self {
            id: program.id.clone(),
            kind: program.kind,
            source: program.source.clone(),
        }
    }

    /// Whether `program` is this program.
    #[must_use]
    pub fn matches(&self, program: Option<&ProgramInfo>) -> bool {
        program.is_some_and(|program| {
            program.id == self.id
                && program.kind == self.kind
                && program.source == self.source
                && (self.kind != ProgramKind::Module || self.source.is_some())
        })
    }
}

/// The simulator's state as a hello or a `state` event gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// Whether the program runs.
    pub running: bool,
    /// Whether it is paused.
    pub paused: bool,
    /// The simulation speed.
    pub speed: f64,
    /// The simulation time.
    pub time: f64,
    /// A fault's message or name; `None` without one.
    pub fault: Option<String>,
}

impl State {
    fn from_json(value: &Value) -> Result<Self, LiveLinkError> {
        Ok(Self {
            running: truth(value, "running")?,
            paused: truth(value, "paused")?,
            speed: number(value, "speed")?,
            time: number(value, "time")?,
            fault: match value.get("fault") {
                Some(Value::Null | Value::Bool(false)) | None => None,
                Some(Value::String(fault)) => Some(fault.clone()),
                Some(Value::Bool(true)) => Some(String::from("fault")),
                Some(_) => {
                    return Err(LiveLinkError::Protocol(
                        "OIP's fault is not text or null".into(),
                    ));
                }
            },
        })
    }
}

/// The active program, its permissions, state and forced names: `/v1/hello`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hello {
    /// The application's name.
    pub app: String,
    /// Its version.
    pub version: String,
    /// The permissions of this pairing.
    pub allowed: Allowed,
    /// The active program; `None` when OIP runs none.
    pub program: Option<ProgramInfo>,
    /// The simulator's state.
    pub state: State,
    /// The names that are forced.
    pub forced: Vec<String>,
}

impl Hello {
    /// Reads and validates a hello; only Live Link v1 with every field is accepted.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Protocol`] for another version, or a malformed field.
    pub fn from_json(value: &Value) -> Result<Self, LiveLinkError> {
        if value.get("oip").and_then(Value::as_u64) != Some(VERSION) {
            return Err(LiveLinkError::Protocol(format!(
                "OIP did not answer Live Link v{VERSION}"
            )));
        }
        let app = text(value, "app")?;
        if app != "Open Industry Project" {
            return Err(LiveLinkError::Protocol(
                "unexpected Live Link application".into(),
            ));
        }
        let program = match value.get("program") {
            Some(Value::Null) => None,
            None => return Err(LiveLinkError::Protocol("no program field".into())),
            Some(program) => Some(ProgramInfo::from_json(program)?),
        };
        Ok(Self {
            app,
            version: text(value, "version")?,
            allowed: Allowed::from_json(
                value
                    .get("allowed")
                    .ok_or_else(|| LiveLinkError::Protocol("OIP's hello has no allowed".into()))?,
            )?,
            program,
            state: State::from_json(
                value
                    .get("state")
                    .ok_or_else(|| LiveLinkError::Protocol("OIP's hello has no state".into()))?,
            )?,
            forced: names(value, "forced")?,
        })
    }

    /// The active program's identity, when OIP runs one.
    #[must_use]
    pub fn identity(&self) -> Option<ProgramIdentity> {
        self.program.as_ref().map(ProgramIdentity::of)
    }

    /// Whether this hello grants `permission` for the expected program.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Permission`] without the permission, [`LiveLinkError::Program`] for
    /// another program.
    pub fn authorize(
        &self,
        permission: Permission,
        expected: Option<&ProgramIdentity>,
    ) -> Result<(), LiveLinkError> {
        if !self.allowed.allows(permission) {
            return Err(LiveLinkError::Permission(permission.as_str()));
        }
        let matches = match expected {
            Some(id) => id.matches(self.program.as_ref()),
            None => {
                self.program.is_none()
                    && !self.state.running
                    && matches!(permission, Permission::Control | Permission::Load)
            }
        };
        if !matches {
            return Err(LiveLinkError::Program);
        }
        Ok(())
    }

    /// Whether the stream may display this hello's module's values: its source SHA-256, program id
    /// and module kind all match the expected program.
    #[must_use]
    pub fn displays_values_for(&self, expected: &ProgramIdentity) -> bool {
        expected.kind == ProgramKind::Module
            && self.program.as_ref().is_some_and(|program| {
                program.kind == ProgramKind::Module
                    && program.id == expected.id
                    && program.source.is_some()
                    && program.source == expected.source
            })
    }
}

/// A control that `/v1/control` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAction {
    /// Run.
    Run,
    /// Pause.
    Pause,
    /// Resume.
    Resume,
    /// Stop.
    Stop,
    /// Reload.
    Reload,
    /// Step one physics tick. OIP chooses the PLC tasks due on that tick.
    Step,
    /// Change the simulation speed.
    Speed,
}

impl ControlAction {
    /// The action's word in the request.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Stop => "stop",
            Self::Reload => "reload",
            Self::Step => "step",
            Self::Speed => "speed",
        }
    }
}

/// OIP's answer to a mutation, kept whole: its `done`, `refused` or `around` is never rewritten.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    /// The HTTP status.
    pub status: u16,
    /// OIP's JSON answer.
    pub body: Value,
}

impl Reply {
    fn acknowledged(self) -> Result<Self, LiveLinkError> {
        if self.done() != Some(true) || self.body["interrupted"] == true {
            return Err(LiveLinkError::Incomplete);
        }
        Ok(self)
    }

    /// The simulated time and number of physics ticks in a completed step.
    /// The corresponding status event can arrive later.
    #[must_use]
    pub fn step_result(&self) -> Option<(f64, u64)> {
        if self.done() != Some(true) || self.body["interrupted"] == true {
            return None;
        }
        Some((self.body["time"].as_f64()?, self.body["steps"].as_u64()?))
    }

    /// The answer's `done`, when it has one.
    #[must_use]
    pub fn done(&self) -> Option<bool> {
        self.body.get("done").and_then(Value::as_bool)
    }

    /// The answer's `refused`, when it has one.
    #[must_use]
    pub fn refused(&self) -> Option<&Value> {
        self.body.get("refused")
    }

    /// The answer's `around`, when it has one.
    #[must_use]
    pub fn around(&self) -> Option<&Value> {
        self.body.get("around")
    }

    /// The answer as OIP gave it.
    #[must_use]
    pub fn into_body(self) -> Value {
        self.body
    }
}

/// A module to replace the active program with, checked before anything is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramUpload {
    /// The program's name.
    pub name: String,
    /// The module's bytes.
    pub wasm: Vec<u8>,
    /// OIP's manifest object.
    pub manifest: Value,
    /// The build report's module SHA-256, lower hex.
    pub expected_sha256: String,
}

impl ProgramUpload {
    /// A module for `name`, with the project's digest.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        wasm: Vec<u8>,
        manifest: Value,
        expected_sha256: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            wasm,
            manifest,
            expected_sha256: expected_sha256.into(),
        }
    }

    /// The module's SHA-256, lower hex.
    #[must_use]
    pub fn sha256(&self) -> String {
        lower_hex(&Sha256::digest(&self.wasm))
    }

    /// The Live Link id for the uploaded bytes and manifest. OIP's moduleKey hashes
    /// the digest, a newline and the compact manifest, including its property order.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent pairs and a missing source identity.
    pub fn identity(&self) -> Result<ProgramIdentity, LiveLinkError> {
        self.validate()?;
        let source = self.manifest["source"]["sha256"]
            .as_str()
            .filter(|value| is_digest(value))
            .ok_or(LiveLinkError::Program)?;
        let mut hash = Sha256::new();
        hash.update(self.expected_sha256.as_bytes());
        hash.update(b"\n");
        hash.update(self.manifest.to_string().as_bytes());
        Ok(ProgramIdentity {
            id: lower_hex(&hash.finalize()),
            kind: ProgramKind::Module,
            source: Some(source.to_owned()),
        })
    }

    /// Checks the module locally: an object manifest, a name, at most 16 MiB, and the project's
    /// lower-hex SHA-256.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Protocol`] for a missing name or a manifest that is no object,
    /// [`LiveLinkError::TooLarge`] over the limit, and [`LiveLinkError::Digest`] for another
    /// digest.
    pub fn validate(&self) -> Result<(), LiveLinkError> {
        if self.name.trim().is_empty() {
            return Err(LiveLinkError::Protocol(
                "the program to load has no name".into(),
            ));
        }
        if !self.manifest.is_object() {
            return Err(LiveLinkError::Protocol(
                "the program's manifest is not an object".into(),
            ));
        }
        if self.wasm.len() > MAX_PROGRAM_BYTES {
            return Err(LiveLinkError::TooLarge {
                size: self.wasm.len(),
                limit: MAX_PROGRAM_BYTES,
            });
        }
        let actual = self.sha256();
        if self.manifest["oip"] != VERSION || !is_digest(&self.expected_sha256) {
            return Err(LiveLinkError::Protocol(
                "invalid v1 manifest or build digest".into(),
            ));
        }
        if actual != self.expected_sha256 || self.manifest["module"] != actual {
            return Err(LiveLinkError::Digest {
                expected: self.expected_sha256.clone(),
                actual,
            });
        }
        Ok(())
    }
}

/// A paired OIP client. The token is kept in memory only, and this type has no `Debug`.
pub struct Client {
    token: String,
    http: transport::Http,
}

impl Client {
    /// A client for a pair's token; every request then carries `Authorization: Bearer`.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Protocol`] for a blank token.
    pub fn new(token: impl Into<String>) -> Result<Self, LiveLinkError> {
        let token = token.into();
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(LiveLinkError::Protocol("invalid pairing token".into()));
        }
        Ok(Self {
            token,
            http: transport::Http::new(REQUEST_TIMEOUT),
        })
    }

    /// Pairs with OIP, asking only for `wants`, and returns the token for the caller's secret
    /// storage. This is the only request without authentication.
    ///
    /// # Errors
    ///
    /// A transport failure, OIP's refusal, an answer without a token, or a malformed answer.
    pub fn pair(wants: &[Permission]) -> Result<String, LiveLinkError> {
        let body = pair_body(wants);
        let reply = transport::Http::new(PAIR_TIMEOUT).request(
            transport::Method::Post,
            "/v1/pair",
            None,
            Some(&body),
        )?;
        let token = reply
            .body
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| LiveLinkError::Protocol("the pairing answer has no token".into()))?;
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(LiveLinkError::Protocol("invalid pairing token".into()));
        }
        Ok(token)
    }

    /// The active program, permissions and state, freshly read from `/v1/hello`.
    ///
    /// # Errors
    ///
    /// A transport failure, OIP's refusal, or a malformed answer.
    pub fn hello(&self) -> Result<Hello, LiveLinkError> {
        let body =
            self.http
                .request(transport::Method::Get, "/v1/hello", Some(&self.token), None)?;
        Hello::from_json(&body.body)
    }

    /// The inventory of the active program from `/v1/variables`.
    ///
    /// # Errors
    ///
    /// A transport failure, OIP's refusal, or a malformed answer.
    pub fn variables(&self) -> Result<Inventory, LiveLinkError> {
        let body = self.http.request(
            transport::Method::Get,
            "/v1/variables",
            Some(&self.token),
            None,
        )?;
        Inventory::parse(&body.body)
    }

    /// Subscribes to `names` (1 to [`MAX_STREAM_NAMES`]) and reads the stream, displaying values
    /// only for `expected`'s module.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Protocol`] for a name count outside the bound or blank names, and a
    /// transport failure or OIP's refusal.
    pub fn stream(
        &self,
        names: &[String],
        expected: &ProgramIdentity,
    ) -> Result<StreamReader<Box<dyn BufRead + Send>>, LiveLinkError> {
        if names.is_empty() || names.len() > MAX_STREAM_NAMES {
            return Err(LiveLinkError::Protocol(format!(
                "a stream needs 1 to {MAX_STREAM_NAMES} names"
            )));
        }
        if names.iter().any(|name| name.trim().is_empty()) {
            return Err(LiveLinkError::Protocol("a stream name is empty".into()));
        }
        let reader =
            self.http
                .open_stream("/v1/stream", &self.token, &json!({ "names": names }))?;
        Ok(StreamReader::new(reader, expected.clone()))
    }

    /// Runs, pauses, resumes, stops, reloads, steps or changes speed after a fresh hello grants
    /// `control` for `expected`.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Protocol`] for an invalid speed, a transport failure, OIP's refusal, a
    /// missing permission, or another program.
    pub fn control(
        &self,
        expected: Option<&ProgramIdentity>,
        action: ControlAction,
        speed: Option<f64>,
    ) -> Result<Reply, LiveLinkError> {
        let body = match (action, speed) {
            (ControlAction::Speed, Some(speed)) if SPEEDS.contains(&speed) => {
                json!({ "action": action.as_str(), "speed": speed })
            }
            (ControlAction::Speed, _) => {
                return Err(LiveLinkError::Protocol(
                    "speed needs one of 0.5, 1, 2, 4 or 8".into(),
                ));
            }
            (_, None) => json!({ "action": action.as_str() }),
            (_, Some(_)) => {
                return Err(LiveLinkError::Protocol("only speed carries a speed".into()));
            }
        };
        let reply = self.mutate(Permission::Control, expected, "/v1/control", &body)?;
        if matches!(action, ControlAction::Step) && !matches!(reply.step_result(), Some((_, 1))) {
            return Err(LiveLinkError::Incomplete);
        }
        Ok(reply)
    }

    /// Writes `values` to `expected` after a fresh hello grants `write`.
    ///
    /// # Errors
    ///
    /// As [`Self::control`].
    pub fn write(
        &self,
        expected: &ProgramIdentity,
        values: &BTreeMap<String, Value>,
    ) -> Result<Reply, LiveLinkError> {
        self.mutate(
            Permission::Write,
            Some(expected),
            "/v1/write",
            &json!({ "program": &expected.id, "values": values }),
        )
    }

    /// Forces `values` on `expected` after a fresh hello grants `force`.
    ///
    /// # Errors
    ///
    /// As [`Self::control`].
    pub fn force(
        &self,
        expected: &ProgramIdentity,
        values: &BTreeMap<String, Value>,
    ) -> Result<Reply, LiveLinkError> {
        self.mutate(
            Permission::Force,
            Some(expected),
            "/v1/force",
            &json!({ "program": &expected.id, "values": values }),
        )
    }

    /// Releases `names` on `expected` after a fresh hello grants `force`.
    ///
    /// # Errors
    ///
    /// As [`Self::control`].
    pub fn release(
        &self,
        expected: &ProgramIdentity,
        names: &[String],
    ) -> Result<Reply, LiveLinkError> {
        self.mutate(
            Permission::Force,
            Some(expected),
            "/v1/release",
            &json!({ "program": &expected.id, "names": names }),
        )
    }

    /// Loads a module after the engineer's `confirmed` and after a fresh hello grants `load` for
    /// `expected`. The module's size and SHA-256 are checked locally first.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Unconfirmed`] without confirmation, the errors of
    /// [`ProgramUpload::validate`], and the errors of [`Self::control`].
    pub fn upload(
        &self,
        upload: &ProgramUpload,
        expected: Option<&ProgramIdentity>,
        confirmed: bool,
    ) -> Result<Reply, LiveLinkError> {
        if !confirmed {
            return Err(LiveLinkError::Unconfirmed);
        }
        upload.validate()?;
        let body = json!({
            "name": &upload.name,
            "wasm": base64::engine::general_purpose::STANDARD.encode(&upload.wasm),
            "manifest": &upload.manifest,
        });
        self.mutate(Permission::Load, expected, "/v1/program", &body)
    }

    fn mutate(
        &self,
        permission: Permission,
        expected: Option<&ProgramIdentity>,
        path: &str,
        body: &Value,
    ) -> Result<Reply, LiveLinkError> {
        let hello = self.hello()?;
        hello.authorize(permission, expected)?;
        self.http
            .request(transport::Method::Post, path, Some(&self.token), Some(body))
            .and_then(Reply::acknowledged)
    }
}

fn pair_body(wants: &[Permission]) -> Value {
    let wants: Vec<&str> = Permission::ALL
        .iter()
        .copied()
        .filter(|permission| wants.contains(permission))
        .map(Permission::as_str)
        .collect();
    json!({ "name": "truST", "wants": wants })
}

fn text(value: &Value, field: &str) -> Result<String, LiveLinkError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| LiveLinkError::Protocol(format!("OIP gives no text \"{field}\"")))
}

fn truth(value: &Value, field: &str) -> Result<bool, LiveLinkError> {
    value
        .get(field)
        .and_then(Value::as_bool)
        .ok_or_else(|| LiveLinkError::Protocol(format!("OIP gives no bool \"{field}\"")))
}

fn number(value: &Value, field: &str) -> Result<f64, LiveLinkError> {
    value
        .get(field)
        .and_then(Value::as_f64)
        .ok_or_else(|| LiveLinkError::Protocol(format!("OIP gives no number \"{field}\"")))
}

fn names(value: &Value, field: &str) -> Result<Vec<String>, LiveLinkError> {
    value
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| LiveLinkError::Protocol(format!("OIP gives no names \"{field}\"")))?
        .iter()
        .map(|name| {
            name.as_str()
                .map(str::to_owned)
                .ok_or_else(|| LiveLinkError::Protocol("a name is not text".into()))
        })
        .collect()
}

fn is_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn lower_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}
