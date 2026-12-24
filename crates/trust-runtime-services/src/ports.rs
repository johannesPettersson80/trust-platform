//! What a platform supplies to the shared control services (specification 34, ARCH-11 and §3.3).
//!
//! Each port is a narrow view of platform state or mechanism: the access credentials, the audit
//! and event sinks, the resource scheduler, the values the platform knows, the records the
//! running resource keeps and the operations that only the platform answers. The clocks are the
//! engine's platform contracts in [`trust_runtime_core::ports`]. The shared services read and act
//! through these ports and hold no platform state themselves.

use alloc::collections::VecDeque;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::deployment::DeviceDescriptor;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::fault::FaultSite;
use trust_runtime_core::ports::{MonotonicInstant, WallClock};
use trust_runtime_core::retain::checkpoint::Slot;
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::value::Value;

use crate::access::{AccessRole, AuthFailure, PairingService};
use crate::capabilities::{HeapFacts, LastReset};
use crate::chip::network::NetworkFacts;
use crate::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use crate::debug::Debugger;
use crate::device_settings::{DeviceInterfaces, DeviceSettings};
use crate::events::{NamedPlace, RuntimeEvent};
use crate::firmware::{FirmwareFacts, FirmwareImage};
use crate::identify::IdentifyState;
use crate::installation::Admitted;
use crate::live_values::io_requests::IoQueuePort;
use crate::live_values::var_requests::VariableQueuePort;
use crate::loading::deployment_hold::DeploymentHold;
use crate::loading::install::Checked;
use crate::method_call::{MethodCall, MethodCallRefusal};
use crate::metrics::RuntimeMetricsSnapshot;
use crate::project_clients::{ProjectClient, ProjectClients};
use crate::protocol::{ControlRequest, ControlResponse};
use crate::resource::commands::CommandSendError;
use crate::simulator_advance::{Advance, AdvanceRefusal, Advanced};
use crate::simulator_replay::{ReplayRefusal, ReplayReport};
use crate::status::{IoDriverStatus, StatusSettings};
use crate::trace::requests::{RecordRequest, TraceName, TraceRefusal, TraceStarted, TraceState};
use crate::transfer::{Received, StoredUpload, TransferError, TransferId, TransferSession};

/// Access rights of the control connection.
pub trait AccessPort {
    /// The role `request` acts with, decided from the platform's credentials with
    /// [`crate::access::resolve_role`].
    ///
    /// # Errors
    ///
    /// The [`AuthFailure`] that refuses the request before its role is known.
    fn request_role(
        &self,
        request: &ControlRequest,
        client: Option<&str>,
    ) -> Result<AccessRole, AuthFailure>;

    /// Whether the debug surface is enabled; its operations are refused otherwise.
    fn debug_enabled(&self) -> bool;

    /// The runtime's pairings (specification 11 §6.9.6), which `pair.start`, `pair.claim`,
    /// `pair.list` and `pair.revoke` use, or `None` on a runtime that keeps none: those requests
    /// then answer `pairing unavailable`. The default is none.
    fn pairing(&self) -> Option<&dyn PairingService> {
        None
    }

    /// Records that the service `service` sent a heartbeat that the runtime accepted, naming the
    /// period `period_ms` (specification 11 §6.8.1, "Service heartbeats"), for the fleet
    /// topology's service clients (§6.8.1a, "Service clients"). A runtime without a fleet topology
    /// keeps none: the default does nothing.
    fn note_service_heartbeat(&self, _service: &str, _period_ms: Option<u64>) {}
}

/// The audit record of one control request.
#[derive(Debug)]
pub struct AuditRecord<'a> {
    /// Request number, or 0 for a request that could not be read.
    pub request_id: u64,
    /// Operation name, or `invalid` for a request that could not be read.
    pub request_type: SmolStr,
    /// Caller's correlation id.
    pub correlation_id: Option<&'a str>,
    /// Whether the request succeeded.
    pub ok: bool,
    /// Error message of a refused or failed request.
    pub error: Option<SmolStr>,
    /// Whether the request carried a token.
    pub auth_present: bool,
    /// Transport label of the client.
    pub client: Option<&'a str>,
    /// Operation details with secrets removed.
    pub details: Option<serde_json::Value>,
}

