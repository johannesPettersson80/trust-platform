//! The platform every chip's resource loop runs over (specification 34, ARCH-11 and §3.3): the values
//! the chip reports, the access rights of its USB control link, the Live Values the loop applies, its
//! hardware watchdog and the reset its boot reports. A chip supplies its profile ([`ChipProfile`]: its
//! name, its descriptor, the reason of its watchdog reset and its checkpoint step), and passes its
//! watchdog, its runtime ID and its settings to [`ChipPlatform::new`]; the rest is the same on every
//! chip.
//!
//! A USB client is local (specification 11 §6.9.5), so the link carries no transport label; a local
//! client acts as `Admin` until the chip has a control token, from its device settings or from
//! `config.set`, after which a request must carry it, exactly as on trust-runtime's local socket. A
//! client on the chip's network is labelled with its address, and the chip serves its network only
//! with a token, which grants `Admin` (specification 34 ARCH-12). The platform keeps the settings of the
//! installed program's record as `config.get` reports them and `config.set` changes them
//! (specification 11, the runtime configuration contract). A chip has no audit store and no
//! platform operation yet, so those ports answer as an absent value does, not with an invented one. The chip answers the `io.*`, `set` and `var.*` operations from its own Live
//! Values, the queues the runner applies and the snapshot it publishes (specification 11, "Live
//! Values"; specification 34 §4.3.1).

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::marker::PhantomData;

use smol_str::SmolStr;
use trust_platform_memory::reset::{ResetCause, ResetRecord};
use trust_runtime_core::deployment::{ControlMode, DeviceDescriptor};
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::memory::{Generation, InstanceId};
use trust_runtime_core::native::signature::TrustedKey;
use trust_runtime_core::ports::{
    CheckpointStorage, CheckpointStore, HardwareWatchdog, MonotonicInstant, TimeSpan, WallClock,
};
use trust_runtime_core::retain::checkpoint::CheckpointFlash;
use trust_runtime_core::value::Value;
use trust_runtime_core::watchdog::RetainMode;

use super::network::{ChipNetwork, NetworkFacts};
use super::pairing::{ChipPairingPort, RandomSource};
use super::watchdog::{cycle_timeout_ms, CycleWatchdog};
use crate::access::pairing::Pairings;
use crate::access::{resolve_role, AccessRole, AuthFailure, PairingService};
use crate::capabilities::{HeapFacts, LastReset, ResetCauseName};
use crate::device_settings::{DeviceInterfaces, DeviceSettings, SettingsFlash, SettingsStore};
use crate::firmware::FirmwareFacts;
use crate::flash_record::SectorFlash;
use crate::live_values::io_requests::{IoQueuePort, IoSnapshotRead};
use crate::live_values::queues::{ForcedSnapshot, ForcedVarTarget, PendingVarTarget};
use crate::live_values::var_requests::VariableQueuePort;
use crate::live_values::RequestQueueFull;
use crate::ports::{
    AccessPort, AuditRecord, AuditSink, DevicePort, ExtensionDispatch, ProgramControl, StatusPort,
};
use crate::protocol::{ControlRequest, ControlResponse};
use crate::runner::{DeviceLiveValues, RunnerPlatform};
use crate::settings::{RuntimeSettings, TokenChange};
use crate::status::{
    absent_realtime_profile, disabled_openot_persistence, IoDriverStatus, StatusSettings,
};
use crate::trace::requests::PART_BYTES;

/// What a chip supplies to the shared platform as its profile (specification 34, ARCH-11): the values
/// that name it and describe it, and the reason of its watchdog reset.
pub trait ChipProfile {
    /// The hardware reset reason as the chip's boot reads it.
    type Reason: Copy + PartialEq;

    /// The reason of a watchdog reset, which writes no reset record.
    fn watchdog_reset() -> Self::Reason;

    /// The chip's name, which `status` reports as the platform (specification 11, `status`).
    fn platform_name() -> &'static str;

    /// The device descriptor admission reads (specification 34 §5.1.1, COMPAT-02 and TARGET-03).
    fn device_descriptor() -> DeviceDescriptor;

    /// The most bytes one checkpoint step programs between two scans (specification 34 §10), or
    /// `None` while the chip keeps no checkpoint store.
    fn checkpoint_step_bytes() -> Option<usize>;

    /// The chip's wall clock in milliseconds since the Unix epoch, or `None` while no time source
    /// set it (specification 34 TARGET-06). The default is a chip without one.
    #[must_use]
    fn utc_ms() -> Option<u64> {
        None
    }

    /// Sets the chip's wall clock to `utc_ms` and returns whether it did; a chip without one sets
    /// nothing.
    #[must_use]
    fn set_utc_ms(_utc_ms: u64) -> bool {
        false
    }

    /// The chip's own work between scans, once per pass of the loop (`RunnerPlatform::idle`); it
    /// must not wait. The default does nothing.
    fn idle() {}

    /// The interfaces the chip's device settings are checked against (specification 34 TARGET-02),
    /// or `None` for a chip that keeps no device settings. The default is none.
    #[must_use]
    fn interfaces() -> Option<DeviceInterfaces> {
        None
    }

    /// Resets the chip into the firmware its boot loader selects (specification 34 TARGET-02 and
    /// TARGET-04); on a chip it does not return. The default does nothing.
    fn reset() {}
}

