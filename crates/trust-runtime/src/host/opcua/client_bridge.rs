#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcUaClientBinding {
    pub point: OpcUaClientPointConfig,
    /// The global the point reads into or writes from.
    pub target: crate::runtime::BoundGlobal,
    /// The shape of the global's declared type, whose value a sample becomes.
    pub shape: trust_runtime_core::native::memory::TypeShape,
    /// The names and numbers of the global's enumeration.
    pub enumeration: Option<trust_runtime_core::io_image::IoEnumBinding>,
}

impl OpcUaClientBinding {
    /// What the global takes of `sample`, the last value that the server gave.
    ///
    /// # Errors
    ///
    /// The reason, for a value that the global's type does not have, and for none.
    fn program_value(&self, sample: Option<&Value>) -> Result<Value, String> {
        let var = &self.point.var;
        let value = sample.cloned().ok_or_else(|| {
            format!("OPC UA cache has connected status without a value for '{var}'")
        })?;
        client_samples::declared_value(value, &self.shape, self.enumeration.as_ref())
            .map_err(|why| format!("OPC UA input '{var}': {why}"))
    }

    /// What the node gets of `value`, which the global holds: an enumeration's value as its name, so
    /// that another name of the same number is another value.
    ///
    /// # Errors
    ///
    /// Why the node gets nothing: for a value that is not finite, and for one that no OPC UA value
    /// stands for.
    fn node_value(&self, value: &Value) -> Result<OpcUaValue, String> {
        let point = &self.point;
        let refused = |why: String| format!("OPC UA output '{}' {why}", point.var);
        if !opcua_output_is_finite(point, value) {
            let data_type = point.data_type.as_config_value();
            return Err(refused(format!("rejected non-finite {data_type} value")));
        }
        map_point_value(point.data_type, value)
            .ok_or_else(|| refused(format!("has no OPC UA value for {value:?}")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OpcUaClientBridgeErrorKind {
    Validation,
    Transport,
    Adjusted,
    Execution(RuntimeError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcUaClientBridgeError {
    message: String,
    kind: OpcUaClientBridgeErrorKind,
}

impl OpcUaClientBridgeError {
    fn execution(error: RuntimeError) -> Self {
        Self {
            message: error.to_string(),
            kind: OpcUaClientBridgeErrorKind::Execution(error),
        }
    }

    pub(crate) fn execution_cause(&self) -> Option<&RuntimeError> {
        match &self.kind {
            OpcUaClientBridgeErrorKind::Execution(error) => Some(error),
            _ => None,
        }
    }

    fn validation(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: OpcUaClientBridgeErrorKind::Validation,
        }
    }

    fn transport(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: OpcUaClientBridgeErrorKind::Transport,
        }
    }

    pub fn message(&self) -> &str {
        self.message.as_str()
    }

    fn is_transport(&self) -> bool {
        self.kind == OpcUaClientBridgeErrorKind::Transport
    }
}

impl std::fmt::Display for OpcUaClientBridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message.as_str())
    }
}

impl std::error::Error for OpcUaClientBridgeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.execution_cause()
            .map(|error| error as &dyn std::error::Error)
    }
}

#[derive(Clone)]
pub struct OpcUaClientBridge {
    bindings: Vec<OpcUaClientBinding>,
    shared: OpcUaSharedClientCache,
    seen: crate::runtime::LastSeen<OpcUaValue>,
}

impl OpcUaClientBridge {
    pub fn new(bindings: Vec<OpcUaClientBinding>) -> Result<Self, OpcUaClientBridgeError> {
        validate_opcua_client_bindings(&bindings)?;
        let points = bindings
            .iter()
            .map(|binding| binding.point.clone())
            .collect::<Vec<_>>();
        Ok(Self {
            bindings,
            shared: OpcUaSharedClientCache::new(points.as_slice()),
            seen: crate::runtime::LastSeen::new(),
        })
    }

    pub fn with_transport<T: OpcUaClientTransport>(
        connection: OpcUaClientConnectionConfig,
        transport: T,
        bindings: Vec<OpcUaClientBinding>,
    ) -> Result<(Self, OpcUaClientWorker<T>), OpcUaClientBridgeError> {
        let bridge = Self::new(bindings)?;
        let worker = OpcUaClientWorker::new(connection, transport, bridge.shared.clone());
        Ok((bridge, worker))
    }

