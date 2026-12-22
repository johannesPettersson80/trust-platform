//! Runtime events: the scheduling and diagnostic events a runtime records, their JSON form in
//! `events.tail` and `faults`, and the bounds of the stores that keep them (specification 11,
//! event store).
//!
//! Scan events carry the scan's logical time. The control events `AuditDropped` and
//! `FeatureDisabled` carry the wall-clock time, which a device whose clock is not set yet does not
//! have (specification 34, TARGET-06); their `time_ns` is then `null`. A computer records
//! `ControlEndpointFileUnavailable` at its wall-clock time (specification 11 §6.8.0a).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use serde_json::json;
use smol_str::SmolStr;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::fault::{FaultMessage, FaultRecord, FaultSite, NO_TASK};
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::native::change::CarriedValueEvent;
use trust_runtime_core::native::fault_place::FaultPlace;
use trust_runtime_core::retain::RetainApplyEvent;
use trust_runtime_core::sockets::history::Record as SocketRecord;
use trust_runtime_core::value::{Duration, Value};

mod enip;
mod s7;

pub use enip::{members_of as enip_members, EnipEvent, EnipRecord};
use s7::s7_json;
pub use s7::{s7_members, S7Record};

/// Runtime scheduling and diagnostic events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeEvent {
    /// A queued/forced engineering value was rejected by the installed owner.
    /// Queue acceptance is not evidence that a value reached PLC storage.
    WriteRejected {
        /// Requested destination, for operator/debugger reporting.
        target: SmolStr,
        /// The checked application error; this is not a PLC execution fault.
        error: String,
        /// Cycle-boundary logical time of the attempted application.
        time: Duration,
    },
    /// Cycle start event.
    CycleStart {
        /// Cycle counter value.
        cycle: u64,
        /// Time at cycle start.
        time: Duration,
    },
    /// Cycle end event.
    CycleEnd {
        /// Cycle counter value.
        cycle: u64,
        /// Time at cycle end.
        time: Duration,
    },
    /// Task execution start.
    TaskStart {
        /// Task name.
        name: SmolStr,
        /// Task priority (0 is highest).
        priority: u32,
        /// Time at task start.
        time: Duration,
    },
    /// Task execution end.
    TaskEnd {
        /// Task name.
        name: SmolStr,
        /// Task priority (0 is highest).
        priority: u32,
        /// Time at task end.
        time: Duration,
    },
    /// Task missed one or more periodic activations.
    TaskOverrun {
        /// Task name.
        name: SmolStr,
        /// Missed activation count.
        missed: u64,
        /// Time when the overrun was detected.
        time: Duration,
    },
    /// A Rust POU of a debug image made a call over its budget that is longer than every call of
    /// it before (specification 48 RU-49; specification 11, "Rust POU budgets").
    RustBudgetExceeded {
        /// The POU's name as Structured Text declares it.
        name: SmolStr,
        /// The call's time in nanoseconds.
        call_ns: i64,
        /// The POU's budget for the image's target in nanoseconds.
        budget_ns: i64,
        /// The logical time of the scan that made the call.
        time: Duration,
    },
    /// Resource fault event.
    Fault {
        /// The fixed fault record the engine latched (specification 34 MEM-05); `faults` and
        /// `events.tail` render its text at reply time.
        fault: FaultRecord,
        /// The hosted message the error carried, when its kind has one (specification 34
        /// MEM-05). The record's code and this shared payload render today's text at reply time.
        message: Option<FaultMessage>,
        /// Time when the fault was recorded.
        time: Duration,
    },
    /// The safe state of a stop or a fault drove the outputs of `[[io.safe_state]]` (specification
    /// 11, "Safe state in the reads").
    SafeStateApplied {
        /// Each output the safe state drove, with the value it took as `io.read` shows a value
        /// (`Bool(false)`), in the order `[[io.safe_state]]` names them.
        outputs: Vec<(IoAddress, SmolStr)>,
        /// Time when the safe state was applied.
        time: Duration,
    },
    /// Safe-state application failed while handling a resource fault.
    SafeStateFailed {
        /// Original fault message.
        root: String,
        /// Safe-state failure message.
        error: String,
        /// Time when the safe-state failure was recorded.
        time: Duration,
    },
    /// A retained value no longer has a matching retained global and was dropped.
    RetainOrphanDropped {
        /// Retained variable name.
        name: SmolStr,
        /// Time when the orphan was dropped.
        time: Duration,
    },
    /// A variable of the program that an online change installed did not keep the running program's
    /// value as it was (specification 34 §11.3): it is new, its value was converted to its changed
    /// declaration or does not fit it, or it was a reference whose target is gone. `event` holds the
    /// variable's path; `events.tail` renders its text at reply time.
    OnlineChangeValue {
        /// What the change did with the variable's value.
        event: CarriedValueEvent,
        /// The program's time at the commit of the change.
        time: Duration,
    },
    /// A retained value was explicitly migrated to the current declared type.
    RetainMigrationApplied {
        /// Retained variable name.
        name: SmolStr,
        /// Migration detail.
        detail: String,
        /// Time when the migration was applied.
        time: Duration,
    },
    /// A control audit event could not be delivered to the configured audit sink.
    AuditDropped {
        /// Control request id associated with the dropped audit event.
        request_id: u64,
        /// Control request type associated with the dropped audit event.
        request_type: SmolStr,
        /// Send/write failure detail.
        error: String,
        /// Wall-clock time when the audit drop was observed; `None` while the clock is not set.
        time: Option<Duration>,
    },
    /// A request reached a surface that is disabled by feature/configuration.
    FeatureDisabled {
        /// Disabled feature name.
        feature: SmolStr,
        /// Optional request type that attempted to use the feature.
        request_type: Option<SmolStr>,
        /// Wall-clock time when the disabled feature request was observed; `None` while the
        /// clock is not set.
        time: Option<Duration>,
    },
    /// The resource started without its flight recorder, whose memory the runtime could not give
    /// (specification 11 §6.8.1, "Cycle traces"; specification 48 RU-59, "Memory").
    TraceMemory {
        /// The bytes the flight recorder needs.
        needed: usize,
        /// The bytes the runtime has free, when it knows them.
        free: Option<usize>,
        /// Logical time when the resource started.
        time: Duration,
    },
    /// The runtime could not write the fault's trace into the folder of its files, which
    /// `trace.read {"trace": "fault"}` reads all the same (specification 11 §6.8.1, "Cycle
    /// traces").
    TraceFileUnavailable {
        /// The file it could not write.
        path: String,
        /// Why it could not.
        error: String,
        /// Logical time when it could not.
        time: Duration,
    },
    /// The runtime could not write its endpoint file and runs on without it (spec 11, section
    /// 6.8.0a). Clients that need the file cannot find the runtime by its project folder.
    ControlEndpointFileUnavailable {
        /// The control endpoint that the runtime bound.
        endpoint: SmolStr,
        /// Why the endpoint file could not be written.
        error: String,
        /// Time when the failure was observed.
        time: Duration,
    },
    /// What an S7 connection's link recorded: a connection that opened or ended, a failed attempt,
    /// a point the CPU refused or a block's request that failed (specification 51 §8 item 2).
    S7 {
        /// The event and its members, boxed for the reason `Socket`'s is.
        record: Box<S7Record>,
        /// Logical time of the scan at whose start the runtime recorded it.
        time: Duration,
    },
    /// What a socket block's link recorded: a connection that opened or ended, or a failed attempt
    /// (specification 49 §8 item 2).
    Socket {
        /// The event and its members, boxed: inline, its strings and options made every event of
        /// the 1,000-event store 168 bytes instead of 96 on a 64-bit target.
        record: Box<SocketRecord>,
        /// Logical time of the scan at whose start the runtime recorded it.
        time: Duration,
    },
    /// What an EtherNet/IP link recorded: a session that opened or ended, a failure, or a cyclic
    /// point whose quality changed (specification 50 §8 item 2).
    Enip {
        /// The event and its members, boxed like a socket event's.
        record: Box<EnipRecord>,
        /// Logical time of the scan at whose start the runtime recorded it.
        time: Duration,
    },
}