/// The values of an installed program's record that its platform reports and answers from
/// (specification 34 §5.1.1 and STATE-08): what a chip sets on its platform when it loads a program.
#[derive(Clone)]
pub struct ProgramValues {
    /// `resource.name` of the record, which `status` reports.
    pub resource_name: SmolStr,
    /// The settings of the record that `config.get` reports, among them `runtime.control.mode` and
    /// `runtime.control.debug_enabled`.
    pub settings: RuntimeSettings,
    /// The Live Values of the program, which the runner applies and the `io.*`, `set` and `var.*`
    /// operations answer from.
    pub live: DeviceLiveValues,
}

/// A chip's platform for the single-thread resource loop: the ports of [`ChipPlatform`] over the chip's
/// profile `C` and its hardware watchdog `W`.
pub struct ChipPlatform<C, W> {
    chip: PhantomData<C>,
    watchdog: W,
    resource_name: SmolStr,
    settings: StatusSettings,
    /// The settings of the installed program's record, as `config.set` changed them (specification
    /// 34 §5.1.1, section 7): among them the control mode `status` reports and the path `pause` and
    /// `resume` take. None while the chip has no program, which then reports `production` without a
    /// debug surface, the record's defaults.
    runtime: Option<RuntimeSettings>,
    /// The control token a request must carry: the device settings' (`[control] token`), read at
    /// boot, or the one `config.set` gave the chip since, which a reset forgets, as a computer's
    /// process forgets one set over its control connection; none without either.
    token: Option<SmolStr>,
    /// Whether the chip serves its control connection over a network, which then requires the
    /// token, so that `config.set` cannot clear it (specification 11, the runtime configuration
    /// contract).
    token_required: bool,
    /// The Live Values the runner applies at its cycle phases and the `io.*`, `set` and `var.*`
    /// operations answer from (specification 11, "Live Values"; specification 34 §4.3.1).
    live: DeviceLiveValues,
    /// The reset the boot reports, for the `capabilities` reply (specification 11, the runtime device
    /// capabilities contract), built by [`ChipPlatform::boot_last_reset`].
    last_reset: LastReset,
    /// The chip's stable runtime ID that `status` reports (specification 11, `status`).
    runtime_id: SmolStr,
    /// The chip's checkpoint flash, held until the installed program takes its store (specification 34
    /// §10); `None` unless the record's retain mode is `file`, and after the store is taken.
    checkpoint: Option<Box<dyn CheckpointFlash>>,
    /// The bytes of memory the chip has for a program, measured at boot (specification 34 MEM-12);
    /// `None` until the firmware measures it.
    program_memory: Option<u64>,
    /// What the boot read of the chip's firmware slots (specification 34 TARGET-04); `None` for a
    /// chip that keeps none.
    firmware: Option<FirmwareFacts>,
    /// The chip's device settings and their two sectors (specification 34 TARGET-02); `None` for a
    /// chip that keeps none.
    device: Option<RefCell<SettingsStore>>,
    /// The keys whose signatures the chip trusts, the device settings' `[signing] trusted_keys` read
    /// at boot (specification 44 §5.11); empty for a chip that keeps none, which checks no signature.
    trusted_keys: &'static [TrustedKey],
    /// The chip's network, which the idle work keeps (specification 34 ARCH-12); `None` for a chip
    /// without one, and for one whose device settings name no network.
    network: Option<Rc<RefCell<dyn ChipNetwork>>>,
    /// The network that the device settings name and that did not start, with its reason.
    network_failure: Option<NetworkFacts>,
    /// The pairings in the chip's two pairing sectors (specification 11 §6.9.6), none on a chip
    /// that keeps none.
    pairings: Option<RefCell<Pairings<ChipPairingPort>>>,
    /// Reads the chip's heap as it stands, which `capabilities` reports; none until the boot sets
    /// it.
    heap: Option<fn() -> HeapFacts>,
    /// The heap bytes the chip keeps free beside any program (specification 34 MEM-12), which a
    /// recording leaves free too.
    kept_beside_programs: usize,
}

impl<C: ChipProfile, W> ChipPlatform<C, W> {
    /// A platform over `watchdog` that reports `resource_name` and the runtime `settings`, with the
    /// Live Values `live` (or [`DeviceLiveValues::empty`] for a chip without a program), the
    /// `last_reset` the boot reports, and the chip's stable `runtime_id`. It has no program's record
    /// until [`Self::set_program`].
    #[must_use]
    pub fn new(
        watchdog: W,
        resource_name: SmolStr,
        settings: StatusSettings,
        live: DeviceLiveValues,
        last_reset: LastReset,
        runtime_id: SmolStr,
    ) -> Self {
        Self {
            chip: PhantomData,
            watchdog,
            resource_name,
            settings,
            runtime: None,
            token: None,
            token_required: false,
            live,
            last_reset,
            runtime_id,
            checkpoint: None,
            program_memory: None,
            firmware: None,
            device: None,
            trusted_keys: &[],
            network: None,
            network_failure: None,
            pairings: None,
            heap: None,
            kept_beside_programs: 0,
        }
    }

    /// Keeps the chip's device settings in `flash`, its two sectors, and reads the newest record
    /// (specification 34 TARGET-02): its control token is the one a request must carry, a network
    /// that it names with a token serves the control connection, which then requires one, and its
    /// trusted keys are the ones every admission checks a program's signature against
    /// (specification 44 §5.11). A chip without device settings keeps none.
    #[must_use]
    pub fn with_device_settings(mut self, flash: Box<dyn SettingsFlash>) -> Self {
        let store = SettingsStore::open(flash);
        if let Some((_, settings)) = store.settings() {
            self.token = settings.control.token.as_deref().map(SmolStr::new);
            self.token_required = self.token.is_some() && settings.network.names_one();
            // Read once for the whole boot, as a computer reads its keys once: a change takes
            // effect at the next boot (specification 34 TARGET-02).
            self.trusted_keys = Box::leak(settings.trusted_keys().into_boxed_slice());
        }
        self.device = Some(RefCell::new(store));
        self
    }

