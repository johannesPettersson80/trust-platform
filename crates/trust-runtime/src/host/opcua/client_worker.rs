const DEFAULT_OPCUA_WORKER_TICK_INTERVAL: std::time::Duration =
    std::time::Duration::from_millis(20);
const DEFAULT_OPCUA_RECONNECT_BACKOFF_MS: u64 = 2_000;
const OPCUA_SESSION_EVENT_CAPACITY: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpcUaClientSessionInfo {
    pub requested_timeout_ms: u64,
    pub revised_timeout_ms: Option<u64>,
    pub recovery_detail: Option<&'static str>,
}

/// How the server answered each value of a batch, in order. Only plain Good confirms the exact value.
pub type OpcUaWriteAnswers = Vec<Result<(), OpcUaClientBridgeError>>;

pub trait OpcUaClientTransport {
    fn connect(
        &mut self,
        connection: &OpcUaClientConnectionConfig,
        sink: OpcUaClientEventSink,
    ) -> Result<OpcUaClientSessionInfo, OpcUaClientBridgeError>;

    fn subscribe_read_points(
        &mut self,
        points: &[OpcUaClientPointConfig],
        sink: OpcUaClientEventSink,
    ) -> Result<(), OpcUaClientBridgeError>;

    /// The points the server refused to monitor in the new subscription, each with its reason.
    fn take_subscription_refusals(&mut self) -> std::collections::BTreeMap<SmolStr, String> {
        std::collections::BTreeMap::new()
    }

    /// Writes `values` in one batch, whose values the server judges each on its own.
    ///
    /// # Errors
    ///
    /// A failure of the whole batch: the connection's, or an answer that does not fit the batch.
    fn write_values(
        &mut self,
        values: &[(OpcUaClientPointConfig, Value)],
    ) -> Result<OpcUaWriteAnswers, OpcUaClientBridgeError>;

    /// The longest interval at which the server samples the subscribed points, as it revised it.
    fn sampling_interval_ms(&self) -> u64 {
        0
    }

    fn recover_after_disconnect(
        &mut self,
        _connection: &OpcUaClientConnectionConfig,
        _read_points: &[OpcUaClientPointConfig],
        _sink: OpcUaClientEventSink,
    ) -> Result<Option<OpcUaClientSessionInfo>, OpcUaClientBridgeError> {
        Ok(None)
    }

    fn disconnect(&mut self) -> Result<(), OpcUaClientBridgeError>;
}

pub struct OpcUaClientWorker<T> {
    connection: OpcUaClientConnectionConfig,
    read_points: Vec<OpcUaClientPointConfig>,
    write_points: Vec<OpcUaClientPointConfig>,
    shared: OpcUaSharedClientCache,
    events: OpcUaClientEventSink,
    transport: T,
    reconnect_backoff_ms: u64,
    next_reconnect_after_ms: Option<u64>,
    connected_since_ms: Option<u64>,
    next_session_generation: u64,
    active_session_generation: Option<u64>,
    active_event_ms: Option<u64>,
}

impl<T: OpcUaClientTransport> OpcUaClientWorker<T> {
    fn new(
        connection: OpcUaClientConnectionConfig,
        transport: T,
        shared: OpcUaSharedClientCache,
    ) -> Self {
        let read_points = connection
            .points
            .iter()
            .filter(|point| point.access.can_read())
            .cloned()
            .collect();
        let write_points = connection
            .points
            .iter()
            .filter(|point| point.access.can_write())
            .cloned()
            .collect();
        Self {
            connection,
            read_points,
            write_points,
            shared,
            events: OpcUaClientEventSink::new(0, &[]),
            transport,
            reconnect_backoff_ms: DEFAULT_OPCUA_RECONNECT_BACKOFF_MS,
            next_reconnect_after_ms: None,
            connected_since_ms: None,
            next_session_generation: 0,
            active_session_generation: None,
            active_event_ms: None,
        }
    }

