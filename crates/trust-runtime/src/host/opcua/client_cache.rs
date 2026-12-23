#[derive(Debug, Clone, PartialEq)]
pub struct OpcUaClientSample {
    pub var: SmolStr,
    pub node_id: String,
    pub data_type: OpcUaDataType,
    pub access: OpcUaClientPointAccess,
    pub value: Option<Value>,
    pub state: OpcUaClientConnectionState,
    pub last_seen_ms: Option<u64>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OpcUaClientWorkerEvent {
    Sample {
        generation: u64,
        at_ms: u64,
        sample: OpcUaClientSample,
    },
    ConnectionStatus {
        generation: u64,
        connected: bool,
        at_ms: u64,
        detail: String,
    },
    SessionClosed {
        generation: u64,
        at_ms: u64,
        detail: String,
    },
    /// A notification of the subscription's heartbeat, the server's current time: evidence that
    /// the subscription is alive, though no point's value changed (specification 11).
    Heartbeat { generation: u64, at_ms: u64 },
}

#[derive(Clone)]
pub struct OpcUaClientEventSink {
    generation: u64,
    points: Arc<std::collections::BTreeMap<SmolStr, OpcUaClientPointConfig>>,
    pending: Arc<std::sync::Mutex<OpcUaPendingEvents>>,
}

/// The sequence orders callbacks that arrived in the same millisecond.
type TimedOpcUaEvent = ((u64, u64), OpcUaClientWorkerEvent);

#[derive(Default)]
struct OpcUaPendingEvents {
    sequence: u64,
    reports: std::collections::BTreeMap<SmolStr, TimedOpcUaEvent>,
    heartbeats: std::collections::VecDeque<TimedOpcUaEvent>,
    session: Vec<TimedOpcUaEvent>,
}

impl OpcUaClientEventSink {
    fn new(generation: u64, points: &[OpcUaClientPointConfig]) -> Self {
        let points = points
            .iter()
            .map(|point| (point.var.clone(), point.clone()))
            .collect();
        Self {
            generation,
            points: Arc::new(points),
            pending: Arc::default(),
        }
    }

    fn publish(&self, event: OpcUaClientWorkerEvent) -> bool {
        let mut pending = self.pending.lock().unwrap_or_else(|err| err.into_inner());
        pending.sequence += 1;
        let sequence = pending.sequence;
        match &event {
            OpcUaClientWorkerEvent::Sample { at_ms, sample, .. }
                if self.points.get(&sample.var).is_some_and(|point| {
                    point.node_id == sample.node_id
                        && point.data_type == sample.data_type
                        && point.access == sample.access
                }) =>
            {
                let key = (*at_ms, sequence);
                let reports = &mut pending.reports;
                if reports.get(&sample.var).is_none_or(|(last, _)| *last < key) {
                    reports.insert(sample.var.clone(), (key, event));
                }
            }
            OpcUaClientWorkerEvent::Heartbeat { at_ms, .. } => {
                // Three eligible heartbeats release every write that is still waiting for a report.
                if pending.heartbeats.len() == usize::from(HEARTBEATS_PAST_A_WRITE) {
                    pending.heartbeats.pop_front();
                }
                pending.heartbeats.push_back(((*at_ms, sequence), event));
            }
            // An invalid identity must reach the worker for validation, without taking a point's slot.
            OpcUaClientWorkerEvent::Sample { at_ms, .. }
            | OpcUaClientWorkerEvent::ConnectionStatus { at_ms, .. }
            | OpcUaClientWorkerEvent::SessionClosed { at_ms, .. } => {
                if pending.session.len() == OPCUA_SESSION_EVENT_CAPACITY {
                    return false;
                }
                pending.session.push(((*at_ms, sequence), event));
            }
        }
        true
    }

    fn drain(&self) -> Vec<TimedOpcUaEvent> {
        let mut pending = {
            let mut guard = self.pending.lock().unwrap_or_else(|err| err.into_inner());
            std::mem::take(&mut *guard)
        };
        pending.session.extend(pending.reports.into_values());
        pending.session.extend(pending.heartbeats);
        pending.session.sort_unstable_by_key(|(key, _)| *key);
        pending.session
    }

    #[must_use]
    pub fn publish_sample(&self, sample: OpcUaClientSample) -> bool {
        let at_ms = sample.last_seen_ms.unwrap_or_else(opcua_client_now_ms);
        self.publish_sample_at(sample, at_ms)
    }