    /// Keeps the chip's pairings in `flash`, its two pairing sectors, and reads the newest record
    /// (specification 11 §6.9.6): its tokens grant their roles while the wall clock is set. `random`
    /// is the chip's generator while it serves a network, and `None` otherwise, when the chip
    /// refuses to pair.
    #[must_use]
    pub fn with_pairings(
        mut self,
        flash: Box<dyn SectorFlash>,
        random: Option<RandomSource>,
    ) -> Self {
        let now = C::utc_ms().map_or(0, |utc_ms| utc_ms / 1_000);
        let port = ChipPairingPort::open(flash, random);
        self.pairings = Some(RefCell::new(Pairings::open(port, now)));
        self
    }

    /// Drives `network` in the idle work between scans, and ends the loop's wait when its work is
    /// due (specification 34 ARCH-12).
    #[must_use]
    pub fn with_network(mut self, network: Rc<RefCell<dyn ChipNetwork>>) -> Self {
        self.network = Some(network);
        self
    }

    /// Reports a network that the device settings name and that did not start, with its reason in
    /// `facts.error`.
    pub fn set_network_failure(&mut self, facts: NetworkFacts) {
        self.network_failure = Some(facts);
    }

    /// The stored device settings, which the boot reads before the network and the program start.
    #[must_use]
    pub fn stored_settings(&self) -> Option<DeviceSettings> {
        let store = self.device.as_ref()?.try_borrow().ok()?;
        store.settings().map(|(_, settings)| settings)
    }

    /// Gives the platform the reading of the chip's heap, which `capabilities` reports as `heap`
    /// (specification 34 MEM-12).
    pub fn set_heap_meter(&mut self, meter: fn() -> HeapFacts) {
        self.heap = Some(meter);
    }

    /// Gives the platform the heap bytes the chip keeps free beside any program, as its memory for
    /// programs keeps them (specification 34 MEM-12): a cycle trace's recording leaves them free
    /// too, so that it never takes the working memory the chip needs (specification 48 RU-59,
    /// "Memory").
    pub fn set_kept_beside_programs(&mut self, bytes: usize) {
        self.kept_beside_programs = bytes;
    }

    /// Gives the platform what the boot read of the chip's firmware slots, which `capabilities`
    /// reports (specification 34 TARGET-04).
    pub fn set_firmware(&mut self, facts: FirmwareFacts) {
        self.firmware = Some(facts);
    }

    /// Gives the platform the bytes of memory the chip has for a program, which the firmware
    /// measures at boot before it loads one: the heap's free bytes then, the installed container's
    /// bytes among them, less the reserve the chip keeps for the machine (specification 34 MEM-12).
    /// The descriptor reports them, and admission refuses a program whose memory figure is more.
    pub fn set_program_memory(&mut self, bytes: usize) {
        self.program_memory = u64::try_from(bytes).ok();
    }

    /// Keeps `flash` as the chip's checkpoint flash when the record's retain mode is `file`
    /// (specification 34 §10): the installed program takes it as its checkpoint store. With `none` the
    /// flash is not kept and the platform gives no store.
    #[must_use]
    pub fn with_checkpoint(mut self, retain: RetainMode, flash: Box<dyn CheckpointFlash>) -> Self {
        self.checkpoint = (retain == RetainMode::File).then_some(flash);
        self
    }

    /// The watchdog the platform holds, for the stopped loop that serves the link when the installed
    /// program cannot start.
    #[must_use]
    pub fn into_watchdog(self) -> W {
        self.watchdog
    }

    /// The watchdog the platform holds, for a loader that sets its interval from the record of the
    /// program it loads (specification 34 TIME-04).
    pub fn watchdog_mut(&mut self) -> &mut W {
        &mut self.watchdog
    }

    /// Gives the platform the values of the record of a program that was loaded: its resource name,
    /// its settings and the Live Values (specification 34 STATE-08).
    pub fn set_program(&mut self, program: ProgramValues) {
        self.resource_name = program.resource_name;
        self.runtime = Some(program.settings);
        self.live = program.live;
    }

    /// Gives the platform the Live Values of the program that an online change gave the resource;
    /// the record, and the settings `config.set` changed, stay (specification 34 §11.3).
    pub fn set_live_values(&mut self, live: DeviceLiveValues) {
        self.live = live;
    }

    /// The reset the boot reports (specification 11, the runtime device capabilities contract). Its
    /// cause and text are the record the previous boot left. When it left none, the boot's hardware
    /// reset reason `reason` decides: the chip's watchdog reset writes no record (specification 34,
    /// the chip's supervision), and any other reason is `power_on`. `boot_count` is the chip's boot
    /// counter for this boot, reported for every reset, record or not.
    #[must_use]
    pub fn boot_last_reset(
        reason: C::Reason,
        record: Option<ResetRecord>,
        boot_count: u32,
    ) -> LastReset {
        match record {
            Some(record) => LastReset {
                cause: reset_cause(record.cause()),
                text: SmolStr::new(String::from_utf8_lossy(record.text()).as_ref()),
                boot_count,
            },
            None => LastReset {
                cause: if reason == C::watchdog_reset() {
                    ResetCauseName::Watchdog
                } else {
                    ResetCauseName::PowerOn
                },
                text: SmolStr::default(),
                boot_count,
            },
        }
    }
}