/// Where audit records go.
pub trait AuditSink {
    /// Records `record` and returns the id of the stored record, if it has one.
    fn record_audit(&self, record: AuditRecord<'_>) -> Option<SmolStr>;
}

/// The runtime's event store. It keeps at most the store's configured
/// `runtime.events.capacity` events (1,000 by default on a computer), dropping the oldest;
/// [`store_event`](crate::events::store_event) applies that bound.
pub trait EventSink {
    /// Appends `event` as the newest event; a store that cannot be written drops it.
    fn record_event(&self, event: RuntimeEvent);
}

/// What a refusal calls the scan, once a call of its own did not return.
pub const SCAN_THREAD: SmolStr = SmolStr::new_static("resource scan thread");

/// The resource scheduler of one runtime.
pub trait ResourcePort {
    /// Current resource state.
    fn resource_state(&self) -> ResourceState;

    /// The values of `paths` that the last completed scan left, read between two scans with
    /// [`crate::variables::read_set`] on the program's memory (specification 11 §6.8.1, "Reading
    /// variables"). The default is a platform without a program to read.
    ///
    /// # Errors
    ///
    /// The [`crate::variables::ReadRefusal`] of a set that is not read.
    fn read_variables(
        &self,
        _paths: &[alloc::string::String],
    ) -> Result<crate::variables::ReadSet, crate::variables::ReadRefusal> {
        Err(crate::variables::ReadRefusal::NoCompletedScan)
    }

    /// The fault that stopped the resource, if any.
    fn last_error(&self) -> Option<RuntimeError>;

    /// Whether the supervisor found a call that did not return: the scan's, or one of library code
    /// that runs beside the scans (specification 44 NX-33).
    fn is_hung(&self) -> bool;

    /// What did not return, for the refusal of a hung resource's requests. The default is the scan,
    /// for a platform without a thread that runs library code.
    fn hung_call(&self) -> SmolStr {
        SCAN_THREAD
    }

    /// Queues a pause of the scan cycles without waiting.
    ///
    /// # Errors
    ///
    /// The [`CommandSendError`] of a command the scheduler did not take.
    fn pause_resource(&self) -> Result<(), CommandSendError>;

    /// Whether a queued pause waits for the scan, so that the resource's state does not show it yet. The
    /// default is a platform whose pause acts at once.
    fn pause_waits(&self) -> bool {
        false
    }

    /// Queues a resume of the scan cycles without waiting.
    ///
    /// # Errors
    ///
    /// The [`CommandSendError`] of a command the scheduler did not take.
    fn resume_resource(&self) -> Result<(), CommandSendError>;

    /// Whether the runtime runs in debug control mode; an unreadable mode counts as production.
    fn debug_control_mode(&self) -> bool;

    /// Whether the debugger cannot hold the scan because the program has no line table, so a
    /// debug-mode `pause` is refused before it asks the debugger to hold anything (specification
    /// 11 §6.13.3). The default is a runtime that can always debug.
    fn debugger_unavailable(&self) -> bool {
        false
    }

    /// Why the program cannot be debugged at all, when it cannot: a compiled release image has no
    /// statement hooks, so no pause holds it (specification 44 §13.2).
    fn undebuggable(&self) -> Option<&'static str> {
        None
    }

    /// Asks the debugger to hold the scan at its next statement.
    fn debugger_pause(&self);

    /// Releases a debugger hold, so the scan returns to cyclic execution.
    fn debugger_continue(&self);

    /// Updates the restart request that the scan takes at its next boundary or in the faulted
    /// wait. An unreadable request slot is left as it is.
    fn update_pending_restart(&self, update: impl FnOnce(&mut Option<RestartMode>));

    /// Whether `restart` starts a stopped resource again (specification 34, STATE-08).
    ///
    /// On every runtime the program takes the place of the process: after `shutdown` the runtime
    /// stays reachable and `restart` starts the installed program again. A platform whose
    /// `shutdown` ended the process would have no scan to take the restart, so its stopped
    /// resource would refuse it.
    fn starts_when_stopped(&self) -> bool;

    /// Why the resource has no installed program, when it has none: a device whose application
    /// region holds no program, or one that the device refused (specification 34, STATE-08).
    /// `restart` is then refused with the reason. A runtime with a program has none, the
    /// default.
    fn missing_program(&self) -> Option<&str> {
        None
    }