    pub fn tick(&mut self, now_ms: u64) -> Result<(), OpcUaClientBridgeError> {
        let start = std::time::Instant::now();
        self.tick_with_clock(now_ms, || {
            now_ms.saturating_add(u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX))
        })
    }

    fn tick_with_clock(
        &mut self,
        now_ms: u64,
        clock: impl FnOnce() -> u64,
    ) -> Result<(), OpcUaClientBridgeError> {
        self.drain_events(now_ms);
        match self.shared.state() {
            OpcUaClientConnectionState::Disabled | OpcUaClientConnectionState::Faulted => {
                return Ok(());
            }
            OpcUaClientConnectionState::Configured | OpcUaClientConnectionState::Connecting => {
                self.connect(now_ms)?;
            }
            OpcUaClientConnectionState::Reconnecting => {
                if self
                    .next_reconnect_after_ms
                    .is_some_and(|retry_at| now_ms < retry_at)
                {
                    return Ok(());
                }
                self.recover_or_reconnect(now_ms)?;
            }
            OpcUaClientConnectionState::Connected | OpcUaClientConnectionState::Stale => {}
        }

        // The session is up while the connection is connected or stale: staleness judges the read
        // values, and a server whose values do not change sends no samples (specification 11).
        if matches!(
            self.shared.state(),
            OpcUaClientConnectionState::Connected | OpcUaClientConnectionState::Stale
        ) {
            self.publish_pending_writes(clock)?;
            self.mark_stale_if_due(now_ms);
        }
        Ok(())
    }

    pub fn connect(&mut self, now_ms: u64) -> Result<(), OpcUaClientBridgeError> {
        let (generation, sink) = self.next_session_candidate()?;
        // A lost server stays lost, with the reason, while the client tries it again.
        if self.shared.state() != OpcUaClientConnectionState::Reconnecting {
            self.shared.mark_connecting(
                now_ms,
                format!(
                    "OPC UA client connection '{}' is connecting.",
                    self.connection.name
                ),
            );
        }
        let result = self
            .transport
            .connect(&self.connection, sink.clone())
            .and_then(|session| {
                self.transport
                    .subscribe_read_points(self.read_points.as_slice(), sink)?;
                Ok(session)
            });
        match result {
            Ok(session) => {
                self.session_started(generation, now_ms, session);
                Ok(())
            }
            Err(error) => {
                self.active_session_generation = None;
                self.active_event_ms = None;
                self.handle_runtime_error(now_ms, &error);
                Err(error)
            }
        }
    }

    fn session_started(&mut self, generation: u64, now_ms: u64, session: OpcUaClientSessionInfo) {
        self.active_session_generation = Some(generation);
        self.active_event_ms = Some(now_ms);
        self.connected_since_ms = Some(now_ms);
        self.next_reconnect_after_ms = None;
        let refused = self.transport.take_subscription_refusals();
        let monitored = self.read_points.len().saturating_sub(refused.len());
        self.shared.subscribed(refused);
        self.shared.mark_connected(
            now_ms,
            session_detail(
                monitored,
                session.requested_timeout_ms,
                session.revised_timeout_ms,
                session.recovery_detail,
            ),
        );
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn mark_reconnecting(&mut self, now_ms: u64, detail: impl Into<String>) {
        let detail = detail.into();
        self.active_session_generation = None;
        self.active_event_ms = None;
        self.shared.mark_reconnecting(now_ms, detail.clone());
        self.next_reconnect_after_ms = Some(now_ms.saturating_add(self.reconnect_backoff_ms));
        self.connected_since_ms = None;
    }

    fn recover_or_reconnect(&mut self, now_ms: u64) -> Result<(), OpcUaClientBridgeError> {
        let (generation, sink) = self.next_session_candidate()?;
        match self.transport.recover_after_disconnect(
            &self.connection,
            self.read_points.as_slice(),
            sink,
        ) {
            Ok(Some(session)) => {
                self.session_started(generation, now_ms, session);
                Ok(())
            }
            Ok(None) => {
                let _ = self.transport.disconnect();
                self.connect(now_ms)
            }
            Err(error) => {
                if error.is_transport() {
                    let _ = self.transport.disconnect();
                    self.connect(now_ms)
                } else {
                    self.handle_runtime_error(now_ms, &error);
                    Err(error)
                }
            }
        }
    }

    fn drain_events(&mut self, now_ms: u64) {
        for (_, event) in self.events.drain() {
            match event {
                OpcUaClientWorkerEvent::Sample {
                    generation,
                    at_ms,
                    sample,
                } => {
                    if !self.event_is_current(generation, at_ms) {
                        continue;
                    }
                    if let Err(detail) = self.shared.apply_sample(sample, at_ms) {
                        self.active_session_generation = None;
                        self.active_event_ms = None;
                        self.shared.mark_faulted(now_ms, detail);
                    }
                }
                OpcUaClientWorkerEvent::ConnectionStatus {
                    generation,
                    connected,
                    at_ms,
                    detail,
                } => {
                    if !self.event_is_current(generation, at_ms) {
                        continue;
                    }
                    if connected {
                        self.connected_since_ms = Some(at_ms);
                        self.shared.mark_connected(at_ms, detail);
                    } else {
                        self.mark_reconnecting(at_ms, detail);
                    }
                }
                OpcUaClientWorkerEvent::SessionClosed {
                    generation,
                    at_ms,
                    detail,
                } => {
                    if !self.event_is_current(generation, at_ms) {
                        continue;
                    }
                    self.mark_reconnecting(at_ms, detail);
                }
                OpcUaClientWorkerEvent::Heartbeat { generation, at_ms } => {
                    if self.event_is_current(generation, at_ms) {
                        self.shared.apply_heartbeat(at_ms);
                    }
                }
            }
        }
        self.mark_stale_if_due(now_ms);
    }

    fn publish_pending_writes(
        &mut self,
        clock: impl FnOnce() -> u64,
    ) -> Result<(), OpcUaClientBridgeError> {
        let pending = self.shared.pending_write_batch();
        if pending.is_empty() {
            return Ok(());
        }
        let mut writes = Vec::new();
        for point in &self.write_points {
            if let Some(pending) = pending.get(point.var.as_str()) {
                writes.push((point.clone(), pending.value.clone(), pending.generation));
            }
        }
        if writes.is_empty() {
            return Ok(());
        }
        let transport_writes = writes
            .iter()
            .map(|(point, value, _)| (point.clone(), value.clone()))
            .collect::<Vec<_>>();
        let response = self.transport.write_values(transport_writes.as_slice());
        let now_ms = clock();
        let answers = match response {
            Ok(answers) => answers,
            Err(error) if error.is_transport() => {
                self.handle_runtime_error(now_ms, &error);
                return Err(error);
            }
            Err(error) => vec![Err(error); writes.len()],
        };
        let sampled_ms = now_ms.saturating_add(self.transport.sampling_interval_ms());
        for ((point, _, generation), answer) in writes.iter().zip(answers) {
            match answer {
                Ok(()) => self
                    .shared
                    .accept_write(point, *generation, now_ms, sampled_ms),
                Err(why) if why.kind == OpcUaClientBridgeErrorKind::Adjusted => {
                    self.shared.adjusted_write(point, *generation, why.message);
                }
                Err(why) => self.shared.refuse_write(point, *generation, now_ms, &why),
            }
        }
        Ok(())
    }

    /// Marks the connection stale when no notification, a point's sample or the heartbeat, arrived
    /// for its timeout, and for at least three publishing intervals, so that one late heartbeat is
    /// not silence (specification 11).
    fn mark_stale_if_due(&self, now_ms: u64) {
        let timeout_ms = self
            .connection
            .timeout_ms
            .max(self.connection.poll_interval_ms.saturating_mul(3));
        let reference_ms = self
            .shared
            .last_seen_ms()
            .or(self.connected_since_ms)
            .unwrap_or(now_ms);
        if now_ms.saturating_sub(reference_ms) > timeout_ms
            && self.shared.state() == OpcUaClientConnectionState::Connected
        {
            self.shared.mark_silent(format!(
                "OPC UA client connection '{}' has no notification of its subscription, a value or the heartbeat, within {} ms.",
                self.connection.name, timeout_ms
            ));
        }
    }

    fn handle_runtime_error(&mut self, now_ms: u64, error: &OpcUaClientBridgeError) {
        if error.is_transport() {
            self.mark_reconnecting(now_ms, error.to_string());
        } else {
            self.shared.mark_faulted(now_ms, error.to_string());
        }
    }

    fn next_session_candidate(
        &mut self,
    ) -> Result<(u64, OpcUaClientEventSink), OpcUaClientBridgeError> {
        self.next_session_generation =
            self.next_session_generation.checked_add(1).ok_or_else(|| {
                OpcUaClientBridgeError::validation("OPC UA client session generation exhausted")
            })?;
        let generation = self.next_session_generation;
        self.events = OpcUaClientEventSink::new(generation, &self.read_points);
        Ok((generation, self.events.clone()))
    }

    fn event_is_current(&mut self, generation: u64, at_ms: u64) -> bool {
        if self.active_session_generation != Some(generation)
            || self
                .active_event_ms
                .is_some_and(|accepted| at_ms < accepted)
        {
            return false;
        }
        self.active_event_ms = Some(
            self.active_event_ms
                .map_or(at_ms, |accepted| accepted.max(at_ms)),
        );
        true
    }
}