/// The runtime settings `status` reports for a chip: compiled programs, production control and no
/// simulation (specification 11, `status`; specification 44 §13.3).
#[must_use]
pub fn status_settings() -> StatusSettings {
    StatusSettings {
        execution_backend: "native",
        execution_backend_source: "default",
        simulation_enabled: false,
        simulation_time_scale: 1,
        simulation_mode: SmolStr::new_static("production"),
        simulation_warning: SmolStr::default(),
    }
}

impl<C: ChipProfile, W> AccessPort for ChipPlatform<C, W> {
    /// The control token grants `Admin`, from any link, and a pairing token its role while the wall
    /// clock is set, so that no token outlives its 30 days (specification 11 §6.9.6). Without a
    /// token a local client (no transport label) acts as `Admin` and a client with a network label
    /// as `Viewer`, as on trust-runtime.
    fn request_role(
        &self,
        request: &ControlRequest,
        client: Option<&str>,
    ) -> Result<AccessRole, AuthFailure> {
        resolve_role(
            request.auth.as_deref(),
            self.token.as_deref(),
            false,
            client,
            |token| {
                let now = C::utc_ms()? / 1_000;
                self.pairings.as_ref()?.validate(token, now)
            },
        )
    }

    fn debug_enabled(&self) -> bool {
        self.runtime.is_some_and(|settings| settings.debug_enabled)
    }

    fn pairing(&self) -> Option<&dyn PairingService> {
        self.pairings
            .as_ref()
            .map(|pairings| pairings as &dyn PairingService)
    }
}

impl<C, W> AuditSink for ChipPlatform<C, W> {
    /// A chip has no audit store, so no record id is reported.
    fn record_audit(&self, _record: AuditRecord<'_>) -> Option<SmolStr> {
        None
    }
}

/// The chip's wall clock, `None` until a time source sets it (specification 34, TARGET-06).
impl<C: ChipProfile, W> WallClock for ChipPlatform<C, W> {
    fn utc_ms(&self) -> Option<u64> {
        C::utc_ms()
    }

    fn set_utc_ms(&self, utc_ms: u64) -> bool {
        C::set_utc_ms(utc_ms)
    }
}

impl<C: ChipProfile, W> StatusPort for ChipPlatform<C, W> {
    fn resource_name(&self) -> &str {
        self.resource_name.as_str()
    }

    /// The chip's name (specification 11, `status`).
    fn platform(&self) -> &str {
        C::platform_name()
    }

    /// `trusted` while the device settings name keys to trust, and `none` without (specification 44
    /// §5.11).
    fn signature(&self) -> &'static str {
        if self.trusted_keys.is_empty() {
            "none"
        } else {
            "trusted"
        }
    }

    /// The chip's name and USB serial number (specification 11, `status`).
    fn runtime_id(&self) -> &str {
        self.runtime_id.as_str()
    }

    /// A chip keeps control after `shutdown`: the program takes the place of the process (specification
    /// 34, STATE-08).
    fn program_control(&self) -> ProgramControl {
        ProgramControl::KeepsControl
    }

    fn status_settings(&self) -> Option<StatusSettings> {
        Some(self.settings.clone())
    }

    /// The installed program's own drivers are reported by the cycle; the platform runs none.
    fn io_drivers(&self) -> Option<Vec<IoDriverStatus>> {
        Some(Vec::new())
    }

    fn realtime_status(&self) -> Option<serde_json::Value> {
        Some(absent_realtime_profile())
    }

    fn realtime_has_errors(&self) -> Option<bool> {
        Some(false)
    }

    fn openot_persistence(&self) -> Option<serde_json::Value> {
        Some(disabled_openot_persistence())
    }

    /// The chip's descriptor, the same admission reads (specification 34 §5.1.1, COMPAT-02 and
    /// TARGET-03).
    fn device_descriptor(&self) -> DeviceDescriptor {
        DeviceDescriptor {
            program_memory_bytes: self.program_memory,
            trusted_keys: self.trusted_keys,
            ..C::device_descriptor()
        }
    }

    /// The reset the boot reported (specification 11, the runtime device capabilities contract).
    fn last_reset(&self) -> Option<LastReset> {
        Some(self.last_reset.clone())
    }

    /// What the boot read of the firmware slots (specification 34 TARGET-04).
    fn firmware(&self) -> Option<FirmwareFacts> {
        self.firmware.clone()
    }

    fn network(&self) -> Option<NetworkFacts> {
        match &self.network {
            Some(network) => network.try_borrow().ok().map(|network| network.facts()),
            None => self.network_failure.clone(),
        }
    }

    fn heap(&self) -> Option<HeapFacts> {
        self.heap.map(|meter| meter())
    }

    /// An eighth of what the chip keeps beside any program, at most `PART_BYTES`: the answer to a
    /// part holds the part, its base64 text and the line that carries it, about 3.7 times the part,
    /// and so fits the working memory (specification 34 MEM-12). A chip that keeps nothing beside
    /// its programs serves `PART_BYTES`.
    fn trace_part_bytes(&self) -> usize {
        match self.kept_beside_programs {
            0 => PART_BYTES,
            kept => (kept / 8).clamp(1, PART_BYTES),
        }
    }

    /// The heap's free bytes less what the chip keeps beside any program.
    fn recording_room(&self) -> Option<usize> {
        self.heap().map(|heap| {
            heap.capacity_bytes
                .saturating_sub(heap.used_bytes)
                .saturating_sub(self.kept_beside_programs)
        })
    }
}