    /// Runs one stepped scan of the stopped resource's program (`cycle.step`, specification 11
    /// §6.8.1): the restart the request asks for, its inputs, one cycle of the scheduler at its time
    /// without the drivers, and its watches. A platform without stepped scans refuses it, the
    /// default.
    ///
    /// # Errors
    ///
    /// The [`StepRefusal`] of a step that ran no scan or whose values cannot be read.
    fn step_cycle(&self, _request: &StepRequest) -> Result<StepOutcome, StepRefusal> {
        Err(StepRefusal::Unsupported)
    }

    /// Runs a simulator's cycles (`simulator.advance`, specification 11 §6.8.1, "Simulator for
    /// machine tests"): each next cycle of the resource at its time, which the test allows, while
    /// the resource runs; `faulted` ends the advance after a cycle when it holds. A runtime on the
    /// wall clock refuses it, the default, as every runtime but a simulator does.
    ///
    /// # Errors
    ///
    /// [`AdvanceRefusal::ClockNotManual`] on the wall clock, and [`AdvanceRefusal::Unavailable`]
    /// when the scan thread ended, hangs, or does not finish a cycle.
    fn advance_simulator(
        &self,
        _advance: Advance,
        _faulted: &dyn Fn() -> bool,
    ) -> Result<Advanced, AdvanceRefusal> {
        Err(AdvanceRefusal::ClockNotManual)
    }
    /// Replays the cycle trace `trace` in a simulator before its first cycle (`simulator.replay`,
    /// specification 11 §6.8.1, "Replaying a trace"; specification 48 RU-60) and reports what it
    /// found. A runtime on the wall clock refuses it, the default, as every runtime but a simulator
    /// does.
    ///
    /// # Errors
    ///
    /// The [`ReplayRefusal`] that names why no replay runs.
    fn replay_trace(&self, _trace: Vec<u8>) -> Result<ReplayReport, ReplayRefusal> {
        Err(ReplayRefusal::ClockNotManual)
    }
    /// Makes a tool's method call between scans (`method.call`, specification 11 §6.8.1; the call
    /// of specification 44 §13.3): the method of the instance through the interface, with the
    /// inputs, within [`crate::method_call::ALLOWANCE`]. Both platforms answer it; the default is
    /// the refusal of a host that runs no program, as a test's host.
    ///
    /// # Errors
    ///
    /// [`MethodCallRefusal::Refused`] with the kernel's reason, the program unchanged, and
    /// [`MethodCallRefusal::Faulted`] for a fault of the method.
    fn call_method(&self, _call: &MethodCall) -> Result<Value, MethodCallRefusal> {
        Err(MethodCallRefusal::Refused(
            "this runtime runs no program to call".to_string(),
        ))
    }
    /// Starts a recording of a cycle trace at the resource's next cycle (`trace.record`,
    /// specification 11 §6.8.1, "Cycle traces"; specification 48 RU-59), its memory reserved
    /// first. The default refuses: a runtime records traces when it implements this.
    ///
    /// # Errors
    ///
    /// The [`TraceRefusal`] that names why no recording starts.
    fn trace_record(&self, _request: &RecordRequest) -> Result<TraceStarted, TraceRefusal> {
        Err(TraceRefusal::Unavailable(
            "this runtime records no cycle trace".to_string(),
        ))
    }
    /// The state of the trace `name` (`trace.read`).
    fn trace_state(&self, _name: TraceName) -> TraceState {
        TraceState::Unknown
    }
    /// Copies the bytes of the ended trace `name`'s file from `offset` into `out`, as many as `out`
    /// holds, and gives how many it copied; `None` for a trace it does not hold or that has not
    /// ended (`trace.read`).
    fn trace_part(&self, _name: TraceName, _offset: usize, _out: &mut [u8]) -> Option<usize> {
        None
    }
    /// Ends the recording `trace` at once and gives its state (`trace.stop`).
    fn trace_stop(&self, _trace: u64) -> TraceState {
        TraceState::Unknown
    }
    /// The part of the traffic of the TCP or UDP block whose link is `link` that follows piece
    /// `after`, or that starts with its oldest piece without it; `None` when no such block of the
    /// program has that link (`comm.traffic`, specification 49 §8 item 3).
    fn traffic_part(
        &self,
        _link: &str,
        _after: Option<u64>,
    ) -> Option<trust_runtime_core::sockets::traffic::Part> {
        None
    }
    /// The traffic of the TCP or UDP block whose link is `link`, every piece it keeps now, oldest
    /// first; `None` when no such block of the program has that link (`comm.traffic` with
    /// `"format": "pcapng"`, specification 49 §8 item 3).
    fn traffic_pieces(
        &self,
        _link: &str,
    ) -> Option<Vec<trust_runtime_core::sockets::traffic::Piece>> {
        None
    }
    /// The diagnosis of the TCP or UDP block whose link is `link`, its steps run on the network
    /// now; `None` when no such block of the program has that link (`comm.diagnose`,
    /// specification 49 §8 item 4).
    fn diagnose_link(&self, _link: &str) -> Option<trust_runtime_core::sockets::diagnose::Report> {
        None
    }
    /// Keeps `file`, the pcapng file of a block's traffic, as the runtime's capture in place of
    /// the one it kept before, and gives its id; `None` when this runtime keeps no capture
    /// (specification 49 §8 item 3: the runtime keeps its latest capture only).
    fn keep_capture(&self, _file: Vec<u8>) -> Option<u64> {
        None
    }
    /// The length of the file of the capture `capture`; `None` when the runtime does not keep it.
    fn capture_bytes(&self, _capture: u64) -> Option<usize> {
        None
    }
    /// Copies the bytes of the file of the capture `capture` from `offset` into `out`, as many as
    /// `out` holds, and gives how many it copied; `None` when the runtime does not keep it.
    fn capture_part(&self, _capture: u64, _offset: usize, _out: &mut [u8]) -> Option<usize> {
        None
    }
}

