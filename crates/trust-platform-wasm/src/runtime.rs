//! The instance: one device's resource loop over the host's ports (specification 44 NX-17), which
//! the exports of `abi` drive. The loop, its platform and its loader are a chip's: the chip platform
//! of the shared services with this host's profile.

use std::cell::RefCell;

use smol_str::SmolStr;
use trust_runtime_core::deployment::{
    Capabilities, DeviceDescriptor, NativeTarget, ProgramVersion, HOSTED_MAX_STATEMENTS,
};
use trust_runtime_core::native::image::Target;
use trust_runtime_core::ports::ProgramStore;
use trust_runtime_core::retain::RestartMode;
use trust_runtime_services::chip::platform::{status_settings, ChipPlatform, ChipProfile};
use trust_runtime_services::device_settings::DeviceInterfaces;
use trust_runtime_services::runner::{check_image_retained_values, DeviceLiveValues, Runner};
use trust_runtime_services::transfer::TransferSession;

use crate::abi;
use crate::components::COMPONENTS;
use crate::interface::{
    last_reset, runtime_id, slot_geometry, state_code, CHECKPOINT_AREAS, PAIRING_AREAS, PLATFORM,
    PROGRAM_AREAS, SECTOR_BYTES, SETTINGS_AREAS,
};
use crate::loader::{Cycle, Loader};
use crate::ports::{calendar, HostClock, HostLink, HostWait, HostWatchdog};
use crate::storage::{Sectors, Slots};

/// The bytes of a reply longer than a frame that the instance keeps for `transfer.get`, in parts
/// as it writes them (specification 34 PORT-05): what a large program's symbol and variable lists
/// take, bounded so that a request cannot take the host's memory.
const REPLY_CAPACITY_BYTES: usize = 16 << 20;

/// A task's stack, 1 MiB, as on a computer (specification 44 NX-15, NX-18).
const TASK_STACK_BYTES: u64 = 1 << 20;

/// The profile of the WebAssembly host as the chip platform reads it.
pub struct Profile;

/// The host's interfaces, which the device settings are checked against (specification 34
/// TARGET-02): it has no network, radio or crystal of its own to configure, and the host's link
/// serves the control connection.
const INTERFACES: DeviceInterfaces = DeviceInterfaces {
    model: "WebAssembly host",
    wifi: false,
    ethernet: false,
    bluetooth: false,
    crystal_hz: (0, 0),
};

impl ChipProfile for Profile {
    // The host passes the cause of the boot itself (`last_reset`).
    type Reason = ();

    fn watchdog_reset() -> Self::Reason {}

    fn platform_name() -> &'static str {
        PLATFORM
    }

    /// A computer's limits, with the WebAssembly target, and the wall clock when the host has one
    /// (specification 44 NX-17).
    fn device_descriptor() -> DeviceDescriptor {
        DeviceDescriptor {
            program_versions: &[ProgramVersion::NATIVE_IMAGE],
            capabilities: if calendar().is_some() {
                Capabilities::WALL_CLOCK
            } else {
                Capabilities::NONE
            },
            native: Some(NativeTarget {
                target: Target::Wasm,
                task_stack_bytes: TASK_STACK_BYTES,
                max_statements: HOSTED_MAX_STATEMENTS,
            }),
            configured_by_record: true,
            ..DeviceDescriptor::hosted(COMPONENTS)
        }
    }

    fn checkpoint_step_bytes() -> Option<usize> {
        Some(SECTOR_BYTES as usize)
    }

    fn utc_ms() -> Option<u64> {
        calendar()
    }

    fn interfaces() -> Option<DeviceInterfaces> {
        Some(INTERFACES)
    }

    /// The host ends the instance after this pass and boots it again (`reset`).
    fn reset() {
        abi::request_reset();
    }
}

/// The instance's platform.
pub type Platform = ChipPlatform<Profile, HostWatchdog>;
type Loop = Runner<HostLink, HostWait, Cycle, Platform, HostClock>;

struct Instance {
    runner: Box<Loop>,
    /// Whether `trust_poll` ran, after which simulation cannot be asked.
    polled: bool,
}

thread_local! {
    static INSTANCE: RefCell<Option<Instance>> = const { RefCell::new(None) };
}