    /// Arrival orders the reports even when a bad status gives no new time for the value.
    fn publish_sample_at(&self, sample: OpcUaClientSample, at_ms: u64) -> bool {
        self.publish(OpcUaClientWorkerEvent::Sample {
            generation: self.generation,
            at_ms,
            sample,
        })
    }

    #[must_use]
    pub fn publish_connection_status(
        &self,
        connected: bool,
        at_ms: u64,
        detail: impl Into<String>,
    ) -> bool {
        self.publish(OpcUaClientWorkerEvent::ConnectionStatus {
            generation: self.generation,
            connected,
            at_ms,
            detail: detail.into(),
        })
    }

    #[must_use]
    pub fn publish_session_closed(&self, at_ms: u64, detail: impl Into<String>) -> bool {
        self.publish(OpcUaClientWorkerEvent::SessionClosed {
            generation: self.generation,
            at_ms,
            detail: detail.into(),
        })
    }

    /// Publishes a notification of the subscription's heartbeat at `at_ms`.
    #[must_use]
    pub fn publish_heartbeat(&self, at_ms: u64) -> bool {
        self.publish(OpcUaClientWorkerEvent::Heartbeat {
            generation: self.generation,
            at_ms,
        })
    }
}

#[derive(Clone)]
pub struct OpcUaSharedClientCache {
    inner: std::sync::Arc<std::sync::Mutex<OpcUaClientCacheState>>,
}

#[derive(Debug, Clone)]
struct OpcUaClientCacheState {
    state: OpcUaClientConnectionState,
    detail: String,
    last_seen_ms: Option<u64>,
    values: std::collections::BTreeMap<SmolStr, Value>,
    point_statuses: std::collections::BTreeMap<(SmolStr, String), OpcUaClientPointStatus>,
    /// The server's refusal takes precedence over any write result until the next subscription.
    unmonitored: std::collections::BTreeMap<SmolStr, String>,
    /// The readable points that silence made stale, which the next notification makes live again.
    silenced: std::collections::BTreeSet<(SmolStr, String)>,
    pending_writes: std::collections::BTreeMap<SmolStr, OpcUaPendingWrite>,
    next_write_generation: u64,
    /// What the server actually reported, apart from the values confirmed by writes.
    reported: std::collections::BTreeMap<SmolStr, Value>,
    /// A failed reading still counts when a later write succeeds with an adjusted value.
    read_failures: std::collections::BTreeMap<SmolStr, (OpcUaClientConnectionState, String)>,
    /// The points whose value is one that the server took and has not reported yet.
    unreported: std::collections::BTreeMap<SmolStr, OpcUaUnreportedWrite>,
    standstill: crate::runtime::Standstill,
}

#[derive(Debug, Clone)]
struct OpcUaPendingWrite {
    generation: u64,
    value: Value,
}

/// How many heartbeats after a write show that the server never reports the written value
/// (specification 11, "Points that are read and written" item 3).
const HEARTBEATS_PAST_A_WRITE: u8 = 3;

/// A value that the server took from the client and has not reported yet.
#[derive(Debug, Clone)]
struct OpcUaUnreportedWrite {
    answered_ms: u64,
    /// From when a heartbeat tells that the server sampled the node after the write.
    sampled_ms: u64,
    /// The heartbeats since then.
    heartbeats: u8,
}

#[derive(Debug, Clone)]
pub struct OpcUaClientCacheSnapshot {
    pub state: OpcUaClientConnectionState,
    pub detail: String,
    pub last_seen_ms: Option<u64>,
    pub values: std::collections::BTreeMap<SmolStr, Value>,
    pub point_statuses: Vec<OpcUaClientPointStatus>,
    pub pending_writes: std::collections::BTreeMap<SmolStr, Value>,
}

impl OpcUaSharedClientCache {
    fn new(points: &[OpcUaClientPointConfig]) -> Self {
        let point_statuses = points
            .iter()
            .map(|point| {
                (
                    (point.var.clone(), point.node_id.clone()),
                    OpcUaClientPointStatus {
                        var: point.var.clone(),
                        node_id: point.node_id.clone(),
                        data_type: point.data_type,
                        access: point.access,
                        state: OpcUaClientConnectionState::Configured,
                        last_seen_ms: None,
                        value: None,
                        detail: "Configured; no live subscription update has completed yet."
                            .to_string(),
                    },
                )
            })
            .collect();
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(OpcUaClientCacheState {
                state: OpcUaClientConnectionState::Configured,
                detail: "Configured; persistent client worker has not connected yet.".to_string(),
                last_seen_ms: None,
                values: std::collections::BTreeMap::new(),
                point_statuses,
                unmonitored: std::collections::BTreeMap::new(),
                silenced: std::collections::BTreeSet::new(),
                pending_writes: std::collections::BTreeMap::new(),
                next_write_generation: 0,
                reported: std::collections::BTreeMap::new(),
                read_failures: std::collections::BTreeMap::new(),
                unreported: std::collections::BTreeMap::new(),
                standstill: crate::runtime::Standstill::default(),
            })),
        }
    }

    pub fn snapshot(&self) -> OpcUaClientCacheSnapshot {
        let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        OpcUaClientCacheSnapshot {
            state: guard.state,
            detail: guard.detail.clone(),
            last_seen_ms: guard.last_seen_ms,
            values: guard.values.clone(),
            point_statuses: guard
                .point_statuses
                .values()
                .cloned()
                .map(|mut status| {
                    if let Some(why) = guard.unmonitored.get(&status.var) {
                        status.state = OpcUaClientConnectionState::Faulted;
                        status.detail.clone_from(why);
                    }
                    status
                })
                .collect(),
            pending_writes: guard
                .pending_writes
                .iter()
                .map(|(var, pending)| (var.clone(), pending.value.clone()))
                .collect(),
        }
    }

    pub fn state(&self) -> OpcUaClientConnectionState {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .state
    }

    pub fn last_seen_ms(&self) -> Option<u64> {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .last_seen_ms
    }

    /// The server is connected anew, and `refused` are the points that it does not monitor.
    fn subscribed(&self, refused: std::collections::BTreeMap<SmolStr, String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.unmonitored = refused;
        guard.standstill.connected();
    }

    /// The program stopped or faulted.
    fn program_stopped(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.standstill.begins();
    }

    /// A scan gave the values of every point.
    fn program_scanned(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.standstill.ends();
    }

    fn mark_connecting(&self, now_ms: u64, detail: impl Into<String>) {
        self.mark_all_points(
            OpcUaClientConnectionState::Connecting,
            Some(now_ms),
            None,
            detail,
        );
    }

    fn mark_connected(&self, now_ms: u64, detail: impl Into<String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.state = OpcUaClientConnectionState::Connected;
        guard.detail = detail.into();
        guard.last_seen_ms = Some(now_ms);
    }

    fn mark_reconnecting(&self, now_ms: u64, detail: impl Into<String>) {
        self.mark_all_points(
            OpcUaClientConnectionState::Reconnecting,
            Some(now_ms),
            None,
            detail,
        );
    }

    /// Marks the connection stale after silence, no notification for its stale bound
    /// (specification 11). Only the readable points that were live become stale, and they are
    /// remembered, so that the next notification makes them live again; a point's fault, its
    /// server's status or a point without a first value stays as it is.
    fn mark_silent(&self, detail: impl Into<String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let detail = detail.into();
        guard.state = OpcUaClientConnectionState::Stale;
        guard.detail = detail.clone();
        let mut silenced = Vec::new();
        for (key, status) in &mut guard.point_statuses {
            if status.access.can_read() && status.state == OpcUaClientConnectionState::Connected {
                status.state = OpcUaClientConnectionState::Stale;
                status.detail = detail.clone();
                silenced.push(key.clone());
            }
        }
        guard.silenced.extend(silenced);
    }

    /// A notification of the subscription's heartbeat at `at_ms` (specification 11): the
    /// subscription is alive, so the connection is fresh, and live again after silence.
    fn apply_heartbeat(&self, at_ms: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if revive(&mut guard, Some(at_ms)) {
            guard.detail =
                "OPC UA client subscription heartbeat received after silence.".to_string();
        }
        count_heartbeat(&mut guard, at_ms);
    }

    fn mark_shutdown(&self, detail: impl Into<String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let detail = detail.into();
        guard.state = OpcUaClientConnectionState::Stale;
        guard.detail = detail.clone();
        guard.silenced.clear();
        for status in guard.point_statuses.values_mut() {
            if status.access.can_read() && status.state == OpcUaClientConnectionState::Connected {
                status.state = OpcUaClientConnectionState::Stale;
                status.detail = detail.clone();
            }
        }
    }

    fn mark_faulted(&self, now_ms: u64, detail: impl Into<String>) {
        self.mark_all_points(
            OpcUaClientConnectionState::Faulted,
            Some(now_ms),
            None,
            detail,
        );
    }

    fn mark_all_points(
        &self,
        state: OpcUaClientConnectionState,
        transition_ms: Option<u64>,
        value: Option<Value>,
        detail: impl Into<String>,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let detail = detail.into();
        guard.state = state;
        guard.detail = detail.clone();
        guard.silenced.clear();
        // The next session reports every point's value anew.
        guard.unreported.clear();
        guard.reported.clear();
        guard.read_failures.clear();
        if state == OpcUaClientConnectionState::Connected {
            guard.last_seen_ms = transition_ms.or(guard.last_seen_ms);
        }
        for status in guard.point_statuses.values_mut() {
            status.state = state;
            status.last_seen_ms = if state == OpcUaClientConnectionState::Connected {
                transition_ms.or(status.last_seen_ms)
            } else {
                status.last_seen_ms
            };
            if value.is_some() {
                status.value = value.clone();
            }
            status.detail = detail.clone();
        }
    }

    fn apply_sample(&self, mut sample: OpcUaClientSample, at_ms: u64) -> Result<(), String> {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let key = (sample.var.clone(), sample.node_id.clone());
        let Some(configured) = guard.point_statuses.get(&key) else {
            return Err(format!(
                "OPC UA subscription sample identity is not configured: var='{}', node='{}'",
                sample.var, sample.node_id
            ));
        };
        if configured.data_type != sample.data_type || configured.access != sample.access {
            return Err(format!(
                "OPC UA subscription sample identity disagrees with configured point '{}': node='{}', type='{}', access={:?}",
                sample.var,
                sample.node_id,
                sample.data_type.as_config_value(),
                sample.access
            ));
        }
        if guard.unmonitored.contains_key(&sample.var) {
            return Ok(());
        }
        // A live sample proves the subscription alive; a sample that is not live changes only its
        // point, which the connection reports among its degraded points (specification 23).
        if sample.state == OpcUaClientConnectionState::Connected {
            revive(&mut guard, sample.last_seen_ms);
            guard.detail = "OPC UA client subscription update received.".to_string();
            if let Some(value) = sample.value.take() {
                if sample.access.can_write() {
                    guard.read_failures.remove(&sample.var);
                    guard.reported.insert(sample.var.clone(), value.clone());
                    // A report already in flight can supply the fallback but cannot confirm a write.
                    if guard
                        .unreported
                        .get(&sample.var)
                        .is_some_and(|write| at_ms <= write.answered_ms)
                    {
                        return Ok(());
                    }
                }
                sample.value = take_report(&mut guard, &sample.var, value);
            }
        } else if sample.access.can_write() {
            guard
                .read_failures
                .insert(sample.var.clone(), (sample.state, sample.detail.clone()));
        }
        guard.silenced.remove(&key);
        let status = guard
            .point_statuses
            .get_mut(&key)
            .expect("configured OPC UA point status disappeared while cache was locked");
        status.state = sample.state;
        status.last_seen_ms = sample.last_seen_ms.max(status.last_seen_ms);
        if sample.value.is_some() {
            status.value = sample.value;
        }
        status.detail = sample.detail;
        Ok(())
    }

    fn set_point_status(
        &self,
        point: &OpcUaClientPointConfig,
        state: OpcUaClientConnectionState,
        last_seen_ms: Option<u64>,
        value: Option<Value>,
        detail: impl Into<String>,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let detail = detail.into();
        let status = point_status_mut(&mut guard, point, state);
        status.state = state;
        status.last_seen_ms = last_seen_ms.or(status.last_seen_ms);
        if value.is_some() {
            status.value = value;
        }
        status.detail = detail;
    }

    /// Faults the point with the reason `why` for `sample`, which its global did not take. A value
    /// that the server gave meanwhile keeps its point live: a node that only reports changes might
    /// never give it again.
    fn refuse_sample(
        &self,
        point: &OpcUaClientPointConfig,
        sample: Option<&Value>,
        now_ms: u64,
        why: String,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.values.get(point.var.as_str()) != sample {
            return;
        }
        if point.access.can_write() {
            guard.read_failures.insert(
                point.var.clone(),
                (OpcUaClientConnectionState::Faulted, why.clone()),
            );
        }
        let status = point_status_mut(&mut guard, point, OpcUaClientConnectionState::Faulted);
        status.state = OpcUaClientConnectionState::Faulted;
        status.last_seen_ms = Some(now_ms);
        status.detail = why;
    }

    /// The writes that go out now.
    fn pending_write_batch(&self) -> std::collections::BTreeMap<SmolStr, OpcUaPendingWrite> {
        let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.standstill.keeps_back() {
            return std::collections::BTreeMap::new();
        }
        guard.pending_writes.clone()
    }

    fn queue_write(
        &self,
        point: &OpcUaClientPointConfig,
        value: Value,
    ) -> Result<u64, OpcUaClientBridgeError> {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let generation = next_write_generation(&mut guard)?;
        guard
            .pending_writes
            .insert(point.var.clone(), OpcUaPendingWrite { generation, value });
        Ok(generation)
    }

    fn reject_output(
        &self,
        point: &OpcUaClientPointConfig,
        now_ms: u64,
        detail: impl Into<String>,
    ) -> Result<(), OpcUaClientBridgeError> {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let _ = next_write_generation(&mut guard)?;
        guard.pending_writes.remove(point.var.as_str());
        let status = point_status_mut(&mut guard, point, OpcUaClientConnectionState::Faulted);
        status.state = OpcUaClientConnectionState::Faulted;
        status.last_seen_ms = Some(now_ms).or(status.last_seen_ms);
        status.detail = detail.into();
        Ok(())
    }

    /// Dropping the command also drops its generation, so a late answer cannot confirm it.
    fn drop_write(&self, var: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.pending_writes.remove(var);
    }

    /// The server took the write `generation` of `point`: its value is the point's until the server
    /// reports a later one, whose sample a heartbeat from `sampled_ms` on tells of.
    fn accept_write(
        &self,
        point: &OpcUaClientPointConfig,
        generation: u64,
        now_ms: u64,
        sampled_ms: u64,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let Some(value) = take_pending_write(&mut guard, point, generation) else {
            return;
        };
        if let Some(written) = value_as_sampled(point, &value) {
            guard.values.insert(point.var.clone(), written);
            let write = OpcUaUnreportedWrite {
                answered_ms: now_ms,
                sampled_ms,
                heartbeats: 0,
            };
            guard.unreported.insert(point.var.clone(), write);
        }
        let live = OpcUaClientConnectionState::Connected;
        let status = point_status_mut(&mut guard, point, live);
        status.state = live;
        status.last_seen_ms = Some(now_ms);
        status.value = Some(value);
        status.detail = "Live OPC UA client value written through persistent session.".to_string();
    }

    /// The server accepted a different value. Its reports count immediately, even after an
    /// earlier write whose exact value it had confirmed.
    fn adjusted_write(&self, point: &OpcUaClientPointConfig, generation: u64, detail: String) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if take_pending_write(&mut guard, point, generation).is_none() {
            return;
        }
        guard.unreported.remove(&point.var);
        let reported = guard.reported.get(&point.var).cloned();
        if let Some(value) = &reported {
            guard.values.insert(point.var.clone(), value.clone());
        } else {
            guard.values.remove(&point.var);
        }
        let (state, detail) = if let Some((state, why)) = guard.read_failures.get(&point.var) {
            (*state, format!("{detail}. {why}"))
        } else if reported.is_none() {
            (OpcUaClientConnectionState::Connecting, detail)
        } else if guard.state == OpcUaClientConnectionState::Stale {
            guard
                .silenced
                .insert((point.var.clone(), point.node_id.clone()));
            (OpcUaClientConnectionState::Stale, detail)
        } else {
            (OpcUaClientConnectionState::Connected, detail)
        };
        let status = point_status_mut(&mut guard, point, state);
        status.state = state;
        status.value = reported;
        status.detail = detail;
    }

    /// The server refused the write `generation` of `point`, for the reason `why`.
    fn refuse_write(
        &self,
        point: &OpcUaClientPointConfig,
        generation: u64,
        now_ms: u64,
        why: &OpcUaClientBridgeError,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if take_pending_write(&mut guard, point, generation).is_none() {
            return;
        }
        let status = point_status_mut(&mut guard, point, OpcUaClientConnectionState::Faulted);
        status.state = OpcUaClientConnectionState::Faulted;
        status.last_seen_ms = Some(now_ms);
        status.detail = format!("OPC UA client write rejected: {why}");
    }
}