/// How the runtime's program control behaves across `shutdown`: whether the runtime still answers
/// once its program is stopped, and what `restart` then does (specification 11, `status`;
/// specification 34, STATE-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramControl {
    /// The runtime still answers after `shutdown`, and `restart` starts the program again: the
    /// program takes the place of the process, as on a device without an operating system and,
    /// since the owner's decision of 18 October 2026, as on trust-runtime on a computer
    /// (spec 34 STATE-08).
    KeepsControl,
    /// `shutdown` ends the runtime's process, so a stopped runtime has no scan loop to take a
    /// `restart`, as an earlier trust-runtime on a computer did (spec 34 STATE-08).
    Process,
}

impl ProgramControl {
    /// The wire name of the posture that `status` reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::KeepsControl => "keeps_control",
            Self::Process => "process",
        }
    }
}

/// The values the platform knows that the status and `capabilities` operations report:
/// configuration, I/O driver health, the platform's posture, the device descriptor admission
/// reads and the reset a device without an operating system read at boot.
///
/// A method that returns `None` reports a value that cannot be read, and the operation answers
/// `<value> unavailable`. The descriptor and last-reset methods default to a computer's values,
/// which a platform that composes the hosted runtime keeps.
pub trait StatusPort {
    /// Name of the resource whose program the last start loaded. A `restart` can load a program of
    /// another project (specification 34 STATE-08), so nobody keeps it.
    fn resource_name(&self) -> SmolStr;

    /// The platform the runtime runs on: `<os>-<arch>` on a computer, for example `linux-x86_64`,
    /// and the board name on a device, for example `stm32f407`.
    fn platform(&self) -> &str;

    /// The runtime's stable runtime ID (specification 11, `status` and runtime discovery): the
    /// same value the runtime announces by mDNS, and the same across restarts.
    fn runtime_id(&self) -> &str;

    /// Whether the runtime's program control survives `shutdown` (spec 34 STATE-08).
    fn program_control(&self) -> ProgramControl;