pub struct OpcUaClientWorkerThread {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl OpcUaClientWorkerThread {
    pub fn shutdown(mut self) -> Result<(), OpcUaClientBridgeError> {
        self.request_stop();
        self.join_worker()
    }

    fn request_stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(join) = &self.join {
            join.thread().unpark();
        }
    }

    fn join_worker(&mut self) -> Result<(), OpcUaClientBridgeError> {
        let Some(join) = self.join.take() else {
            return Ok(());
        };
        join.join()
            .map_err(|_| OpcUaClientBridgeError::validation("OPC UA client worker thread panicked"))
    }
}

impl Drop for OpcUaClientWorkerThread {
    fn drop(&mut self) {
        self.request_stop();
        let _ = self.join_worker();
    }
}

impl<T: OpcUaClientTransport + Send + 'static> OpcUaClientWorker<T> {
    pub fn spawn(
        self,
        tick_interval: std::time::Duration,
    ) -> Result<OpcUaClientWorkerThread, OpcUaClientBridgeError> {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_ref = std::sync::Arc::clone(&stop);
        let interval = if tick_interval.is_zero() {
            DEFAULT_OPCUA_WORKER_TICK_INTERVAL
        } else {
            tick_interval
        };
        let join = std::thread::Builder::new()
            .name("trust-opcua-client-worker".to_string())
            .spawn(move || {
                let mut worker = self;
                while !stop_ref.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = worker.tick_with_clock(opcua_client_now_ms(), opcua_client_now_ms);
                    std::thread::park_timeout(interval);
                }
                let _ = worker.transport.disconnect();
                worker
                    .shared
                    .mark_shutdown("OPC UA client worker stopped; readable values are not live.");
            })
            .map_err(|err| {
                OpcUaClientBridgeError::transport(format!(
                    "failed to spawn OPC UA client worker thread: {err}"
                ))
            })?;
        Ok(OpcUaClientWorkerThread {
            stop,
            join: Some(join),
        })
    }
}