impl RuntimeEvent {
    /// Whether this is one of the four events that every scan makes, its cycle's start and end
    /// and its task's start and end. The event store keeps none of them (specification 11, the
    /// event store): they would displace every other event within a few scans, and a scan's and a
    /// task's timing is in `tasks.stats` and the `status` metrics. A debug control delivers them
    /// to the callers that drain it or listen to it.
    #[must_use]
    pub const fn is_per_scan(&self) -> bool {
        matches!(
            self,
            Self::CycleStart { .. }
                | Self::CycleEnd { .. }
                | Self::TaskStart { .. }
                | Self::TaskEnd { .. }
        )
    }

    /// A fault event for `error` at logical `time`, latching its fixed record with no failure
    /// site and no task, for faults that no dispatched instruction raised (specification 34
    /// MEM-05).
    #[must_use]
    pub fn fault(error: &RuntimeError, time: Duration) -> Self {
        Self::fault_with_record(
            FaultRecord::latch(error, FaultSite::None, NO_TASK, time),
            error,
            time,
        )
    }

    /// A fault event for a record the engine already latched, with the message `error` carried
    /// (specification 34 MEM-05).
    #[must_use]
    pub fn fault_with_record(record: FaultRecord, error: &RuntimeError, time: Duration) -> Self {
        Self::Fault {
            fault: record,
            message: FaultMessage::from_error(error),
            time,
        }
    }