    /// How the runtime admits program images by their signature (specification 44 §5.11):
    /// `none` while its list of trusted keys is empty, so that it checks no signature, and
    /// `trusted` while it admits only images a key of its list signed. The default is a device
    /// without a list, as a chip is until it keeps one.
    fn signature(&self) -> &'static str {
        "none"
    }

    /// The runtime settings that `status` reports.
    fn status_settings(&self) -> Option<StatusSettings>;

    /// Health of each I/O driver, in registration order.
    fn io_drivers(&self) -> Option<Vec<IoDriverStatus>>;

    /// The platform's realtime posture block of `status`.
    fn realtime_status(&self) -> Option<serde_json::Value>;

    /// Whether the realtime posture reports an error.
    fn realtime_has_errors(&self) -> Option<bool>;

    /// The `openot_persistence` block of `status`: the state of the `OpenOT` document
    /// persistence.
    fn openot_persistence(&self) -> Option<serde_json::Value>;

    /// The device descriptor admission reads (specification 34 §5.1.1, COMPAT-02), with the
    /// components of this runtime; the `capabilities` operation serves it.
    fn device_descriptor(&self) -> DeviceDescriptor;

    /// The reset a device without an operating system read at boot, or `None` on a computer, which
    /// starts as a new process (specification 11, the runtime device capabilities contract). The
    /// default is no last reset.
    fn last_reset(&self) -> Option<LastReset> {
        None
    }

    /// What a chip knows of its firmware slots, which `capabilities` reports as `firmware`, or `None`
    /// on a runtime that keeps no firmware slots, a computer among them (specification 34 TARGET-04).
    /// The default is none.
    fn firmware(&self) -> Option<FirmwareFacts> {
        None
    }

    /// A chip's network as it stands, which `capabilities` reports as `network`, or `None` on a
    /// runtime that reports none, a computer among them, and on a chip whose device settings name
    /// no network (specification 34 ARCH-12). The default is none.
    fn network(&self) -> Option<NetworkFacts> {
        None
    }

    /// A chip's heap as it stands, which `capabilities` reports as `heap`, or `None` on a runtime
    /// that reports none, a computer among them. The default is none.
    fn heap(&self) -> Option<HeapFacts> {
        None
    }

    /// The heap bytes a cycle trace's recording may reserve now (specification 48 RU-59,
    /// "Memory"), or `None` on a runtime that does not know its memory, a computer among them. The
    /// default is the heap's free bytes; a chip keeps back what it keeps beside any program.
    fn recording_room(&self) -> Option<usize> {
        self.heap()
            .map(|heap| heap.capacity_bytes.saturating_sub(heap.used_bytes))
    }

    /// The most bytes of a trace's file that one `trace.read` part carries here (specification 11
    /// §6.8.1, "Cycle traces"): [`PART_BYTES`](crate::trace::requests::PART_BYTES), or fewer on a
    /// chip, whose answer to a part must fit the working memory it keeps beside its program. The
    /// default is `PART_BYTES`.
    fn trace_part_bytes(&self) -> usize {
        crate::trace::requests::PART_BYTES
    }
}

/// One installed program, as `program.active` reports it: its install sequence, the SHA-256 of the
/// program and its length in bytes (specification 34 §11.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramIdentity {
    /// The install sequence the store gave the program.
    pub sequence: u64,
    /// The SHA-256 of the program.
    pub program_sha256: [u8; 32],
    /// The program's length in bytes.
    pub bytes: usize,
}

/// A binding of the HMI that a runtime serves which a new program would break (specification 39
/// §16.4 item 6): where it is and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenBinding {
    /// The bundle file that holds the binding, such as `hmi/pages/overview.toml`.
    pub file: String,
    /// The binding's line in that file.
    pub line: usize,
    /// Why the new program breaks it.
    pub message: String,
}

/// The program the store selects and the program before it, as `program.active` reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramIdentities {
    /// The selected program, when the store holds one.
    pub active: Option<ProgramIdentity>,
    /// The program before the selected one, when the store holds one.
    pub previous: Option<ProgramIdentity>,
}

/// Why the platform gives out no transfer session (specification 34, PORT-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferSessionError {
    /// The platform keeps no transfer session, so the transfer operations are unsupported.
    Unsupported,
    /// The platform's session cannot be locked now.
    Unavailable,
}

impl TransferSessionError {
    /// The refusal to request `id` when the platform gives out no session.
    #[must_use]
    pub fn refusal(self, id: u64) -> ControlResponse {
        let text = match self {
            Self::Unsupported => "unsupported request",
            Self::Unavailable => "transfer session unavailable",
        };
        ControlResponse::error(id, text.into())
    }
}

/// What the running resource records and the status operations report: the debugger hold, the
/// control mode, the metrics and the event store. The transfer session, the installed program's
/// identities and the identify state are held the same way, and a platform that keeps none of them
/// keeps the defaults.
///
/// A method that returns `None` reports a value that cannot be read, and the operation answers
/// `<value> unavailable`.
pub trait RecordsPort {
    /// Wire label of the reason a debugger hold keeps the scan paused, if one is active.
    fn debug_hold(&self) -> Option<&'static str>;