/// How often the session's run loop polls, as opcua's `Session::run` polls.
#[cfg(feature = "opcua-wire")]
const OPCUA_SESSION_POLL_MS: u64 = 10;

#[cfg(feature = "opcua-wire")]
pub struct OpcUaWireClientTransport {
    /// The client's certificate store ([`opcua_client_pki_dir`]).
    pki_dir: std::path::PathBuf,
    session: Option<std::sync::Arc<::opcua::sync::RwLock<::opcua::client::prelude::Session>>>,
    /// The thread that runs the session's loop, and the sender that stops the loop.
    runner: Option<(
        tokio::sync::oneshot::Sender<::opcua::client::prelude::SessionCommand>,
        std::thread::JoinHandle<()>,
    )>,
    /// The subscription's publishing interval, the connection's `poll_interval_ms`.
    publishing_interval_ms: u64,
    /// The longest sampling interval that the server gave a point.
    sampling_interval_ms: u64,
    unmonitored: std::collections::BTreeMap<SmolStr, String>,
}

#[cfg(feature = "opcua-wire")]
impl OpcUaWireClientTransport {
    /// A transport whose sessions use the client's certificate store `pki_dir`: the store of the
    /// runtime's project, [`opcua_client_pki_dir`] (specification 11).
    #[must_use]
    pub fn new(pki_dir: std::path::PathBuf) -> Self {
        Self {
            pki_dir,
            session: None,
            runner: None,
            publishing_interval_ms: 250,
            sampling_interval_ms: 0,
            unmonitored: std::collections::BTreeMap::new(),
        }
    }
}