    /// A fault event for `error` that the program raised at `site`, at logical `time`
    /// (specification 34 MEM-05): a reply names the site while the site's generation runs
    /// (specification 11, the fault entry).
    #[must_use]
    pub fn program_fault(error: &RuntimeError, site: FaultSite, time: Duration) -> Self {
        Self::fault_with_record(FaultRecord::latch(error, site, NO_TASK, time), error, time)
    }
}

/// The computer's default event-store capacity: the newest runtime events the product event store
/// keeps for `events.tail` and `faults` when the project sets none (`runtime.events.capacity`,
/// specification 11, the event store). A device without an operating system takes its default
/// from its chip file instead.
pub const EVENT_STORE_CAPACITY: usize = 1_000;

/// The smallest event-store capacity `runtime.events.capacity` accepts (specification 11).
pub const EVENT_STORE_CAPACITY_MIN: usize = 1;

/// The largest event-store capacity `runtime.events.capacity` accepts on a computer
/// (specification 11).
pub const EVENT_STORE_CAPACITY_MAX: usize = 1_000_000;

/// Runtime events a debugger without an event listener buffers for direct draining.
pub const DEBUG_EVENT_BUFFER_CAPACITY: usize = 1_024;

/// Appends `event` to the product event store and drops the oldest events beyond `capacity`, the
/// newest events the store keeps (`runtime.events.capacity`, specification 11, the event store).
/// An event that every scan makes is not kept ([`RuntimeEvent::is_per_scan`]). The oldest events
/// are dropped where they lie: a drain from the front moves no event, where taking each one out to
/// drop it copies it (checklist P1-6).
pub fn store_event(store: &mut VecDeque<RuntimeEvent>, event: RuntimeEvent, capacity: usize) {
    if event.is_per_scan() {
        return;
    }
    store.push_back(event);
    let excess = store.len().saturating_sub(capacity);
    if excess > 0 {
        store.drain(..excess);
    }
}

/// Appends `event` to a debugger's event buffer.
///
/// At [`DEBUG_EVENT_BUFFER_CAPACITY`] the oldest buffered event is dropped and counted in
/// `dropped`, so the reader can tell that it missed events.
pub fn buffer_event(buffer: &mut VecDeque<RuntimeEvent>, dropped: &mut u64, event: RuntimeEvent) {
    while buffer.len() >= DEBUG_EVENT_BUFFER_CAPACITY {
        buffer.pop_front();
        *dropped = dropped.saturating_add(1);
    }
    buffer.push_back(event);
}

/// The event time of a wall-clock reading in Unix milliseconds, as `AuditDropped` and
/// `FeatureDisabled` carry it: `None` while the clock is not set.
#[must_use]
pub fn wall_time(utc_ms: Option<u64>) -> Option<Duration> {
    utc_ms.map(|ms| Duration::from_millis(i64::try_from(ms).unwrap_or(i64::MAX)))
}

/// Which events a read of the event store returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSelection {
    /// Every event, as `events.tail` returns them.
    All,
    /// Only `Fault` events, as `faults` returns them.
    Faults,
}

impl EventSelection {
    /// Whether `event` is one this selection returns.
    #[must_use]
    pub fn selects(self, event: &RuntimeEvent) -> bool {
        match self {
            Self::All => true,
            Self::Faults => matches!(event, RuntimeEvent::Fault { .. }),
        }
    }
}