    fn apply_inputs_with(
        &mut self,
        now_ms: u64,
        port: &mut (impl crate::runtime::GlobalPort + ?Sized),
    ) -> Result<(), OpcUaClientBridgeError> {
        let snapshot = self.shared.snapshot();
        for binding in self
            .bindings
            .iter()
            .filter(|binding| binding.point.access.can_read())
        {
            let shared = binding.point.access.can_write();
            let changed = shared
                && port.read(&binding.target).is_ok_and(|held| {
                    let held = binding.node_value(&held).ok();
                    self.seen.changed(&binding.point.var, &held)
                });
            let Some(status) = snapshot
                .point_statuses
                .iter()
                .find(|status| status.var == binding.point.var)
            else {
                self.shared.set_point_status(
                    &binding.point,
                    OpcUaClientConnectionState::Faulted,
                    Some(now_ms),
                    None,
                    format!("OPC UA cache has no status for '{}'", binding.point.var),
                );
                continue;
            };
            let var = &binding.point.var;
            let waits = snapshot.pending_writes.contains_key(var);
            if status.state != OpcUaClientConnectionState::Connected || changed || waits {
                continue;
            }
            let sample = snapshot.values.get(var.as_str());
            // The server took a value of the program's before it reported one.
            if shared && sample.is_none() {
                continue;
            }
            let mut failure = None;
            let taken = binding.program_value(sample).and_then(|value| {
                port.write(&binding.target, value).map_err(|error| {
                    let code = error.stable_code();
                    let why = format!("Failed to write OPC UA input '{var}': {error} ({code})");
                    failure = Some(error);
                    why
                })
            });
            if let Err(why) = taken {
                self.shared
                    .refuse_sample(&binding.point, sample, now_ms, why);
                failure.map_or(Ok(()), client_cycle_port::propagate_execution_error)?;
                continue;
            }
            // What the global holds now, a text cut to its length too, is no output of the program.
            if shared && let Ok(held) = port.read(&binding.target) {
                self.seen.note(var, binding.node_value(&held).ok());
            }
        }
        Ok(())
    }

    /// Goes on with `bindings`, those of the connection's points to the program of an online change
    /// (specification 11 §6.7.1). A global whose type the change replaced begins anew.
    pub(crate) fn rebind(&mut self, bindings: Vec<OpcUaClientBinding>) {
        for (before, after) in self.bindings.iter().zip(&bindings) {
            if before.shape != after.shape || before.enumeration != after.enumeration {
                self.shared.drop_write(&after.point.var);
                self.seen.forget(&after.point.var);
            }
        }
        self.bindings = bindings;
    }

    /// Drop waiting commands and note the starting values before the first scan's tool writes.
    pub(crate) fn program_started(
        &mut self,
        port: &mut (impl crate::runtime::GlobalPort + ?Sized),
    ) {
        self.seen.forget_all();
        self.note_starting_values(port);
    }

    /// The program stopped or faulted: a server that connects from now on gets nothing before the next scan.
    pub(crate) fn program_stopped(&self) {
        self.shared.program_stopped();
    }

    /// A server connects, in a test without a worker.
    #[cfg(test)]
    pub(crate) fn connects(&self) {
        self.shared.subscribed(std::collections::BTreeMap::new());
    }

    /// Whether a worker would write something now.
    #[cfg(test)]
    pub(crate) fn sends(&self) -> bool {
        !self.shared.pending_write_batch().is_empty()
    }

    /// An online change starts only the globals whose types it replaced.
    pub(crate) fn note_starting_values(
        &mut self,
        port: &mut (impl crate::runtime::GlobalPort + ?Sized),
    ) {
        for binding in &self.bindings {
            let var = &binding.point.var;
            if !binding.point.access.can_write()
                || !self.seen.begins(var, &binding.target, &binding.shape, port)
            {
                continue;
            }
            self.shared.drop_write(var);
            let held = port.read(&binding.target).ok();
            self.seen
                .note(var, held.and_then(|held| binding.node_value(&held).ok()));
        }
    }

    pub fn state(&self) -> OpcUaClientConnectionState {
        self.shared.state()
    }

    pub fn snapshot(&self) -> OpcUaClientCacheSnapshot {
        self.shared.snapshot()
    }