/// The subscription's heartbeat, the server's `Server_ServerStatus_CurrentTime` (ns=0;i=2258),
/// which every server keeps current: sampled at the publishing interval, it reports in every
/// publish, so that silence of the subscription is evidence (specification 11).
#[cfg(feature = "opcua-wire")]
fn opcua_heartbeat_node() -> ::opcua::client::prelude::NodeId {
    ::opcua::client::prelude::NodeId::new(0, 2258_u32)
}

/// A monitored item that reports the value of `node_id`, sampled every `sampling_interval`
/// milliseconds, the newest value only.
#[cfg(feature = "opcua-wire")]
fn monitored_value(
    node_id: ::opcua::client::prelude::NodeId,
    sampling_interval: f64,
    client_handle: u32,
) -> ::opcua::client::prelude::MonitoredItemCreateRequest {
    ::opcua::client::prelude::MonitoredItemCreateRequest {
        item_to_monitor: ::opcua::client::prelude::ReadValueId {
            node_id,
            attribute_id: ::opcua::client::prelude::AttributeId::Value as u32,
            index_range: ::opcua::client::prelude::UAString::null(),
            data_encoding: ::opcua::client::prelude::QualifiedName::null(),
        },
        monitoring_mode: ::opcua::client::prelude::MonitoringMode::Reporting,
        requested_parameters: ::opcua::client::prelude::MonitoringParameters {
            client_handle,
            sampling_interval,
            filter: ::opcua::client::prelude::ExtensionObject::null(),
            queue_size: 1,
            discard_oldest: true,
        },
    }
}

#[cfg(feature = "opcua-wire")]
impl OpcUaClientTransport for OpcUaWireClientTransport {
    fn connect(
        &mut self,
        connection: &OpcUaClientConnectionConfig,
        sink: OpcUaClientEventSink,
    ) -> Result<OpcUaClientSessionInfo, OpcUaClientBridgeError> {
        let _ = self.disconnect();
        self.publishing_interval_ms = connection.poll_interval_ms;
        let session = connect_opcua_client_session(
            &self.pki_dir,
            connection.endpoint_url.as_str(),
            connection.security,
            &connection.auth,
            connection.trust_server_certificate,
        )
        .map_err(|err| OpcUaClientBridgeError::transport(err.to_string()))?;
        {
            let mut session_guard = session.write();
            let status_sink = sink.clone();
            session_guard.set_connection_status_callback(
                ::opcua::client::prelude::ConnectionStatusCallback::new(move |connected| {
                    let detail = if connected {
                        "Connected."
                    } else {
                        "The connection to the server was lost."
                    };
                    let _ = status_sink.publish_connection_status(
                        connected,
                        opcua_client_now_ms(),
                        detail,
                    );
                }),
            );
            let closed_sink = sink;
            session_guard.set_session_closed_callback(
                ::opcua::client::prelude::SessionClosedCallback::new(move |status| {
                    let mut reason = String::from("The server closed the connection");
                    if !status.is_good() {
                        reason = format!("{reason}: {status}");
                    }
                    let _ = closed_sink.publish_session_closed(opcua_client_now_ms(), reason);
                }),
            );
        }
        let runner_session = session.clone();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let runner = std::thread::Builder::new()
            .name("trust-opcua-session-runner".to_string())
            .spawn(move || {
                ::opcua::client::prelude::Session::run_loop(
                    runner_session,
                    OPCUA_SESSION_POLL_MS,
                    stopped,
                );
            })
            .map_err(|err| {
                OpcUaClientBridgeError::transport(format!(
                    "failed to spawn OPC UA session runner: {err}"
                ))
            })?;
        self.session = Some(session);
        self.runner = Some((stop, runner));
        // opcua 0.12 logs the revised session timeout internally when the
        // session is created, but does not expose it through the public
        // Session API. The worker therefore records None and uses the existing
        // configured timeout for truST stale detection.
        Ok(OpcUaClientSessionInfo {
            requested_timeout_ms: connection.timeout_ms,
            revised_timeout_ms: None,
            recovery_detail: None,
        })
    }