/// The newest `limit` events of `store` that `selection` returns, newest first, without copying
/// them; events it does not return do not count toward `limit`.
pub fn newest_selected(
    store: &VecDeque<RuntimeEvent>,
    selection: EventSelection,
    limit: usize,
) -> impl Iterator<Item = &RuntimeEvent> {
    store
        .iter()
        .rev()
        .filter(move |event| selection.selects(event))
        .take(limit)
}

/// The newest `limit` events of `store`, newest first.
#[must_use]
pub fn newest_events(store: &VecDeque<RuntimeEvent>, limit: usize) -> Vec<RuntimeEvent> {
    newest_selected(store, EventSelection::All, limit)
        .cloned()
        .collect()
}

/// The newest `limit` fault events of `store`, newest first; other events do not count toward
/// `limit`.
#[must_use]
pub fn newest_faults(store: &VecDeque<RuntimeEvent>, limit: usize) -> Vec<RuntimeEvent> {
    newest_selected(store, EventSelection::Faults, limit)
        .cloned()
        .collect()
}

/// The JSON form of `event` in `events.tail` and `faults`, a fault's without its place.
#[must_use]
pub fn runtime_event_to_json(event: RuntimeEvent) -> serde_json::Value {
    runtime_event_to_json_placed(event, &|_| None)
}

/// The place of a fault that a reply and the log name (specification 11, the fault entry), as the
/// members of the fault's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPlace(Vec<(&'static str, serde_json::Value)>);

impl NamedPlace {
    /// Adds the place's members to the fault's `entry`.
    pub fn name(self, entry: &mut serde_json::Value) {
        for (member, value) in self.0 {
            entry[member] = value;
        }
    }
}

impl From<FaultPlace<'_>> for NamedPlace {
    fn from(place: FaultPlace<'_>) -> Self {
        Self(match place {
            FaultPlace::Statement { pou, file, line } => vec![
                ("pou", pou.into()),
                ("file", file.into()),
                ("line", line.into()),
            ],
            FaultPlace::Library {
                library,
                family,
                part,
                instance,
            } => {
                let mut members = vec![
                    ("library", library.into()),
                    ("family", family.into()),
                    ("part", part.name().into()),
                ];
                if let Some((block, path)) = instance {
                    members.extend([("block", block.into()), ("instance", path.into())]);
                }
                members
            }
        })
    }
}