    pub fn pending_write(&self, point_var: &str) -> Option<Value> {
        self.shared
            .snapshot()
            .pending_writes
            .get(point_var)
            .cloned()
    }
}

/// The bindings of a connection's points (specification 11's OPC UA client, specification 44
/// §13.3): each point binds the global of its name, found through the program's symbol table, whose
/// type must fit the point's.
///
/// # Errors
///
/// [`RuntimeError::InvalidConfig`] for a global the program does not declare or whose type does
/// not fit the point.
pub fn resolve_compiled_opcua_client_bindings(
    program: &crate::runtime::ProgramNames<'_>,
    connection: &OpcUaClientConnectionConfig,
) -> Result<Vec<OpcUaClientBinding>, RuntimeError> {
    let mut bindings = Vec::with_capacity(connection.points.len());
    for point in &connection.points {
        let global = program
            .global(opcua_client_global_storage_name(point.var.as_str()))
            .ok_or_else(|| {
                RuntimeError::InvalidConfig(
                    format!(
                        "OPC UA client connection '{}': global '{}' does not exist",
                        connection.name, point.var
                    )
                    .into(),
                )
            })?;
        validate_opcua_client_global(connection, point, &global)?;
        bindings.push(OpcUaClientBinding {
            point: point.clone(),
            enumeration: program.enumeration(global.symbol),
            target: crate::runtime::BoundGlobal(global.name),
            shape: global.shape,
        });
    }
    Ok(bindings)
}

fn validate_opcua_client_bindings(
    bindings: &[OpcUaClientBinding],
) -> Result<(), OpcUaClientBridgeError> {
    let mut seen = std::collections::BTreeSet::new();
    for binding in bindings {
        if !seen.insert(binding.point.var.clone()) {
            return Err(OpcUaClientBridgeError::validation(format!(
                "OPC UA point '{}' is bound more than once",
                binding.point.var
            )));
        }
        if binding.point.access == OpcUaClientPointAccess::Write {
            return Err(OpcUaClientBridgeError::validation(format!(
                "OPC UA point '{}' must be readable before runtime can report live status",
                binding.point.var
            )));
        }
    }
    Ok(())
}

/// Whether `global` fits the point: its type is one that the point's type binds, the point is
/// readable, and the global takes values.
fn validate_opcua_client_global(
    connection: &OpcUaClientConnectionConfig,
    point: &OpcUaClientPointConfig,
    global: &crate::runtime::NamedVariable,
) -> Result<(), RuntimeError> {
    if map_iec_shape(&global.shape).is_none() {
        return Err(RuntimeError::InvalidConfig(
            format!(
                "OPC UA client connection '{}': global '{}' is {}, whose values no OPC UA point takes",
                connection.name, point.var, global.type_name
            )
            .into(),
        ));
    }
    if !point_fits_shape(point.data_type, &global.shape) {
        return Err(RuntimeError::InvalidConfig(
            format!(
                "OPC UA client connection '{}': global '{}' is {}, but point expects {}",
                connection.name,
                point.var,
                global.type_name,
                point.data_type.as_config_value()
            )
            .into(),
        ));
    }
    if point.access == OpcUaClientPointAccess::Write {
        return Err(RuntimeError::InvalidConfig(
            format!(
                "OPC UA client connection '{}': point '{}' must be readable before runtime can report live status",
                connection.name, point.var
            )
            .into(),
        ));
    }
    global.check_filled().map_err(|why| {
        let why = format!(
            "OPC UA client connection '{}': global {why}",
            connection.name
        );
        RuntimeError::InvalidConfig(why.into())
    })
}

/// The name of the global that an OPC UA client point's `var` binds: the text without a leading
/// `global.`, which the client accepts in any case, so that the editor reads the name as the
/// client does (specification 25 §12.6).
#[must_use]
pub fn opcua_client_global_storage_name(point_var: &str) -> &str {
    point_var
        .split_once('.')
        .filter(|(prefix, name)| prefix.eq_ignore_ascii_case("global") && !name.is_empty())
        .map_or(point_var, |(_, name)| name)
}

fn opcua_output_is_finite(point: &OpcUaClientPointConfig, value: &Value) -> bool {
    match (point.data_type, value) {
        (OpcUaDataType::Float, Value::Real(value)) => value.is_finite(),
        (OpcUaDataType::Double, Value::LReal(value)) => value.is_finite(),
        _ => true,
    }
}