/// `trust_boot`: the loop as a chip builds it at power-on, its program started warm.
pub fn boot(id: u64, boot: u32, cause: u32, program: u32, checkpoint: u32) -> i32 {
    INSTANCE.with(|instance| {
        let Ok(mut instance) = instance.try_borrow_mut() else {
            abi::log("trust_boot was called from inside an import");
            return -1;
        };
        if instance.is_some() {
            abi::log("the instance is booted already");
            return -1;
        }
        match start(id, boot, cause, program, checkpoint) {
            Ok(runner) => {
                *instance = Some(Instance {
                    runner,
                    polled: false,
                });
                0
            }
            Err(why) => {
                abi::log(&why);
                -2
            }
        }
    })
}

fn start(
    id: u64,
    boot: u32,
    cause: u32,
    program: u32,
    checkpoint: u32,
) -> Result<Box<Loop>, String> {
    // A panic traps the instance; its text goes to the host's log first.
    std::panic::set_hook(Box::new(|panic| abi::log(&panic.to_string())));
    let last_reset =
        last_reset(cause, boot).ok_or_else(|| format!("unknown boot cause {cause}"))?;
    let program_slots = Slots::new(PROGRAM_AREAS, slot_geometry("program", program)?);
    let mut checkpoints = Slots::new(CHECKPOINT_AREAS, slot_geometry("checkpoint", checkpoint)?);
    let platform = Platform::new(
        HostWatchdog,
        SmolStr::new_static("Controller"),
        status_settings(),
        DeviceLiveValues::empty(),
        last_reset,
        runtime_id(id),
    )
    .with_device_settings(Box::new(Sectors::new(SETTINGS_AREAS)))
    .with_pairings(
        Box::new(Sectors::new(PAIRING_AREAS)),
        Some(Box::new(abi::fill_random)),
    );
    let events =
        usize::try_from(Profile::device_descriptor().event_store_default).unwrap_or(usize::MAX);
    let room = program as usize;
    let mut runner = Box::new(
        Loop::stopped(
            HostLink,
            HostWait,
            platform,
            HostClock,
            SmolStr::new_static("the installed program is being loaded"),
            events,
        )
        .with_transfers(TransferSession::new(boot, room, REPLY_CAPACITY_BYTES))
        .with_program_store(
            ProgramStore {
                flash: Box::new(program_slots),
                program_budget: SECTOR_BYTES as usize,
            },
            // An install checks that the newest checkpoint restores into the new image, as its warm
            // start will restore it (specification 44 §11).
            move |admitted| check_image_retained_values(&mut checkpoints, admitted),
        )
        .with_program_loader(Loader::new(checkpoints, room), None),
    );
    runner.boot(RestartMode::Warm);
    Ok(runner)
}

/// Runs `work` on the booted instance; `None` before `trust_boot`, and from inside an import.
fn with_instance<R>(work: impl FnOnce(&mut Instance) -> R) -> Option<R> {
    INSTANCE.with(|instance| Some(work(instance.try_borrow_mut().ok()?.as_mut()?)))
}

/// `trust_simulation`.
pub fn simulation(speed: u32) -> i32 {
    let result = with_instance(|instance| {
        if instance.polled {
            return Err(String::from(
                "trust_simulation comes before the first trust_poll",
            ));
        }
        instance.runner.enable_simulation(speed)
    });
    match result {
        Some(Ok(())) => 0,
        Some(Err(why)) => {
            abi::log(&why);
            -2
        }
        None => {
            abi::log("trust_simulation comes after trust_boot");
            -1
        }
    }
}

/// `trust_poll`.
pub fn poll() -> i32 {
    let result = with_instance(|instance| {
        instance.polled = true;
        instance.runner.run_pass()
    });
    match result {
        Some(Ok(_)) => 0,
        Some(Err(failure)) => -i32::from(failure.code).max(1),
        None => {
            abi::log("trust_poll comes after trust_boot");
            -1
        }
    }
}

/// `trust_resource_state`.
pub fn resource_state() -> u32 {
    with_instance(|instance| state_code(instance.runner.resource_state())).unwrap_or(0)
}
