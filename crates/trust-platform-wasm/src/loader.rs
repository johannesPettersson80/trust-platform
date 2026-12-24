//! The instance's loader of compiled programs (specification 44 §10, §11 and §12; specification 34
//! STATE-08 and §11.3), with a chip's steps (`trust-platform-esp32`'s compiled loader) over an image
//! the instance keeps in its memory, as a computer keeps it (specification 44 §8.8):
//!
//! 1. the record's drivers are checked against the host's process image (`drivers`), and the
//!    image is admitted on the instance's device: its target, its stack and its signature (§10.2);
//! 2. its module is checked and bound by the host (`code`), its areas allocated, its Live Values
//!    bound to its process-image bindings, and the host's watchdog set from the record's cycle
//!    watchdog;
//! 3. the program starts cold; one whose record keeps retained values opens the checkpoint slots,
//!    and a warm start restores the newest checkpoint over the cold start (§11).
//!
//! An online change (§12) admits and binds the new image beside the running program, takes the
//! running program's values, and leaves the running program as it was when it is refused.

use std::sync::Arc;

use trust_runtime_core::deployment::{Configuration, DeploymentRecord};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::native::library_code::Unwatched;
use trust_runtime_core::native::live::io_bindings;
use trust_runtime_core::native::program::{AdmittedImage, Device, NativeProgram, Refusal};
use trust_runtime_core::ports::{CheckpointStore, HardwareWatchdog};
use trust_runtime_core::retain::checkpoint::{CheckpointFlash, CheckpointIdentity};
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::value::Duration;
use trust_runtime_core::watchdog::RetainMode;
use trust_runtime_services::chip::platform::ProgramValues;
use trust_runtime_services::chip::watchdog::{cycle_timeout_ms, CycleWatchdog};
use trust_runtime_services::installation::ProgramFormat;
use trust_runtime_services::loading::reload::ReloadImage;
use trust_runtime_services::loading::select::Booted;
use trust_runtime_services::ports::StatusPort;
use trust_runtime_services::protocol::refused::Refused;
use trust_runtime_services::runner::{
    Candidate, CompiledCycle, CycleSettings, DeviceLiveValues, Loaded, ProgramLoader,
    ResourceCycle, RetainConfig, RetainSource,
};
use trust_runtime_services::settings::RuntimeSettings;

use crate::code::Code;
use crate::interface::SECTOR_BYTES;
use crate::ports::{HostClock, HostIo, KERNEL_FUNCTIONS};
use crate::runtime::Platform;
use crate::storage::Slots;

/// The cycle of a program in the instance.
pub type Cycle = CompiledCycle<'static, HostClock, HostIo, Code>;

/// The loader: the checkpoint slots that a program keeping retained values writes, and the bytes
/// of a program slot, the longest container the instance reads.
pub struct Loader {
    checkpoints: Slots,
    room: usize,
}

impl Loader {
    /// A loader over the checkpoint slots `checkpoints`, for containers of at most `room` bytes.
    pub fn new(checkpoints: Slots, room: usize) -> Self {
        Self { checkpoints, room }
    }

    /// The checkpoint store of a program whose record keeps retained values, with the identity its
    /// checkpoints carry (specification 44 §11).
    fn retain(
        &self,
        config: &Configuration,
        identity: CheckpointIdentity,
    ) -> Result<RetainConfig, String> {
        // The largest payload one slot takes: a retained image is saved whole or not at all.
        let image_bytes = usize::try_from(self.checkpoints.geometry().max_payload_len())
            .map_err(|_| String::from("the checkpoint's largest payload exceeds the memory"))?;
        Ok(RetainConfig {
            mode: RetainMode::File,
            store: CheckpointStore {
                flash: Box::new(self.checkpoints),
                program_budget: SECTOR_BYTES as usize,
            },
            identity,
            save_interval: config.retain_save_interval,
            image_bytes,
            buffer: None,
        })
    }
}

/// The device the instance admits an image on (specification 44 §10.2): its descriptor's target,
/// memory and trusted keys.
fn device(platform: &Platform) -> Result<Device, String> {
    let descriptor = platform.device_descriptor();
    let target = descriptor
        .native
        .ok_or_else(|| String::from("the instance runs no compiled program"))?;
    Ok(target.device(descriptor.program_memory_bytes, &descriptor))
}

/// The program of the image `bytes`, which came with `record` unless an online change gave it, on
/// `device`, its module bound, with the Live Values of its bindings. The signature of an uploaded image
/// is checked here again, over the image the instance keeps: the hash a transfer built as the parts
/// arrived serves an image read where it lies.
fn prepare(
    bytes: Vec<u8>,
    device: &Device,
    record: Option<&DeploymentRecord>,
) -> Result<(NativeProgram<'static, Code>, DeviceLiveValues), Refused> {
    let refused = |refusal: Refusal| Refused::of_image(refusal.to_string(), &refusal);
    let admitted =
        Arc::new(AdmittedImage::admit(bytes.into_boxed_slice(), device, record).map_err(refused)?);
    let stack = usize::try_from(device.task_stack).map_err(|error| error.to_string())?;
    let code = Code::bind(&admitted.image(), stack)?;
    let (bindings, names) = io_bindings(&admitted.image())
        .map_err(|error| format!("the Live Values cannot be bound: {error}"))?;
    let live = DeviceLiveValues::for_compiled(bindings, names)
        .map_err(|error| format!("the Live Values cannot be bound: {error}"))?;
    let program =
        NativeProgram::keeping(admitted, code, device, &KERNEL_FUNCTIONS).map_err(refused)?;
    Ok((program, live))
}

