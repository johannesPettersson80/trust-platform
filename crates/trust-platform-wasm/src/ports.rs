//! The instance's ports over the host interface (specification 44 NX-19): the clock and the wait
//! the resource loop runs on, the watchdog, the control link, and the process image the scan reads
//! and writes. The kernel takes the same clocks (specification 44 §8.2).

use core::time::Duration;

use trust_plc_abi::kernel::{
    clock, wall_clock, with_clock, with_wall_clock, KernelClock, WallClock,
};
use trust_plc_abi::{FaultCode, KernelApi};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::native::KERNEL_API;
use trust_runtime_core::ports::{
    ControlLink, HardwareWatchdog, LinkFrame, MonotonicClock, MonotonicInstant, PortError,
    RunnerWait, TimeSpan, WakeReason, WakeToken,
};
use trust_runtime_services::chip::watchdog::CycleWatchdog;
use trust_runtime_services::link::DEVICE_FRAME_LEN;
use trust_runtime_services::runner::{InTime, ProcessIo};
use trust_runtime_services::status::IoDriverStatus;

use crate::abi;
use crate::interface::{peer, PEER_BYTES};

/// The code of a failed wait (`wait_until_ns` returned a negative value).
const WAIT_FAILED: u16 = 1;
/// The code of a reply the host did not send.
const SEND_FAILED: u16 = 2;

/// The host's monotonic clock (`monotonic_ns`): the loop's cycle grid and waits, and the kernel's
/// clock.
#[derive(Debug, Clone, Copy)]
pub struct HostClock;

impl MonotonicClock for HostClock {
    fn now(&self) -> MonotonicInstant {
        MonotonicInstant::from_origin(Duration::from_nanos(abi::clock_ns()))
    }
}

impl KernelClock for HostClock {
    fn nanos() -> i64 {
        i64::try_from(abi::clock_ns()).unwrap_or(i64::MAX)
    }
}

/// The host's wall clock in milliseconds since the Unix epoch (`utc_ms`), or `None` when the host
/// has none.
pub fn calendar() -> Option<u64> {
    u64::try_from(abi::wall_clock_ms()).ok()
}

impl WallClock for HostClock {
    fn unix_millis() -> Result<i64, FaultCode> {
        let millis = abi::wall_clock_ms();
        if millis < 0 {
            return Err(FaultCode::Overflow);
        }
        // A recording keeps each reading, as a chip's and a computer's clocks do (specification 48
        // RU-59).
        trust_runtime_core::trace::readings::record(millis);
        Ok(millis)
    }
}

/// The kernel's functions with the host's clocks (specification 44 §8.2).
pub static KERNEL_FUNCTIONS: KernelApi = with_clock(
    &with_wall_clock(&KERNEL_API, wall_clock::<HostClock>),
    clock::<HostClock>,
);

/// The host's wait (`wake_count`, `wait_until_ns`).
pub struct HostWait;

impl RunnerWait for HostWait {
    fn wake_token(&self) -> WakeToken {
        WakeToken::new(abi::wake_events())
    }

    fn wait_until(
        &mut self,
        deadline: MonotonicInstant,
        observed: WakeToken,
    ) -> Result<WakeReason, PortError> {
        let deadline = u64::try_from(deadline.since_origin().as_nanos()).unwrap_or(u64::MAX);
        match abi::wait_until(deadline, observed.count()) {
            0 => Ok(WakeReason::Event),
            1 => Ok(WakeReason::Deadline),
            _ => Err(PortError {
                code: WAIT_FAILED,
                device: 0,
            }),
        }
    }
}

/// The host's watchdog (`watchdog`, `feed`): the host ends the instance and boots it again when an
/// interval passes without a feed.
pub struct HostWatchdog;

impl HardwareWatchdog for HostWatchdog {
    fn feed_interval(&self) -> TimeSpan {
        TimeSpan::new(Duration::from_secs(1))
    }

    fn feed(&mut self) {
        abi::feed_watchdog();
    }
}

impl CycleWatchdog for HostWatchdog {
    fn max_interval_ms(&self) -> u32 {
        u32::MAX
    }

    fn set_interval_ms(&mut self, milliseconds: u32) -> bool {
        abi::set_watchdog(milliseconds)
    }
}

/// The control link through the host (`receive`, `send`), with a chip's frames (specification 34
/// PORT-05).
pub struct HostLink;

impl ControlLink for HostLink {
    fn max_frame_len(&self) -> usize {
        DEVICE_FRAME_LEN
    }

    fn poll_frame(&mut self, buffer: &mut [u8]) -> Option<LinkFrame> {
        // The host fills the client; a request whose client the interface does not name is
        // dropped, and the host's log says why.
        let mut client = [0xff; PEER_BYTES];
        let len = abi::receive_request(buffer, &mut client);
        if len == 0 {
            return None;
        }
        let Some(peer) = peer(&client) else {
            abi::log("a request came with a client of an unknown kind, and is dropped");
            return None;
        };
        Some(if len > buffer.len() {
            LinkFrame::Oversized { peer }
        } else {
            LinkFrame::Frame { len, peer }
        })
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), PortError> {
        if abi::send_reply(frame) {
            Ok(())
        } else {
            Err(PortError {
                code: SEND_FAILED,
                device: 0,
            })
        }
    }
}

/// The process image the host gives and takes (`inputs`, `outputs`): it is the instance's only
/// process I/O, so no driver of a record runs (specification 44 NX-17).
pub struct HostIo;

impl ProcessIo for HostIo {
    fn read_inputs(&mut self, image: &mut [u8]) -> Result<(), RuntimeError> {
        if abi::read_inputs(image) {
            Ok(())
        } else {
            Err(RuntimeError::IoDriver(
                "the host gave no input image".into(),
            ))
        }
    }

    fn write_outputs(&mut self, image: &[u8], _in_time: &InTime<'_>) -> Result<(), RuntimeError> {
        publish(image, false)
    }

    fn write_safe_outputs(&mut self, image: &[u8]) -> Result<(), RuntimeError> {
        publish(image, true)
    }

    fn driver_health(&self) -> Vec<IoDriverStatus> {
        Vec::new()
    }
}

fn publish(image: &[u8], safe_state: bool) -> Result<(), RuntimeError> {
    if abi::write_outputs(image, safe_state) {
        Ok(())
    } else {
        Err(RuntimeError::IoDriver(
            "the host did not take the output image".into(),
        ))
    }
}