/// The JSON form of `event`, as [`runtime_event_to_json`] gives it, with a fault's place: `place`
/// names the site of a fault that the program raised, or none when the site's generation no longer
/// runs or its image does not name the site (specification 11, the fault entry).
#[must_use]
#[allow(
    clippy::missing_panics_doc,
    reason = "the serde_json::json! conversions of these values cannot fail"
)]
#[allow(
    clippy::too_many_lines,
    reason = "one arm for each runtime event, so every event's form is read in one place"
)]
pub fn runtime_event_to_json_placed(
    event: RuntimeEvent,
    place: &dyn Fn(FaultSite) -> Option<NamedPlace>,
) -> serde_json::Value {
    match event {
        RuntimeEvent::CycleStart { cycle, time } => json!({
            "type": "cycle_start",
            "cycle": cycle,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::CycleEnd { cycle, time } => json!({
            "type": "cycle_end",
            "cycle": cycle,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::TaskStart {
            name,
            priority,
            time,
        } => json!({
            "type": "task_start",
            "name": name.as_str(),
            "priority": priority,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::TaskEnd {
            name,
            priority,
            time,
        } => json!({
            "type": "task_end",
            "name": name.as_str(),
            "priority": priority,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::TaskOverrun { name, missed, time } => json!({
            "type": "task_overrun",
            "name": name.as_str(),
            "missed": missed,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::RustBudgetExceeded {
            name,
            call_ns,
            budget_ns,
            time,
        } => json!({
            "type": "rust_budget_exceeded",
            "name": name.as_str(),
            "call_ns": call_ns,
            "budget_ns": budget_ns,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::WriteRejected {
            target,
            error,
            time,
        } => json!({
            "type": "write_rejected",
            "target": target.as_str(),
            "error": error,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::Fault {
            fault,
            message,
            time,
        } => {
            let mut entry = json!({
                "type": "fault",
                "error": fault.render(message.as_ref()),
                "time_ns": time.as_nanos(),
            });
            if fault.site != FaultSite::None
                && let Some(found) = place(fault.site)
            {
                found.name(&mut entry);
            }
            entry
        }
        RuntimeEvent::SafeStateApplied { outputs, time } => json!({
            "type": "safe_state_applied",
            "outputs": outputs
                .iter()
                .map(|(address, value)| json!({
                    "address": format!("{address}"),
                    "value": value.as_str(),
                }))
                .collect::<Vec<_>>(),
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::SafeStateFailed { root, error, time } => json!({
            "type": "safe_state_failed",
            "root": root,
            "error": error,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::RetainOrphanDropped { name, time } => json!({
            "type": "retain_orphan_dropped",
            "name": name.as_str(),
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::RetainMigrationApplied { name, detail, time } => json!({
            "type": "retain_migration_applied",
            "name": name.as_str(),
            "detail": detail,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::OnlineChangeValue { event, time } => online_change_value_json(&event, time),
        RuntimeEvent::AuditDropped {
            request_id,
            request_type,
            error,
            time,
        } => json!({
            "type": "audit_dropped",
            "request_id": request_id,
            "request_type": request_type.as_str(),
            "error": error,
            "time_ns": time.map(Duration::as_nanos),
        }),
        RuntimeEvent::FeatureDisabled {
            feature,
            request_type,
            time,
        } => json!({
            "type": "feature_disabled",
            "feature": feature.as_str(),
            "request_type": request_type.as_deref(),
            "time_ns": time.map(Duration::as_nanos),
        }),
        RuntimeEvent::TraceFileUnavailable { path, error, time } => json!({
            "type": "runtime_trace_file_unavailable",
            "path": path,
            "error": error,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::TraceMemory { needed, free, time } => json!({
            "type": "runtime_trace_memory",
            "needed": needed,
            "free": free,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::ControlEndpointFileUnavailable {
            endpoint,
            error,
            time,
        } => json!({
            "type": "control_endpoint_file_unavailable",
            "endpoint": endpoint.as_str(),
            "error": error,
            "time_ns": time.as_nanos(),
        }),
        RuntimeEvent::S7 { record, time } => s7_json(&record, time),
        RuntimeEvent::Socket { record, time } => socket_json(&record, time),
        RuntimeEvent::Enip { record, time } => enip::json(&record, time),
    }
}

/// The JSON form of a `socket` event: its type, the members that apply to its kind, and its time
/// (specification 49 §8 item 2).
fn socket_json(record: &SocketRecord, time: Duration) -> serde_json::Value {
    let mut members = serde_json::Map::new();
    members.insert(String::from("type"), json!("socket"));
    members.extend(socket_members(record));
    members.insert(String::from("time_ns"), json!(time.as_nanos()));
    serde_json::Value::Object(members)
}

/// The members of a socket link's event that apply to its kind, and no others, which the event
/// store and the link's traffic give alike (specification 49 §8 items 2 and 3).
#[must_use]
pub fn socket_members(record: &SocketRecord) -> serde_json::Map<String, serde_json::Value> {
    let mut members = serde_json::Map::new();
    let mut put = |name: &str, value: serde_json::Value| {
        members.insert(String::from(name), value);
    };
    put("link", json!(record.link));
    put("event", json!(record.kind.name()));
    if let Some(local) = record.local {
        put("local", json!(format!("{local}")));
    }
    put("peer", json!(record.peer));
    if let Some(address) = record.address {
        put("address", json!(format!("{address}")));
    }
    if let Some(error) = record.error {
        put("error", json!(error.name()));
    }
    if let Some(text) = &record.text {
        put("text", json!(text));
    }
    if let Some(attempts) = record.attempts {
        put("attempts", json!(attempts));
    }
    if let Some(down_ms) = record.down_ms {
        put("down_ms", json!(down_ms));
    }
    if let Some(open_ms) = record.open_ms {
        put("open_ms", json!(open_ms));
    }
    if let Some(carried) = record.carried {
        put("bytes_in", json!(carried.bytes_in));
        put("bytes_out", json!(carried.bytes_out));
    }
    if let Some(repeats) = record.repeats {
        put("repeats", json!(repeats));
    }
    members
}

/// The JSON form of an `online_change_value` event: the variable's path as `name`, null for the
/// count of the events beyond the bound, and what the change did as `detail` (specification 11
/// §6.7.1).
fn online_change_value_json(event: &CarriedValueEvent, time: Duration) -> serde_json::Value {
    let (name, detail) = carried_value_text(event);
    json!({
        "type": "online_change_value",
        "name": name,
        "detail": detail,
        "time_ns": time.as_nanos(),
    })
}

/// The variable's path and the text of what an online change did with its value (specification 34
/// §11.3). The count of the events beyond the bound has no variable.
#[must_use]
pub fn carried_value_text(event: &CarriedValueEvent) -> (Option<&str>, String) {
    match event {
        CarriedValueEvent::New { name } => (
            Some(name.as_str()),
            String::from("new variable: declared initial value"),
        ),
        CarriedValueEvent::Converted { name } => (
            Some(name.as_str()),
            String::from("declaration changed: the running value converted to it"),
        ),
        CarriedValueEvent::NotKept { name } => (
            Some(name.as_str()),
            String::from(
                "declaration changed: the running value does not fit, declared initial value",
            ),
        ),
        CarriedValueEvent::Cleared { name } => (
            Some(name.as_str()),
            String::from("its target is gone or has another type: NULL"),
        ),
        CarriedValueEvent::More { count } => (
            None,
            format!("{count} more variables did not keep their running values"),
        ),
    }
}

/// The runtime event of a retained value that a restart or a checkpoint dropped or migrated,
/// at logical time `time`.
#[must_use]
pub fn retain_apply_event(event: RetainApplyEvent, time: Duration) -> RuntimeEvent {
    match event {
        RetainApplyEvent::Orphan { name } => RuntimeEvent::RetainOrphanDropped { name, time },
        RetainApplyEvent::Migrated {
            name,
            before,
            after,
        } => RuntimeEvent::RetainMigrationApplied {
            name,
            detail: retain_migration_detail(&before, &after),
            time,
        },
    }
}

/// What a retained-value migration changed: the dropped and added fields of a structure, or the
/// value kinds before and after.
fn retain_migration_detail(before: &Value, after: &Value) -> String {
    if let (Value::Struct(before), Value::Struct(after)) = (before, after) {
        let mut changes = Vec::new();
        for name in before.fields().keys() {
            if !after
                .fields()
                .keys()
                .any(|after_name| after_name.eq_ignore_ascii_case(name.as_str()))
            {
                changes.push(format!("dropped field {name}"));
            }
        }
        for name in after.fields().keys() {
            if !before
                .fields()
                .keys()
                .any(|before_name| before_name.eq_ignore_ascii_case(name.as_str()))
            {
                changes.push(format!("added field {name}"));
            }
        }
        if !changes.is_empty() {
            return changes.join(", ");
        }
    }
    format!(
        "migrated retained value from {} to {}",
        retain_value_kind(before),
        retain_value_kind(after)
    )
}

fn retain_value_kind(value: &Value) -> &'static str {
    match value {
        Value::Bool(_) => "BOOL",
        Value::SInt(_) => "SINT",
        Value::Int(_) => "INT",
        Value::DInt(_) => "DINT",
        Value::LInt(_) => "LINT",
        Value::USInt(_) => "USINT",
        Value::UInt(_) => "UINT",
        Value::UDInt(_) => "UDINT",
        Value::ULInt(_) => "ULINT",
        Value::Real(_) => "REAL",
        Value::LReal(_) => "LREAL",
        Value::Byte(_) => "BYTE",
        Value::Word(_) => "WORD",
        Value::DWord(_) => "DWORD",
        Value::LWord(_) => "LWORD",
        Value::Time(_) => "TIME",
        Value::LTime(_) => "LTIME",
        Value::Date(_) => "DATE",
        Value::LDate(_) => "LDATE",
        Value::Tod(_) => "TOD",
        Value::LTod(_) => "LTOD",
        Value::Dt(_) => "DT",
        Value::Ldt(_) => "LDT",
        Value::String(_) => "STRING",
        Value::WString(_) => "WSTRING",
        Value::Char(_) => "CHAR",
        Value::WChar(_) => "WCHAR",
        Value::Array(_) => "ARRAY",
        Value::Struct(_) => "STRUCT",
        Value::Enum(_) => "ENUM",
        Value::Reference(_) => "REFERENCE",
        Value::Instance(_) => "INSTANCE",
        Value::Null => "NULL",
    }
}

#[cfg(test)]
mod contract_tests;

#[cfg(test)]
mod socket_tests;

#[cfg(test)]
mod enip_tests;