/// What the record configures for the program besides its code (specification 34 §5.1): the cycle
/// interval, the watchdog and fault policies, and the safe value of each output.
fn settings(config: &Configuration) -> CycleSettings {
    CycleSettings {
        hang_action: config.watchdog_hang_action,
        cycle_interval: Duration::from_nanos(
            i64::try_from(config.cycle_interval_nanos).unwrap_or(i64::MAX),
        ),
        watchdog: config.watchdog,
        fault_policy: config.fault_policy,
        safe_outputs: config
            .safe_state
            .iter()
            .map(|entry| (entry.address.clone(), entry.value.clone()))
            .collect(),
    }
}

/// The reason a program whose start failed does not run.
fn start_failure(retains: bool, error: &RuntimeError) -> String {
    if retains {
        format!("the installed application's checkpoint cannot be opened: {error}")
    } else {
        format!("the installed application cannot be started: {error}")
    }
}

impl ProgramLoader<Platform, Cycle> for Loader {
    fn room(&self) -> usize {
        self.room
    }

    fn load(
        &mut self,
        platform: &mut Platform,
        booted: Booted,
        mode: RestartMode,
        _room: usize,
    ) -> Result<Loaded<Cycle>, String> {
        let Booted {
            format,
            program,
            record,
            ..
        } = booted;
        let identity = record.checkpoint_identity();
        let config = &record.configuration;
        if format != ProgramFormat::Image {
            return Err(String::from(
                "the installed application is not a compiled program image: rebuild the project",
            ));
        }
        crate::drivers::check(&config.io_drivers)?;
        let device = device(platform)?;
        let (program, live) = prepare(program.into_owned(), &device, Some(&record))
            .map_err(|why| format!("the installed application cannot be loaded: {why}"))?;
        platform.feed();
        if !platform
            .watchdog_mut()
            .apply_cycle_timeout_ms(cycle_timeout_ms(&config.watchdog))
        {
            return Err(String::from(
                "the host did not take the installed application's watchdog timeout",
            ));
        }
        let retains = config.retain_mode == RetainMode::File;
        let retain = retains.then(|| self.retain(config, identity)).transpose()?;
        let mut cycle = CompiledCycle::start(program, HostIo, settings(config), HostClock)
            .map_err(|error| start_failure(false, &error))?;
        if let Some(retain) = retain {
            cycle = cycle
                .with_retain(retain)
                .map_err(|error| start_failure(retains, &error))?;
        }
        // A new program starts cold; a warm start restores the newest checkpoint over it, as a
        // boot's warm start does. A program that keeps no retained values has nothing to restore.
        let events = if retains && mode == RestartMode::Warm {
            cycle
                .restart(RestartMode::Warm, RetainSource::Checkpoint, Duration::ZERO)
                .map_err(|error| {
                    format!("the retained values cannot be restored from the checkpoint: {error}")
                })?
        } else {
            Vec::new()
        };
        platform.feed();
        let event_capacity = if config.event_capacity == 0 {
            usize::try_from(platform.device_descriptor().event_store_default).unwrap_or(usize::MAX)
        } else {
            usize::try_from(config.event_capacity).unwrap_or(usize::MAX)
        };
        let flight_recorder = config.flight_recorder;
        platform.set_program(ProgramValues {
            settings: RuntimeSettings::from_record(config),
            resource_name: config.resource_name.clone(),
            live,
        });
        Ok(Loaded {
            cycle,
            events,
            event_capacity,
            flight_recorder,
        })
    }

    fn prepare_change(
        &mut self,
        platform: &mut Platform,
        running: &mut Cycle,
        program: ReloadImage,
    ) -> Result<Candidate<Cycle>, Refused> {
        let device = device(platform)?;
        let (program, live) = prepare(program.bytes, &device, None)
            .map_err(|refused| refused.after("the change cannot be loaded: "))?;
        platform.feed();
        // The candidate's process image is the host's, as the running program's is.
        let mut cycle = CompiledCycle::candidate(program, HostIo, running);
        cycle
            .reserve_safe_outputs()
            .map_err(|error| error.to_string())?;
        let payload = cycle
            .program()
            .retain_payload_bound()
            .map_err(|error| error.to_string())?;
        running
            .reserve_retain(payload)
            .map_err(|error| error.to_string())?;
        let report = cycle
            .take_values(running, &Unwatched)
            .map_err(|error| format!("the change cannot start: {error}"))?;
        platform.feed();
        // A client that names an instance by its identity after the change names the generation
        // that the change installed.
        live.set_generation(cycle.generation());
        Ok(Candidate {
            cycle,
            live,
            events: report.events,
            faults: report.faults,
        })
    }

    /// The candidate takes the running program's process image and checkpoint store; the record
    /// stays the running one, with the settings `config.set` gave it, as on a computer and a chip
    /// (specification 34 §11.3).
    fn commit_change(
        &mut self,
        platform: &mut Platform,
        running: &mut Cycle,
        candidate: &mut Candidate<Cycle>,
    ) {
        running.hand_over_to(&mut candidate.cycle);
        platform.set_live_values(candidate.live.clone());
    }
}