    fn subscribe_read_points(
        &mut self,
        points: &[OpcUaClientPointConfig],
        sink: OpcUaClientEventSink,
    ) -> Result<(), OpcUaClientBridgeError> {
        self.unmonitored.clear();
        if points.is_empty() {
            return Ok(());
        }
        let session = self.session.as_ref().ok_or_else(|| {
            OpcUaClientBridgeError::transport("OPC UA client session is not connected")
        })?;
        // The library replaces handle zero. Give each point its own handle even on a shared node.
        let heartbeat = u32::try_from(points.len() + 1)
            .map_err(|_| OpcUaClientBridgeError::validation("OPC UA client handles exhausted"))?;
        let publishing_interval = self.publishing_interval_ms as f64;
        let mut items = Vec::with_capacity(points.len() + 1);
        for (point, handle) in points.iter().zip(1..heartbeat) {
            let node = parse_node_id(point.node_id.as_str())
                .map_err(|err| OpcUaClientBridgeError::validation(err.to_string()))?;
            items.push(monitored_value(node, 0.0, handle));
        }
        items.push(monitored_value(
            opcua_heartbeat_node(),
            publishing_interval,
            heartbeat,
        ));
        let callback_points = points.to_vec();
        let subscription_id = {
            let session = session.read();
            ::opcua::client::prelude::SubscriptionService::create_subscription(
                &*session,
                publishing_interval,
                10,
                30,
                0,
                0,
                true,
                ::opcua::client::prelude::DataChangeCallback::new(move |items| {
                    let at_ms = opcua_client_now_ms();
                    for item in items {
                        let handle = item.client_handle();
                        if handle == heartbeat {
                            let _ = sink.publish_heartbeat(at_ms);
                        } else if let Some(index) = handle.checked_sub(1)
                            && let Some(point) = callback_points.get(index as usize)
                        {
                            let sample = sample_from_data_value(point, item.last_value(), at_ms);
                            sink.publish_sample_at(sample, at_ms);
                        }
                    }
                }),
            )
            .map_err(|err| OpcUaClientBridgeError::transport(err.to_string()))?
        };
        let monitored = {
            let session = session.read();
            ::opcua::client::prelude::MonitoredItemService::create_monitored_items(
                &*session,
                subscription_id,
                ::opcua::client::prelude::TimestampsToReturn::Both,
                items.as_slice(),
            )
            .map_err(|err| OpcUaClientBridgeError::transport(err.to_string()))?
        };
        self.sampling_interval_ms = 0;
        for (point, item) in points.iter().zip(&monitored) {
            if item.status_code.is_good() {
                // A cast of a float to an integer keeps to the integer's range.
                let interval_ms = item.revised_sampling_interval.ceil() as u64;
                self.sampling_interval_ms = self.sampling_interval_ms.max(interval_ms);
            } else {
                let why = format!(
                    "The OPC UA server refuses to monitor node '{}': {}",
                    point.node_id, item.status_code
                );
                self.unmonitored.insert(point.var.clone(), why);
            }
        }
        Ok(())
    }