    /// Lowercase name of the control mode: `production` or `debug`.
    fn control_mode_label(&self) -> Option<String>;

    /// A snapshot of the runtime metrics.
    fn metrics_snapshot(&self) -> Option<RuntimeMetricsSnapshot>;

    /// The newest events the event store keeps (`runtime.events.capacity`, specification 11, the
    /// event store). `None` reports a capacity that cannot be read.
    fn event_capacity(&self) -> Option<usize>;

    /// Reads the event store, oldest event first.
    fn read_events<R>(&self, read: impl FnOnce(&VecDeque<RuntimeEvent>) -> R) -> Option<R>;

    /// The place of the fault site `site`: its POU, file and line from the running image's tables
    /// while the site's generation runs (specification 11, the fault entry). The default names
    /// none, as a runtime without a program image does.
    fn fault_place(&self, _site: FaultSite) -> Option<NamedPlace> {
        None
    }

    /// Runs `use_session` on the platform's transfer session, which holds the transfers of its boot
    /// (specification 34, PORT-05). The default is no session, so the transfer operations answer
    /// `unsupported request`.
    ///
    /// # Errors
    ///
    /// [`TransferSessionError::Unsupported`] when the platform keeps no session, and
    /// [`TransferSessionError::Unavailable`] when the session cannot be locked.
    fn with_transfers<R>(
        &self,
        _use_session: impl FnOnce(&mut TransferSession) -> R,
    ) -> Result<R, TransferSessionError> {
        Err(TransferSessionError::Unsupported)
    }

    /// Opens an upload of `bytes` bytes whose SHA-256 is `digest` (specification 34, PORT-05). The
    /// default opens it in the platform's session, held in memory; a chip's loop writes an upload
    /// that begins while its resource is Stopped into its program store instead (§5.1).
    ///
    /// # Errors
    ///
    /// The [`TransferSessionError`] of a platform that gives out no session. The refusal of the
    /// upload itself is the inner error's text.
    fn begin_upload(
        &self,
        bytes: u64,
        digest: [u8; 32],
    ) -> Result<Result<TransferId, String>, TransferSessionError> {
        self.with_transfers(|session| {
            session
                .begin(bytes, digest)
                .map_err(|error| error.to_string())
        })
    }

    /// Takes the part at `offset` of the open upload `transfer` from its base64 `encoded` with its
    /// CRC-32 `crc`, and returns the upload's next offset (PORT-05). The default takes it in the
    /// platform's session, which holds its uploads in memory; a chip's loop writes a part of an
    /// upload in its program store into the store (§5.1).
    ///
    /// # Errors
    ///
    /// As [`Self::begin_upload`].
    fn receive_part(
        &self,
        transfer: TransferId,
        offset: u64,
        encoded: &str,
        crc: u32,
    ) -> Result<Result<usize, String>, TransferSessionError> {
        self.with_transfers(|session| part_in_memory(session, transfer, offset, encoded, crc))
    }