/// The value of the point's write `generation`, which waits no more; none when a later one replaced
/// it or it was dropped.
fn take_pending_write(
    state: &mut OpcUaClientCacheState,
    point: &OpcUaClientPointConfig,
    generation: u64,
) -> Option<Value> {
    let pending = state.pending_writes.get(point.var.as_str())?;
    if pending.generation != generation {
        return None;
    }
    let pending = state.pending_writes.remove(point.var.as_str())?;
    if state.unmonitored.contains_key(&point.var) {
        return None;
    }
    Some(pending.value)
}

/// `value`, which a program wrote to the node of `point`, as a sample of the node gives it.
fn value_as_sampled(point: &OpcUaClientPointConfig, value: &Value) -> Option<Value> {
    let written = map_point_value(point.data_type, value)?;
    value_from_opcua_variant(point.data_type, written.value).ok()
}

/// Takes `value`, which the server reports for the point `var`, and gives it back as the point's; none
/// for one that may be older than a value that the server took and has not reported yet.
fn take_report(state: &mut OpcUaClientCacheState, var: &SmolStr, value: Value) -> Option<Value> {
    let written = state.values.get(var) == Some(&value);
    if !written && state.unreported.contains_key(var) {
        return None;
    }
    state.unreported.remove(var);
    state.values.insert(var.clone(), value.clone());
    Some(value)
}