/// The wire name of the reset record's cause (specification 11, the runtime device capabilities
/// contract).
fn reset_cause(cause: ResetCause) -> ResetCauseName {
    match cause {
        ResetCause::Panic => ResetCauseName::Panic,
        ResetCause::Watchdog => ResetCauseName::Watchdog,
        ResetCause::Requested => ResetCauseName::Requested,
    }
}

/// The chip's checkpoint store, given once (specification 34 §10): its flash, and the chip's step
/// budget, at most one flash page per persister step so a step takes a few milliseconds between two
/// scans. A chip without a step budget gives no store.
impl<C: ChipProfile, W> CheckpointStorage for ChipPlatform<C, W> {
    fn take_checkpoint_store(&mut self) -> Option<CheckpointStore> {
        let program_budget = C::checkpoint_step_bytes()?;
        let flash = self.checkpoint.take()?;
        Some(CheckpointStore {
            flash,
            program_budget,
        })
    }
}

/// The chip answers no platform operation yet.
impl<C, W> ExtensionDispatch for ChipPlatform<C, W> {
    fn dispatch_extension(&self, _request: &ControlRequest) -> Option<ControlResponse> {
        None
    }

    fn audit_details(&self, _request: &ControlRequest) -> Option<serde_json::Value> {
        None
    }
}

impl<C, W: HardwareWatchdog> HardwareWatchdog for ChipPlatform<C, W> {
    fn feed_interval(&self) -> TimeSpan {
        self.watchdog.feed_interval()
    }

    fn feed(&mut self) {
        self.watchdog.feed();
    }
}

impl<C: ChipProfile, W: HardwareWatchdog + CycleWatchdog> RunnerPlatform for ChipPlatform<C, W> {
    fn live_values(&self) -> &DeviceLiveValues {
        &self.live
    }

    /// The installed application's record carries the mode (specification 34 §5.1.1, section 7);
    /// `config.set` changes it.
    fn control_mode(&self) -> ControlMode {
        self.runtime
            .map_or(ControlMode::Production, |settings| settings.control_mode)
    }

    fn runtime_settings(&self) -> Option<RuntimeSettings> {
        self.runtime
    }

    fn control_token_length(&self) -> Option<usize> {
        self.token.as_ref().map(SmolStr::len)
    }

    /// The hardware watchdog's interval follows the cycle watchdog's timeout (specification 34,
    /// TIME-04), so a timeout whose interval the chip's watchdog does not take is refused.
    fn takes_cycle_timeout_ms(&self, cycle_timeout_ms: u32) -> bool {
        self.watchdog.takes_cycle_timeout_ms(cycle_timeout_ms)
    }

    /// The settings and the token of a `config.set` that every check passed; a new cycle watchdog
    /// timeout sets the hardware watchdog's interval, which the check found the watchdog takes.
    fn commit_settings(&mut self, settings: RuntimeSettings, token: TokenChange) {
        let timeout = cycle_timeout_ms(&settings.watchdog);
        if self
            .runtime
            .is_none_or(|running| cycle_timeout_ms(&running.watchdog) != timeout)
        {
            let _ = self.watchdog.apply_cycle_timeout_ms(timeout);
        }
        self.runtime = Some(settings);
        token.apply_to(&mut self.token);
    }

    /// The Live Values of the program that ended give way to those of no program, so that their
    /// memory is free for the next program, and its record's settings go with it (specification 34
    /// STATE-08). The control token is the chip's, not the program's, and stays.
    fn unload_program(&mut self) {
        self.live = DeviceLiveValues::empty();
        self.runtime = None;
    }

    /// The chip's own work between scans, such as keeping its clock (specification 34 TARGET-06),
    /// and its network's (ARCH-12).
    fn idle(&mut self) {
        C::idle();
        if let Some(mut network) = self
            .network
            .as_ref()
            .and_then(|network| network.try_borrow_mut().ok())
        {
            network.poll();
        }
    }

    fn idle_due(&self) -> Option<MonotonicInstant> {
        self.network.as_ref()?.try_borrow_mut().ok()?.poll_due()
    }

    fn control_token_required(&self) -> bool {
        self.token_required
    }

    /// The chip resets after the reply to a `firmware.install` or a `device.reset`; its network
    /// withdraws its announcement and leaves the network first.
    fn reset_device(&mut self) {
        if let Some(mut network) = self
            .network
            .as_ref()
            .and_then(|network| network.try_borrow_mut().ok())
        {
            network.leave();
        }
        C::reset();
    }
}

/// A chip keeps its device settings in its two settings sectors (specification 34 TARGET-02).
impl<C: ChipProfile, W> DevicePort for ChipPlatform<C, W> {
    fn device_interfaces(&self) -> Option<DeviceInterfaces> {
        self.device.as_ref().and(C::interfaces())
    }

    fn device_settings(&self) -> Result<Option<(u32, DeviceSettings)>, String> {
        let Some(store) = self.device.as_ref() else {
            return Ok(None);
        };
        let store = store
            .try_borrow()
            .map_err(|_| String::from("the device settings are in use"))?;
        Ok(store.settings())
    }

    fn store_device_settings(&self, settings: &DeviceSettings) -> Result<u32, String> {
        let store = self
            .device
            .as_ref()
            .ok_or_else(|| String::from("unsupported request"))?;
        store
            .try_borrow_mut()
            .map_err(|_| String::from("the device settings are in use"))?
            .store(settings)
    }
}