    /// The bytes of `upload`, written into the program store, where they lie in their slot, which the
    /// install's checks read (specification 34 §5.1, §11.2). The default is none: a platform that
    /// writes no upload into a store holds no such upload.
    fn stored_upload(&self, _upload: &StoredUpload) -> Option<&'static [u8]> {
        None
    }

    /// Commits `upload`, written into the program store and checked as `checked`, by programming its
    /// header and magic (specification 34 §5.1, §11.2), and returns the identity the store gives the
    /// program. The default refuses.
    ///
    /// # Errors
    ///
    /// The store's refusal or failure, as plain text.
    fn commit_stored(
        &self,
        _upload: StoredUpload,
        _checked: Checked,
    ) -> Result<ProgramIdentity, String> {
        Err("the platform does not store programs".into())
    }

    /// The selected program and the program before it, which `program.active` reports (specification
    /// 34 §11.2). The default is no program store, so `program.active` answers `unsupported request`.
    fn program_identities(&self) -> Option<ProgramIdentities> {
        None
    }

    /// As [`Self::program_identities`], for a store whose read can fail: a chip reads the identities
    /// from its flash (specification 34 §11.2). `Ok(None)` is a platform without a program store, and
    /// the error is the reply of `program.active`. The default is what `program_identities` answers,
    /// so a platform that cannot fail keeps that method alone.
    ///
    /// # Errors
    ///
    /// The text of the store's failure: its containers cannot be ordered, or its flash cannot be read.
    fn read_program_identities(&self) -> Result<Option<ProgramIdentities>, String> {
        Ok(self.program_identities())
    }

    /// Opens an upload of `bytes` bytes whose SHA-256 is `digest` that a chip writes into the firmware
    /// slot it does not run from (`transfer.begin {"for": "firmware"}`, specification 34 TARGET-04).
    /// The caller has checked that the resource is Stopped. The default is a runtime without firmware
    /// slots, which refuses with `unsupported request`.
    ///
    /// # Errors
    ///
    /// The [`TransferSessionError`] of a platform that gives out no session. The refusal of the
    /// upload itself is the inner error's text.
    fn begin_firmware_upload(
        &self,
        _bytes: u64,
        _digest: [u8; 32],
    ) -> Result<Result<TransferId, String>, TransferSessionError> {
        Ok(Err("unsupported request".into()))
    }

    /// Whether `transfer` is an upload written into the firmware slots, which only
    /// `firmware.install` takes. The default is none.
    fn is_firmware_upload(&self, _transfer: TransferId) -> bool {
        false
    }

    /// Whether the platform keeps firmware slots that `firmware.install` selects (TARGET-04). The
    /// default is none: `firmware.install` answers `unsupported request`.
    fn has_firmware_slots(&self) -> bool {
        false
    }

    /// Has the chip check the firmware `upload` and begins its commit, which ends with the slot
    /// selected for the next boot and the chip reset into it once the reply is sent (TARGET-04).
    /// Returns the image and its slot. The default refuses.
    ///
    /// # Errors
    ///
    /// The refusal or the failure, as plain text.
    fn commit_firmware(&self, _upload: StoredUpload) -> Result<(FirmwareImage, Slot), String> {
        Err("unsupported request".into())
    }

    /// Whether the platform keeps a program store that `program.install` commits to (specification
    /// 34 §11.2). The default is none: `program.install` then answers `unsupported request` after its
    /// state check, and takes nothing.
    fn has_program_store(&self) -> bool {
        false
    }

    /// The retained-value check of specification 11 §6.7.1 (decision G13), run before any write: the
    /// warm start of the admitted program with the retained values of the newest checkpoint on a
    /// chip, or of the retain file on a computer. It is asked only of a platform that has a program
    /// store. The default refuses, so a store cannot skip the check by leaving it out.
    ///
    /// # Errors
    ///
    /// The warm start's own error, which names the retained value and its reason.
    fn check_retained_values(&self, _admitted: &Admitted<'_>) -> Result<(), RuntimeError> {
        Err(RuntimeError::ControlError(
            "the platform does not check retained values".into(),
        ))
    }

    /// The bindings of the HMI that the platform serves which the program image `program` would
    /// break (specification 39 §16.4 item 6), read from the image before the change: the image that
    /// an installation admitted (specification 34 §11.2), or the image of an online change before
    /// it is queued (§11.3). An image that the platform cannot read breaks no binding here: an
    /// installation has admitted its image before this check, and the scan refuses an online
    /// change's image that it cannot read, with its own reason (specification 11 §6.7.1). The
    /// default serves no HMI, so a program breaks no binding.
    ///
    /// # Errors
    ///
    /// Why the check could not run, as plain text.
    fn broken_hmi_bindings(&self, _program: &[u8]) -> Result<Vec<BrokenBinding>, String> {
        Ok(Vec::new())
    }

    /// Commits the complete container `container`, already checked, to the platform's program store
    /// (specification 34 §11.2), and returns the identity the store gives the program. The store
    /// takes the request's container, so that a chip holds one copy of it while it commits. A
    /// computer takes `project`, the clients of the project and what its program may reach, in the
    /// same commit ("A computer takes the project's clients") and returns the clients that it took;
    /// a chip has none of these clients and takes none. The default refuses.
    ///
    /// # Errors
    ///
    /// The store's refusal or failure, as plain text.
    fn commit_program(
        &self,
        _container: Vec<u8>,
        _project: &ProjectClients,
    ) -> Result<(ProgramIdentity, Vec<ProjectClient>), String> {
        Err("the platform does not store programs".into())
    }

    /// Runs `use_identify` on the platform's identify state, or returns `None` when the platform
    /// has no identify output (specification 11, "Identify"). The default is none, so `identify`
    /// answers `identify_not_configured` and `status` reports `identifying: false`; a chip answers
    /// that way until its firmware drives an output (specification 34, SERVICE-07).
    fn with_identify<R>(
        &self,
        _use_identify: impl FnOnce(&mut dyn IdentifyState) -> R,
    ) -> Option<R> {
        None
    }

    /// Runs `use_hold` on the runtime's deployment hold with a reading of a monotonic clock that a
    /// restart of the program does not set back (specification 34 §11.2, "The deployment hold"), or
    /// returns `None` when the host keeps none. Every runtime keeps one; the default is for a host
    /// that serves no deployment, and a host without a hold admits every request.
    fn with_deployment_hold<R>(
        &self,
        _use_hold: impl FnOnce(&mut DeploymentHold, MonotonicInstant) -> R,
    ) -> Option<R> {
        None
    }
}