    fn take_subscription_refusals(&mut self) -> std::collections::BTreeMap<SmolStr, String> {
        std::mem::take(&mut self.unmonitored)
    }

    fn sampling_interval_ms(&self) -> u64 {
        self.sampling_interval_ms
    }

    fn write_values(
        &mut self,
        values: &[(OpcUaClientPointConfig, Value)],
    ) -> Result<OpcUaWriteAnswers, OpcUaClientBridgeError> {
        if values.is_empty() {
            return Ok(Vec::new());
        }
        let session = self.session.as_ref().ok_or_else(|| {
            OpcUaClientBridgeError::transport("OPC UA client session is not connected")
        })?;
        let write_values = values
            .iter()
            .map(|(point, value)| {
                let mapped = map_point_value(point.data_type, value).ok_or_else(|| {
                    OpcUaClientBridgeError::validation(format!(
                        "OPC UA point '{}' has unsupported value {value:?}",
                        point.var
                    ))
                })?;
                if mapped.data_type != point.data_type {
                    return Err(OpcUaClientBridgeError::validation(format!(
                        "OPC UA point '{}' expected {}, got {}",
                        point.var,
                        point.data_type.as_config_value(),
                        mapped.data_type.as_config_value()
                    )));
                }
                Ok(::opcua::client::prelude::WriteValue {
                    node_id: parse_node_id(point.node_id.as_str())
                        .map_err(|err| OpcUaClientBridgeError::validation(err.to_string()))?,
                    attribute_id: ::opcua::client::prelude::AttributeId::Value as u32,
                    index_range: ::opcua::client::prelude::UAString::null(),
                    value: ::opcua::client::prelude::DataValue {
                        value: Some(to_wire_variant(&mapped.value)),
                        status: Some(::opcua::client::prelude::StatusCode::Good),
                        source_timestamp: Some(::opcua::client::prelude::DateTime::now()),
                        ..Default::default()
                    },
                })
            })
            .collect::<Result<Vec<_>, OpcUaClientBridgeError>>()?;
        let statuses = {
            let session = session.read();
            session
                .write(write_values.as_slice())
                .map_err(|err| OpcUaClientBridgeError::transport(err.to_string()))?
        };
        opcua_write_answers(values, statuses.as_slice())
    }

    /// Stops the session's run loop first, since the loop reconnects a session that it finds
    /// disconnected, and waits for it; then disconnects the session from this thread, which holds
    /// its last reference, so that the session's drop finds it disconnected (specification 11).
    fn disconnect(&mut self) -> Result<(), OpcUaClientBridgeError> {
        let joined = match self.runner.take() {
            Some((stop, runner)) => {
                let _ = stop.send(::opcua::client::prelude::SessionCommand::Stop);
                runner.join().is_ok()
            }
            None => true,
        };
        if let Some(session) = self.session.take() {
            session.read().disconnect();
        }
        if joined {
            Ok(())
        } else {
            Err(OpcUaClientBridgeError::transport(
                "OPC UA session runner panicked",
            ))
        }
    }
}

#[cfg(feature = "opcua-wire")]
impl Drop for OpcUaWireClientTransport {
    fn drop(&mut self) {
        let _ = self.disconnect();
    }
}

