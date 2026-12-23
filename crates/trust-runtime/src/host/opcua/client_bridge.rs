#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcUaClientBinding {
    pub point: OpcUaClientPointConfig,
    /// The global the point reads into or writes from.
    pub target: crate::runtime::BoundGlobal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OpcUaClientBridgeErrorKind {
    Validation,
    Transport,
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
    last_queued_values: std::collections::BTreeMap<SmolStr, Value>,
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
            last_queued_values: std::collections::BTreeMap::new(),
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
            if status.state != OpcUaClientConnectionState::Connected {
                continue;
            }
            let Some(value) = snapshot.values.get(binding.point.var.as_str()).cloned() else {
                self.shared.set_point_status(
                    &binding.point,
                    OpcUaClientConnectionState::Faulted,
                    Some(now_ms),
                    None,
                    format!(
                        "OPC UA cache has connected status without a value for '{}'",
                        binding.point.var
                    ),
                );
                continue;
            };
            if let Err(error) = port.write(&binding.target, value.clone()) {
                self.shared.set_point_status(
                    &binding.point,
                    OpcUaClientConnectionState::Faulted,
                    Some(now_ms),
                    None,
                    format!(
                        "Failed to write OPC UA input '{}': {} ({})",
                        binding.point.var,
                        error,
                        error.stable_code()
                    ),
                );
                client_cycle_port::propagate_execution_error(error)?;
                continue;
            }
            if binding.point.access.can_write() {
                self.last_queued_values
                    .insert(binding.point.var.clone(), value);
            }
        }
        Ok(())
    }

    /// Goes on with `bindings`, those of the connection's points to the program of an online change
    /// (specification 11 §6.7.1).
    pub(crate) fn rebind(&mut self, bindings: Vec<OpcUaClientBinding>) {
        self.bindings = bindings;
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
            target: crate::runtime::BoundGlobal(global.name),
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

/// Whether `global` fits the point: the OPC UA type of its values is the point's, the point is
/// readable, and the global takes values.
fn validate_opcua_client_global(
    connection: &OpcUaClientConnectionConfig,
    point: &OpcUaClientPointConfig,
    global: &crate::runtime::NamedVariable,
) -> Result<(), RuntimeError> {
    let Some(data_type) = map_iec_shape(&global.shape) else {
        return Err(RuntimeError::InvalidConfig(
            format!(
                "OPC UA client connection '{}': global '{}' is {}, whose values no OPC UA point takes",
                connection.name, point.var, global.type_name
            )
            .into(),
        ));
    };
    if data_type != point.data_type {
        return Err(RuntimeError::InvalidConfig(
            format!(
                "OPC UA client connection '{}': global '{}' is {}, but point expects {}",
                connection.name,
                point.var,
                data_type.as_config_value(),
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
        let why = format!("OPC UA client connection '{}': global {why}", connection.name);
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