/// The part at `offset` of the upload `transfer` in `session`, which holds its uploads in memory: the
/// upload's next offset, or the refusal's text (specification 34, PORT-05). An upload written into a
/// program store is refused here, because only the loop that writes the store takes its parts.
pub(crate) fn part_in_memory(
    session: &mut TransferSession,
    transfer: TransferId,
    offset: u64,
    encoded: &str,
    crc: u32,
) -> Result<usize, String> {
    match session.part(transfer, offset, encoded, crc) {
        Ok(Received::Next(next)) => Ok(next),
        Ok(Received::Write { .. } | Received::Repeat { .. }) => {
            Err(TransferError::InStore.to_string())
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Operations that only the platform answers.
pub trait ExtensionDispatch {
    /// Answers `request`, or `None` when the platform has no such operation.
    fn dispatch_extension(&self, request: &ControlRequest) -> Option<ControlResponse>;

    /// The platform's debugger, from which the shared pipeline answers the debug operations
    /// (specification 11 §6.9 and §6.13). A platform that returns none answers them itself through
    /// [`Self::dispatch_extension`], as trust-runtime does with its own debugger.
    fn debugger(&self) -> Option<&dyn Debugger> {
        None
    }

    /// Audit details of `request` with secrets removed, for operations that have details.
    fn audit_details(&self, request: &ControlRequest) -> Option<serde_json::Value>;
}

/// A device's own settings, `device.toml` (specification 34 TARGET-02; specification 11, the device
/// settings contract): a chip keeps them in its flash; a computer keeps none, because its operating
/// system holds its settings, and keeps the defaults, so that the device requests answer `unsupported
/// request` there.
pub trait DevicePort {
    /// The interfaces the device's settings are checked against, or `None` on a runtime that keeps no
    /// device settings.
    fn device_interfaces(&self) -> Option<DeviceInterfaces> {
        None
    }

    /// The stored settings with their sequence, `None` when none are stored.
    ///
    /// # Errors
    ///
    /// Why the device cannot read them: a flash that cannot be read, or a newest record that its
    /// firmware cannot read (specification 34 TARGET-02).
    fn device_settings(&self) -> Result<Option<(u32, DeviceSettings)>, String> {
        Ok(None)
    }

    /// Stores `settings`, already checked, as the device's newest record, and returns its sequence.
    /// They apply at the device's next boot.
    ///
    /// # Errors
    ///
    /// The text of the refusal or of the flash failure.
    fn store_device_settings(&self, _settings: &DeviceSettings) -> Result<u32, String> {
        Err("unsupported request".into())
    }

    /// Asks for the device to reset once the reply to the request is sent (`device.reset`), and
    /// says whether it will.
    fn request_device_reset(&self) -> bool {
        false
    }
}

/// Everything the control request pipeline needs from a platform.
pub trait ControlHost:
    AccessPort
    + AuditSink
    + EventSink
    + WallClock
    + ResourcePort
    + StatusPort
    + RecordsPort
    + IoQueuePort
    + VariableQueuePort
    + ExtensionDispatch
    + DevicePort
{
}

impl<T> ControlHost for T where
    T: AccessPort
        + AuditSink
        + EventSink
        + WallClock
        + ResourcePort
        + StatusPort
        + RecordsPort
        + IoQueuePort
        + VariableQueuePort
        + ExtensionDispatch
        + DevicePort
{
}