#[cfg(feature = "opcua-wire")]
fn sample_from_data_value(
    point: &OpcUaClientPointConfig,
    data_value: &::opcua::client::prelude::DataValue,
    now_ms: u64,
) -> OpcUaClientSample {
    let status = data_value
        .status
        .unwrap_or(::opcua::client::prelude::StatusCode::Good);
    if !status.is_good() {
        return OpcUaClientSample {
            var: point.var.clone(),
            node_id: point.node_id.clone(),
            data_type: point.data_type,
            access: point.access,
            value: None,
            state: OpcUaClientConnectionState::Stale,
            last_seen_ms: None,
            detail: format!(
                "OPC UA node '{}' subscription returned {status}",
                point.node_id
            ),
        };
    }
    let Some(variant) = data_value.value.as_ref() else {
        return OpcUaClientSample {
            var: point.var.clone(),
            node_id: point.node_id.clone(),
            data_type: point.data_type,
            access: point.access,
            value: None,
            state: OpcUaClientConnectionState::Stale,
            last_seen_ms: None,
            detail: format!(
                "OPC UA node '{}' subscription returned no value",
                point.node_id
            ),
        };
    };
    let Some(variant) = from_wire_variant(variant) else {
        return OpcUaClientSample {
            var: point.var.clone(),
            node_id: point.node_id.clone(),
            data_type: point.data_type,
            access: point.access,
            value: None,
            state: OpcUaClientConnectionState::Faulted,
            last_seen_ms: None,
            detail: format!(
                "OPC UA node '{}' returned unsupported value {variant:?}",
                point.node_id
            ),
        };
    };
    match value_from_opcua_variant(point.data_type, variant) {
        Ok(value) => OpcUaClientSample {
            var: point.var.clone(),
            node_id: point.node_id.clone(),
            data_type: point.data_type,
            access: point.access,
            value: Some(value),
            state: OpcUaClientConnectionState::Connected,
            last_seen_ms: Some(now_ms),
            detail: "Live OPC UA client subscription value received.".to_string(),
        },
        Err(error) => OpcUaClientSample {
            var: point.var.clone(),
            node_id: point.node_id.clone(),
            data_type: point.data_type,
            access: point.access,
            value: None,
            state: OpcUaClientConnectionState::Faulted,
            last_seen_ms: None,
            detail: error.to_string(),
        },
    }
}

/// The server's answer to each of `values`, by `statuses`.
///
/// # Errors
///
/// Another number of statuses than of values, which leaves open what each is for.
#[cfg(feature = "opcua-wire")]
fn opcua_write_answers(
    values: &[(OpcUaClientPointConfig, Value)],
    statuses: &[::opcua::client::prelude::StatusCode],
) -> Result<OpcUaWriteAnswers, OpcUaClientBridgeError> {
    if statuses.len() != values.len() {
        return Err(OpcUaClientBridgeError::validation(format!(
            "OPC UA write returned {} status result(s) for {} requested write(s)",
            statuses.len(),
            values.len()
        )));
    }
    let answers = values
        .iter()
        .zip(statuses)
        .map(|((point, _), status)| opcua_write_answer(point, *status));
    Ok(answers.collect())
}

#[cfg(feature = "opcua-wire")]
fn opcua_write_answer(
    point: &OpcUaClientPointConfig,
    status: ::opcua::types::StatusCode,
) -> Result<(), OpcUaClientBridgeError> {
    if status == ::opcua::types::StatusCode::Good {
        return Ok(());
    }
    if status.is_good() {
        return Err(OpcUaClientBridgeError {
            kind: OpcUaClientBridgeErrorKind::Adjusted,
            message: format!(
                "The OPC UA server took another value for node '{}': {status}",
                point.node_id
            ),
        });
    }
    Err(OpcUaClientBridgeError::validation(format!(
        "OPC UA node '{}' write returned {status}",
        point.node_id
    )))
}

fn session_detail(
    monitored_items: usize,
    requested_timeout_ms: u64,
    revised_timeout_ms: Option<u64>,
    recovery_detail: Option<&'static str>,
) -> String {
    let mut detail = match revised_timeout_ms {
        Some(timeout) => format!(
            "OPC UA client connected; {monitored_items} monitored item(s), requested stale timeout {requested_timeout_ms} ms, revised session timeout {timeout} ms."
        ),
        None => format!(
            "OPC UA client connected; {monitored_items} monitored item(s), session keep-alive active; revised session timeout is not exposed by opcua 0.12, using configured stale timeout {requested_timeout_ms} ms."
        ),
    };
    if let Some(recovery_detail) = recovery_detail {
        detail.push(' ');
        detail.push_str(recovery_detail);
        detail.push('.');
    }
    detail
}

/// The client's clock, in milliseconds since 1970, which never goes back.
pub fn opcua_client_now_ms() -> u64 {
    crate::host_clock::steady_epoch_ms()
}