/// The platform forwards the `io.*`, `set` and `var.*` operations to the Live Values of the installed
/// program, as trust-runtime's `ControlState` forwards them.
impl<C, W> IoQueuePort for ChipPlatform<C, W> {
    fn io_snapshot(&self) -> IoSnapshotRead {
        self.live.io_snapshot()
    }

    fn enqueue_io_write(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.live.enqueue_io_write(address, value)
    }

    fn force_io(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.live.force_io(address, value)
    }

    fn release_io(&self, address: &IoAddress) {
        self.live.release_io(address);
    }
}

impl<C, W> VariableQueuePort for ChipPlatform<C, W> {
    fn generation(&self) -> Generation {
        self.live.generation()
    }

    fn enqueue_var_write(
        &self,
        target: PendingVarTarget,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        self.live.enqueue_var_write(target, value)
    }

    fn enqueue_var_writes(
        &self,
        writes: Vec<(PendingVarTarget, Value)>,
    ) -> Result<(), RequestQueueFull> {
        self.live.enqueue_var_writes(writes)
    }

    fn force_var(&self, target: ForcedVarTarget, value: Value) -> Result<(), RequestQueueFull> {
        self.live.force_var(target, value)
    }

    fn release_global(&self, name: &str) {
        self.live.release_global(name);
    }

    fn release_retain(&self, name: &str) {
        self.live.release_retain(name);
    }

    fn release_instance(&self, instance: InstanceId, name: &str) {
        self.live.release_instance(instance, name);
    }

    fn forced_snapshot(&self) -> ForcedSnapshot {
        self.live.forced_snapshot()
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use core::time::Duration;

    use trust_runtime_core::retain::checkpoint::FlashError;

    use super::*;

    /// A chip profile of the tests: its watchdog reset is reason 7, and its name is `test-chip`.
    struct TestChip;

    impl ChipProfile for TestChip {
        type Reason = u8;

        fn watchdog_reset() -> u8 {
            7
        }

        fn platform_name() -> &'static str {
            "test-chip"
        }

        fn device_descriptor() -> DeviceDescriptor {
            DeviceDescriptor::hosted()
        }

        fn checkpoint_step_bytes() -> Option<usize> {
            None
        }
    }

    /// A watchdog that counts its feeds, so a test can see that the platform forwards them.
    #[derive(Default)]
    struct CountingWatchdog {
        feeds: u32,
    }

    impl HardwareWatchdog for CountingWatchdog {
        fn feed_interval(&self) -> TimeSpan {
            TimeSpan::new(Duration::from_millis(1_000))
        }

        fn feed(&mut self) {
            self.feeds += 1;
        }
    }

    impl super::super::watchdog::CycleWatchdog for CountingWatchdog {
        fn max_interval_ms(&self) -> u32 {
            60_000
        }

        fn set_interval_ms(&mut self, _milliseconds: u32) -> bool {
            true
        }
    }

    /// A platform of the test chip over a counting watchdog, which reports the reset `last_reset`.
    fn platform_with(last_reset: LastReset) -> ChipPlatform<TestChip, CountingWatchdog> {
        ChipPlatform::new(
            CountingWatchdog::default(),
            SmolStr::new_static("Controller"),
            status_settings(),
            DeviceLiveValues::empty(),
            last_reset,
            SmolStr::new_static("test-chip-01"),
        )
    }

    /// A reset as the tests expect it: its cause, its text and the boot counter.
    fn reset_of(cause: ResetCauseName, text: &str, boot_count: u32) -> LastReset {
        LastReset {
            cause,
            text: SmolStr::new(text),
            boot_count,
        }
    }

    /// A watchdog reset (reason 7) that left no record reads as `watchdog` with empty text, and the
    /// boot's counter is reported. Catches a watchdog reason that is taken for power-on, and a counter
    /// that is left at zero.
    #[test]
    fn a_watchdog_reset_that_left_no_record_reads_as_watchdog() {
        assert_eq!(
            ChipPlatform::<TestChip, ()>::boot_last_reset(7, None, 4),
            reset_of(ResetCauseName::Watchdog, "", 4)
        );
    }

    /// Any other reason that left no record reads as `power_on`, with this boot's counter. Catches a
    /// reason that is compared the wrong way round, which would read a power-on as a watchdog reset.
    #[test]
    fn any_other_reason_that_left_no_record_reads_as_power_on() {
        for (reason, count) in [(1_u8, 2_u32), (0, 3)] {
            assert_eq!(
                ChipPlatform::<TestChip, ()>::boot_last_reset(reason, None, count),
                reset_of(ResetCauseName::PowerOn, "", count),
                "reason {reason} with no record reads as power_on"
            );
        }
    }

    /// A record the previous boot left wins over the reason: its cause and text are reported with this
    /// boot's counter (6), not the record's own counter (5). Catches a reason that overrides the record,
    /// and a record that reports its own boot counter.
    #[test]
    fn a_record_the_boot_read_wins_over_the_reason_and_keeps_this_boots_counter() {
        let record = ResetRecord::with_text(ResetCause::Panic, "main.rs:42", 5);
        assert_eq!(
            ChipPlatform::<TestChip, ()>::boot_last_reset(7, Some(record), 6),
            reset_of(ResetCauseName::Panic, "main.rs:42", 6)
        );
    }