/// Counts the heartbeat at `at_ms` for the written values that the server has not reported yet. After
/// enough of them it never will: what it reported last, if anything, is the point's value again.
fn count_heartbeat(state: &mut OpcUaClientCacheState, at_ms: u64) {
    for status in state.point_statuses.values_mut() {
        let Some(write) = state.unreported.get_mut(&status.var) else {
            continue;
        };
        if at_ms <= write.answered_ms || at_ms < write.sampled_ms {
            continue;
        }
        write.heartbeats = write.heartbeats.saturating_add(1);
        if write.heartbeats < HEARTBEATS_PAST_A_WRITE {
            continue;
        }
        if let Some(reported) = state.reported.get(&status.var) {
            state.values.insert(status.var.clone(), reported.clone());
            status.value = Some(reported.clone());
        }
        state.unreported.remove(&status.var);
    }
}

/// A live notification at `at_ms`, a point's sample or the heartbeat, proves the subscription alive
/// (specification 11): the connection is fresh and connected, and the points that silence made
/// stale are live again with their last values. Whether the connection was stale.
fn revive(state: &mut OpcUaClientCacheState, at_ms: Option<u64>) -> bool {
    if let Some(at_ms) = at_ms {
        state.last_seen_ms = Some(state.last_seen_ms.map_or(at_ms, |seen| seen.max(at_ms)));
    }
    let was_stale = state.state == OpcUaClientConnectionState::Stale;
    state.state = OpcUaClientConnectionState::Connected;
    for key in std::mem::take(&mut state.silenced) {
        if let Some(status) = state.point_statuses.get_mut(&key)
            && status.state == OpcUaClientConnectionState::Stale
        {
            status.state = OpcUaClientConnectionState::Connected;
            status.detail =
                "The subscription's notifications resumed; the last value is live.".to_string();
        }
    }
    was_stale
}

fn next_write_generation(state: &mut OpcUaClientCacheState) -> Result<u64, OpcUaClientBridgeError> {
    state.next_write_generation = state.next_write_generation.checked_add(1).ok_or_else(|| {
        OpcUaClientBridgeError::validation("OPC UA pending-write generation exhausted")
    })?;
    Ok(state.next_write_generation)
}

fn point_status_mut<'a>(
    state: &'a mut OpcUaClientCacheState,
    point: &OpcUaClientPointConfig,
    default_state: OpcUaClientConnectionState,
) -> &'a mut OpcUaClientPointStatus {
    state
        .point_statuses
        .entry((point.var.clone(), point.node_id.clone()))
        .or_insert_with(|| OpcUaClientPointStatus {
            var: point.var.clone(),
            node_id: point.node_id.clone(),
            data_type: point.data_type,
            access: point.access,
            state: default_state,
            last_seen_ms: None,
            value: None,
            detail: String::new(),
        })
}