    /// The platform names itself with its profile's name and its runtime ID, and keeps control after
    /// `shutdown` (specification 34, STATE-08). Catches a platform name taken from the runtime ID, and
    /// a program that gives up control.
    #[test]
    fn the_platform_names_its_chip_and_keeps_control_after_shutdown() {
        let platform = platform_with(reset_of(ResetCauseName::PowerOn, "", 1));
        assert_eq!(StatusPort::platform(&platform), "test-chip");
        assert_eq!(StatusPort::runtime_id(&platform), "test-chip-01");
        assert_eq!(
            StatusPort::program_control(&platform),
            ProgramControl::KeepsControl
        );
    }

    /// The platform reports the reset its boot read, as the chip gives it (specification 11). Catches a
    /// platform that reports the reset of another boot.
    #[test]
    fn the_platform_reports_the_reset_its_boot_read() {
        let boot = reset_of(ResetCauseName::Watchdog, "", 4);
        let platform = platform_with(boot.clone());
        assert_eq!(StatusPort::last_reset(&platform), Some(boot));
    }

    /// Two settings sectors in memory: the first holds `record`, the second is erased.
    struct Sectors([Vec<u8>; 2]);

    impl SettingsFlash for Sectors {
        fn sector_bytes(&self) -> usize {
            4_096
        }

        fn read(&mut self, sector: usize, bytes: &mut [u8]) -> Result<(), FlashError> {
            let source = self.0.get(sector).ok_or(FlashError::Read)?;
            bytes.copy_from_slice(source.get(..bytes.len()).ok_or(FlashError::Read)?);
            Ok(())
        }

        fn erase(&mut self, _sector: usize) -> Result<(), FlashError> {
            Err(FlashError::Erase)
        }

        fn program(&mut self, _sector: usize, _bytes: &[u8]) -> Result<(), FlashError> {
            Err(FlashError::Program)
        }
    }

    /// A chip whose device settings name a trusted key reads it at boot, admits against it and says
    /// `signature: trusted`; a chip without device settings names no key and says `none`
    /// (specification 44 §5.11). The key is the 64 digits `0011…eeff` twice, so its bytes are 0x00,
    /// 0x11, … 0xFF, then the same again; the second entry, those 64 digits twice, is a pair whose
    /// SLH-DSA key has the same bytes. Catches keys that stay in the settings and never reach
    /// admission, so that a chip set to trust a key would still run unsigned programs.
    #[test]
    fn a_chip_trusts_the_keys_its_device_settings_name_and_says_so() {
        let key = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
        let settings = DeviceSettings::from_value(&serde_json::json!({
            "signing": {"trusted_keys": [key, key.repeat(2)]},
        }))
        .expect("the settings read");
        let record = crate::device_settings::encode(&settings, 1, 4_096).expect("it fits");
        let mut padded = record;
        padded.resize(4_096, 0xFF);
        let platform = platform_with(reset_of(ResetCauseName::PowerOn, "", 1))
            .with_device_settings(Box::new(Sectors([padded, alloc::vec![0xFF; 4_096]])));
        let ed25519: [u8; 32] =
            core::array::from_fn(|index| 0x11 * u8::try_from(index % 16).expect("a digit"));
        let trusted = StatusPort::device_descriptor(&platform).trusted_keys;
        let keys: Vec<_> = trusted
            .iter()
            .map(|key| (key.ed25519, key.slh_dsa))
            .collect();
        assert_eq!(keys, [(ed25519, None), (ed25519, Some(ed25519))]);
        assert_eq!(StatusPort::signature(&platform), "trusted");

        let bare = platform_with(reset_of(ResetCauseName::PowerOn, "", 1));
        assert_eq!(StatusPort::device_descriptor(&bare).trusted_keys, []);
        assert_eq!(StatusPort::signature(&bare), "none");
    }

    /// The watchdog feeds reach the chip's watchdog, one for each feed the runner makes. Catches a
    /// platform that keeps the feed for itself, so the hardware watchdog would reset the chip.
    #[test]
    fn the_runner_feeds_reach_the_chips_watchdog() {
        let mut platform = platform_with(reset_of(ResetCauseName::PowerOn, "", 1));
        HardwareWatchdog::feed(&mut platform);
        HardwareWatchdog::feed(&mut platform);
        assert_eq!(platform.into_watchdog().feeds, 2);
    }

    /// The wall clock of [`ClockedChip`] in milliseconds, 0 while it is not set.
    static CLOCK_MS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

    /// A chip of the tests whose wall clock is [`CLOCK_MS`].
    struct ClockedChip;

    impl ChipProfile for ClockedChip {
        type Reason = u8;

        fn watchdog_reset() -> u8 {
            7
        }

        fn platform_name() -> &'static str {
            "test-chip"
        }

        fn device_descriptor() -> DeviceDescriptor {
            DeviceDescriptor::hosted()
        }

        fn checkpoint_step_bytes() -> Option<usize> {
            None
        }

        fn utc_ms() -> Option<u64> {
            let utc_ms = CLOCK_MS.load(core::sync::atomic::Ordering::SeqCst);
            (utc_ms != 0).then_some(utc_ms)
        }
    }

    /// Two erased sectors of 4,096 bytes in memory.
    struct MemorySectors([Vec<u8>; 2]);

    impl SectorFlash for MemorySectors {
        fn sector_bytes(&self) -> usize {
            4_096
        }

        fn read(&mut self, sector: usize, bytes: &mut [u8]) -> Result<(), FlashError> {
            bytes.copy_from_slice(&self.0[sector][..bytes.len()]);
            Ok(())
        }

        fn erase(&mut self, sector: usize) -> Result<(), FlashError> {
            self.0[sector].fill(0xFF);
            Ok(())
        }

        fn program(&mut self, sector: usize, bytes: &[u8]) -> Result<(), FlashError> {
            self.0[sector][..bytes.len()].copy_from_slice(bytes);
            Ok(())
        }
    }

    /// Specification 11 §6.9.6: a chip's pairing token grants its role while the wall clock is set.
    /// At 2026-10-16 00:00:00 UTC (1,792,108,800 s) a client claims an Operator token, and a request
    /// from the network with it acts as Operator; with the clock not set the token grants nothing,
    /// and the request acts as any network client without a token does, as Viewer. Catches a chip
    /// that takes no pairing token, and one that takes a token it cannot know to be unexpired.
    #[test]
    fn a_pairing_token_grants_its_role_while_the_clock_is_set() {
        CLOCK_MS.store(1_792_108_800_000, core::sync::atomic::Ordering::SeqCst);
        let random: RandomSource = Box::new(|bytes: &mut [u8]| bytes.fill(0x5A));
        let platform = ChipPlatform::<ClockedChip, CountingWatchdog>::new(
            CountingWatchdog::default(),
            SmolStr::new_static("Controller"),
            status_settings(),
            DeviceLiveValues::empty(),
            reset_of(ResetCauseName::PowerOn, "", 1),
            SmolStr::new_static("test-chip-01"),
        )
        .with_pairings(
            Box::new(MemorySectors([vec![0xFF; 4_096], vec![0xFF; 4_096]])),
            Some(random),
        );
        let pairings = platform.pairing().expect("the chip keeps pairings");
        let now = 1_792_108_800;
        let code = pairings.start(now).expect("a code").code;
        let token = pairings.claim(&code, None, now).expect("a token");
        let request = ControlRequest {
            id: 1,
            r#type: String::from("status"),
            params: None,
            auth: Some(token),
            request_id: None,
        };
        let client = Some("192.168.1.20:50000");
        assert_eq!(
            platform.request_role(&request, client),
            Ok(AccessRole::Operator)
        );
        CLOCK_MS.store(0, core::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            platform.request_role(&request, client),
            Ok(AccessRole::Viewer)
        );
    }

    /// Specification 11, the runtime device capabilities contract: a chip whose boot set a heap
    /// meter reports `heap` with the meter's three figures, read when the request is answered; one
    /// without a meter, as a computer, reports null. Catches figures read once at boot, which could
    /// not show what a program's start took, and a field missing from the reply.
    #[test]
    fn capabilities_report_the_heap_as_it_stands() {
        let mut platform = platform_with(reset_of(ResetCauseName::PowerOn, "", 1));
        let reply = crate::capabilities::capabilities(1, &platform);
        assert_eq!(
            reply.result.expect("a reply")["heap"],
            serde_json::Value::Null
        );
        platform.set_heap_meter(|| HeapFacts {
            capacity_bytes: 180_160,
            used_bytes: 133_000,
            peak_bytes: 151_000,
        });
        let reply = crate::capabilities::capabilities(2, &platform);
        assert_eq!(
            reply.result.expect("a reply")["heap"],
            serde_json::json!({
                "capacity_bytes": 180_160,
                "used_bytes": 133_000,
                "peak_bytes": 151_000,
            })
        );
    }

    /// Specification 48 RU-59, "Memory", with specification 34 MEM-12: a chip gives a cycle
    /// trace's recording its free heap less what it keeps beside any program. Worked by hand: a
    /// heap of 180,160 bytes with 133,000 in use has 47,160 free; with 8,192 kept beside any
    /// program, a recording may take 38,968. A chip without a heap meter, as a computer, gives
    /// none. Catches a recording that takes the chip's working memory (47,160) and one sized by
    /// the heap's capacity or its peak.
    #[test]
    fn a_recording_takes_the_free_heap_less_what_the_chip_keeps_beside_programs() {
        let mut platform = platform_with(reset_of(ResetCauseName::PowerOn, "", 1));
        assert_eq!(platform.recording_room(), None);
        platform.set_heap_meter(|| HeapFacts {
            capacity_bytes: 180_160,
            used_bytes: 133_000,
            peak_bytes: 151_000,
        });
        platform.set_kept_beside_programs(8_192);
        assert_eq!(platform.recording_room(), Some(38_968));
    }

    /// Specification 11 §6.8.1, "Cycle traces", with specification 34 MEM-12: a chip serves a
    /// trace's file in parts its working memory can answer, an eighth of what it keeps beside any
    /// program and at most 4,096 bytes. Worked by hand: 8,192 bytes kept give parts of 1,024; a
    /// chip that keeps nothing serves 4,096; 100,000 kept would give 12,500, so 4,096. Catches a
    /// chip that serves 4,096-byte parts whose answer, about 15 KB, outgrows its 8 KiB working
    /// memory, as the C6 bench found (checklist G197).
    #[test]
    fn a_chip_serves_trace_parts_of_an_eighth_of_what_it_keeps_beside_programs() {
        let mut platform = platform_with(reset_of(ResetCauseName::PowerOn, "", 1));
        assert_eq!(platform.trace_part_bytes(), 4_096);
        platform.set_kept_beside_programs(8_192);
        assert_eq!(platform.trace_part_bytes(), 1_024);
        platform.set_kept_beside_programs(100_000);
        assert_eq!(platform.trace_part_bytes(), 4_096);
    }
}
