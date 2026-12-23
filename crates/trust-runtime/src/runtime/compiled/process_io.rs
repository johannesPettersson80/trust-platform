//! The process I/O of a compiled program on a computer (specification 44 §8.8): the drivers of
//! `io.toml` sample at the cycle's PLC time and drive the output image of the compiled cycle, in their
//! order, a driver with MQTT mappings with the bytes that the tags bind past the program's own image
//! (§13.3) after it. Each driver of `io.toml` runs its link (specification 42, §2): a link the program
//! switched off is neither read nor written, and each read and write is timed (§4 items 6 and 8). The
//! `Comm.Link` blocks reach the drivers at the access points as a scan starts, which switches the
//! links, and after the inputs (§4 items 1 and 6), while the cycle holds the process I/O, through the
//! drivers' shared list.

use std::collections::TryReserveError;
use std::sync::{Arc, Mutex, MutexGuard};

use smol_str::SmolStr;
use trust_runtime_core::io_image::{read_flat_image, write_flat_image};
use trust_runtime_services::runner::{InTime, ProcessIo};

use super::super::io_subsystem::{
    self, all_took, keep_outputs, publish_health, reserve, Handed, ImageLen, IoDriverEntry,
    KeptOutputs,
};
use super::tags::{lock, ExtraImages, HeldOutput, SharedExtraImages};
use super::CompiledRuntime;
use crate::error::RuntimeError;
use crate::io::{IdentifyHandle, ImageBit, InputOverlap, IoAddress, IoDriver, IoDriverStatus};
use crate::value::{Duration, Value};

/// The drivers of `io.toml`, in their order, which the process I/O reads and drives and the
/// `Comm.Link` blocks switch off as a scan starts and test after its inputs (specification 42, §4
/// items 6 and 7); only the scan thread takes them.
pub(super) type SharedDrivers = Arc<Mutex<Vec<IoDriverEntry>>>;

/// What hands the drivers an output image without a scan.
enum Hand {
    /// The safe state of a stop or a fault.
    SafeState,
    /// An edge of identify's blink, whose bit is set in the image when there is one.
    Identify(Option<ImageBit>),
}

/// The drivers, also after a thread that held them panicked: each entry stays a whole driver.
pub(super) fn lock_drivers(
    drivers: &Mutex<Vec<IoDriverEntry>>,
) -> MutexGuard<'_, Vec<IoDriverEntry>> {
    drivers
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The `io.toml` drivers of a compiled program, in their order, and where their health is
/// published.
#[derive(Default)]
pub(crate) struct HostIo {
    drivers: SharedDrivers,
    health_sink: Option<Arc<Mutex<Vec<IoDriverStatus>>>>,
    /// The bytes past the program's own image that the MQTT tags bind.
    extra: SharedExtraImages,
    /// The program's image with the extra bytes after it, as the drivers with mappings get it.
    joined: Vec<u8>,
    /// The identify state the runtime shares with its control state (specification 11,
    /// "Identify"): its blink is set in the copy of the output image the drivers get.
    identify: IdentifyHandle,
    /// The output image with the identify bit set, as the drivers get it while the bit is on.
    with_identify: Vec<u8>,
    /// The image the drivers got last, from a scan, the safe state or identify, with the extra
    /// bytes after it: what a driver that is switched off next keeps (specification 42, §4 item 6),
    /// and what the waits hand the drivers again while the safe state is in force (specification 11
    /// §6.5).
    held: Vec<u8>,
    /// How many bytes of `held` are the program's image.
    held_own: usize,
    /// The values of `[[io.safe_state]]`, which a switched-off driver gets over the outputs that it
    /// keeps.
    safe_state: Vec<(IoAddress, Value)>,
}

impl HostIo {
    /// Adds the driver `driver` named `name` after the others, a driver without a link.
    pub(crate) fn add_driver(&mut self, name: impl Into<SmolStr>, driver: Box<dyn IoDriver>) {
        lock_drivers(&self.drivers).push(IoDriverEntry::new(name.into(), None, driver));
    }

    /// Adds the driver `driver` named `name`, which runs the link `link` (specification 42, §2) with
    /// the settings that `io.toml` numbers `settings`, after the others, switched on.
    pub(crate) fn add_configured_driver(
        &mut self,
        name: impl Into<SmolStr>,
        link: Option<SmolStr>,
        settings: Option<u64>,
        driver: Box<dyn IoDriver>,
    ) {
        let mut entry = IoDriverEntry::new(name.into(), link, driver);
        entry.settings = settings;
        lock_drivers(&self.drivers).push(entry);
    }

    /// Stops using every driver.
    pub(crate) fn clear_drivers(&mut self) {
        lock_drivers(&self.drivers).clear();
    }

    /// Takes the values of `[[io.safe_state]]`.
    pub(crate) fn set_safe_state(&mut self, outputs: Vec<(IoAddress, Value)>) {
        self.safe_state = outputs;
    }

    /// Publishes the drivers' health into `sink` from now on.
    pub(crate) fn set_health_sink(&mut self, sink: Option<Arc<Mutex<Vec<IoDriverStatus>>>>) {
        self.health_sink = sink;
    }

    /// Publishes the drivers' health without waiting for a reader (specification 34 HOST-05).
    pub(crate) fn update_health(&self) {
        publish_health(&lock_drivers(&self.drivers), self.health_sink.as_ref());
    }

    /// The bytes past the program's own image, which the boundaries of the scan share.
    pub(crate) fn extra_images(&self) -> SharedExtraImages {
        Arc::clone(&self.extra)
    }

    /// What the driver at `place` of `io.toml`, an `mqtt` driver, took last, while it keeps that: from
    /// the switch-off of its link until it has taken a whole cycle's outputs again (specification 42,
    /// §4 item 6).
    pub(super) fn kept_outputs(&self, place: usize) -> Option<KeptOutputs> {
        let link = crate::io::io_link_name("mqtt", place)?;
        let drivers = lock_drivers(&self.drivers);
        let mut linked = drivers
            .iter()
            .filter(|entry| entry.link.as_deref() == Some(link.as_str()));
        linked.find_map(|entry| entry.kept.clone())
    }

    /// Gives each driver that keeps its outputs `mapped`, the MQTT mappings' storage of an online
    /// change's program with what the drivers took last, in the place of the running program's.
    pub(super) fn keep_mapped(&self, mapped: &[u8]) {
        for entry in lock_drivers(&self.drivers).iter_mut() {
            if let Some(kept) = &mut entry.kept {
                kept.mapped = mapped.to_vec();
            }
        }
    }

    /// Gives the driver at `place` of `io.toml`, which keeps the outputs that it took last, `held` for
    /// an output that an online change declares at `address`, where the kept image has another
    /// output's bytes.
    pub(super) fn keep_output(&self, place: usize, address: &IoAddress, held: HeldOutput) {
        let held = match held {
            HeldOutput::Taken(taken) => Ok(taken),
            HeldOutput::Nothing | HeldOutput::Variable => read_flat_image(&[], address),
        };
        let link = crate::io::io_link_name("mqtt", place);
        for entry in lock_drivers(&self.drivers).iter_mut() {
            let named = entry.link.is_some() && entry.link.as_deref() == link.as_deref();
            if let (true, Some(kept), Ok(held)) = (named, &mut entry.kept, &held) {
                // The address is one of the changed program's own outputs, which its image holds.
                let _ = write_flat_image(&mut kept.own, address, held.clone());
            }
        }
    }

    /// The drivers' list, which the access points share while the cycle holds the process I/O.
    pub(super) fn shared_drivers(&self) -> SharedDrivers {
        Arc::clone(&self.drivers)
    }

    /// Whether every driver is an in-process simulator with no physical I/O side effects, as no
    /// driver at all is: the I/O is simulated when all attached I/O is (specification 35, A2.4).
    pub(crate) fn all_drivers_simulated(&self) -> bool {
        io_subsystem::all_drivers_simulated(&lock_drivers(&self.drivers))
    }
}

/// Fills `joined`, the buffer the drivers see, with `image` and the extra `bytes` from its byte `start`
/// on; what lies between the two is 0.
fn join(joined: &mut Vec<u8>, image: &[u8], start: usize, bytes: &[u8]) {
    joined.clear();
    joined.extend_from_slice(image);
    joined.resize(start, 0);
    joined.extend_from_slice(bytes);
}

impl ProcessIo for HostIo {
    /// Each driver whose link is not switched off reads its inputs into the image, and the extra
    /// input bytes after it, in turn, timed; the first failure ends the read.
    fn read_inputs(&mut self, image: &mut [u8]) -> Result<(), RuntimeError> {
        self.read_inputs_at(image, Duration::ZERO)
    }

    fn read_inputs_at(&mut self, image: &mut [u8], now: Duration) -> Result<(), RuntimeError> {
        let drivers = Arc::clone(&self.drivers);
        let mut drivers = lock_drivers(&drivers);
        let extra = Arc::clone(&self.extra);
        let mut extra = lock(&extra);
        let own = image.len();
        if extra.inputs.is_empty() {
            return io_subsystem::read_inputs(&mut drivers, image, own, now);
        }
        join(&mut self.joined, image, own, &extra.inputs);
        let result = io_subsystem::read_inputs(&mut drivers, &mut self.joined, own, now);
        let (own, past) = self.joined.split_at(own);
        image.copy_from_slice(own);
        extra.inputs.copy_from_slice(past);
        result
    }

    /// Each driver whose link is not switched off drives its outputs from the image, and the
    /// extra output bytes after it, in turn, timed; the first failure ends the write. While the
    /// blink of identify has its image bit on, the drivers get a copy of the image with that bit
    /// set; the program's own image never holds it (specification 11, "Identify").
    fn write_outputs(&mut self, image: &[u8], in_time: &InTime<'_>) -> Result<(), RuntimeError> {
        if let Some(bit) = self.identify.publication() {
            let mut with_identify = std::mem::take(&mut self.with_identify);
            with_identify.clear();
            with_identify.extend_from_slice(image);
            bit.set_bit(&mut with_identify);
            let result = self.write_image(&with_identify, in_time);
            self.with_identify = with_identify;
            return result;
        }
        self.write_image(image, in_time)
    }

    /// Every driver is attempted with the safe image and the extra output bytes that the drivers last
    /// took after it, one that keeps its own outputs with those and the safe values over them, by its
    /// safe-state write, and the first failure is reported.
    fn write_safe_outputs(&mut self, image: &[u8]) -> Result<(), RuntimeError> {
        self.hand_every_driver(image, Hand::SafeState)
    }

    fn driver_health(&self) -> Vec<IoDriverStatus> {
        lock_drivers(&self.drivers)
            .iter()
            .map(IoDriverEntry::status)
            .collect()
    }
}

impl CompiledRuntime {
    /// The composed drivers that fill the same bytes of the input image, each within the image it
    /// gets: the program's own, with MQTT mappings with the bytes that the tags bind after it
    /// (specification 11 §6.5).
    pub fn io_input_overlaps(&self) -> Vec<InputOverlap> {
        let inputs = self.driver_input_len();
        let outputs = self.cycle.program().outputs.len();
        let drivers = lock_drivers(&self.cycle.process_io().drivers);
        let declared = io_subsystem::declared_inputs(&drivers, outputs, inputs);
        crate::io::input_overlaps(&declared, inputs.whole)
    }

    /// The lengths of the input image the drivers get: the program's, which an online change never
    /// makes shorter (specification 44 §12.2), and with the bytes that the MQTT tags bind after it.
    pub(super) fn driver_input_len(&self) -> ImageLen {
        let own = self.cycle.program().inputs.len();
        let whole = own + lock(&self.extra).inputs.len();
        ImageLen { own, whole }
    }

    /// The length of the output image the drivers with mappings get: the program's own with the
    /// bytes that the MQTT tags bind after it.
    pub(super) fn driver_output_len(&self) -> usize {
        let extra = lock(&self.cycle.process_io().extra);
        if extra.outputs.is_empty() {
            return self.cycle.program().outputs.len();
        }
        extra.outputs_start + extra.outputs.len()
    }

    /// Checks that the program's outputs take the safe state, and gives the images that a stop or a
    /// fault hands the drivers room for it, so that neither needs memory when it comes (specification
    /// 34 STATE-02).
    ///
    /// # Errors
    ///
    /// The error of the first safe value that the outputs do not take, and
    /// [`RuntimeError::InvalidConfig`] when the computer has no memory for the images.
    pub(super) fn reserve_safe_state(&mut self) -> Result<(), RuntimeError> {
        let own = self.cycle.reserve_safe_outputs()?;
        let extra = lock(&self.extra);
        let (start, mapped) = (extra.outputs_start, extra.outputs.len());
        drop(extra);
        self.reserve_driver_outputs(own, start, mapped)
    }

    /// Gives the images that a stop or a fault hands the drivers room for `own` bytes of the program's
    /// outputs, with `mapped` bytes of the MQTT mappings from the byte `start` on.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] when the computer has no memory for them.
    pub(super) fn reserve_driver_outputs(
        &mut self,
        own: usize,
        start: usize,
        mapped: usize,
    ) -> Result<(), RuntimeError> {
        let own = own.max(start);
        let io = self.cycle.process_io_mut();
        io.reserve_outputs(own, mapped).map_err(|_| {
            RuntimeError::InvalidConfig(smol_str::format_smolstr!(
                "the drivers take {} bytes of outputs, for which the computer has no memory left",
                own.saturating_add(mapped)
            ))
        })
    }

    /// Gives the drivers their turn to keep the safe state while it is in force, from the safe
    /// state of a stop or a fault until the next scan (specification 11 §6.5): the waits of the
    /// stopped and the faulted resource call it at each pass. A stop or a fault without
    /// `[[io.safe_state]]` wrote nothing, so nothing is held.
    pub(crate) fn hold_safe_state(&mut self) {
        if self.safe_state_delivered {
            self.cycle.process_io_mut().hold_safe_outputs();
        }
    }
}

impl HostIo {
    /// Gives the process I/O the identify state the runtime shares with its control state.
    pub(crate) fn set_identify(&mut self, identify: IdentifyHandle) {
        self.identify = identify;
    }

    /// Hands the committed output image `image` to every driver whose link is not switched off once
    /// more, with the identify `bit` set when there is one, as identify does at an edge of its blink
    /// while no scan runs, and without it when identify ends (specification 11, "Identify"). A failure
    /// is the driver's own health, as for every output; each of them is attempted.
    pub(crate) fn republish_outputs(&mut self, image: &[u8], bit: Option<ImageBit>) {
        let mut outputs = image.to_vec();
        if let Some(bit) = bit {
            bit.set_bit(&mut outputs);
        }
        if let Err(error) = self.hand_every_driver(&outputs, Hand::Identify(bit)) {
            tracing::warn!("a driver did not take the output image of identify: {error}");
        }
    }

    /// Each driver whose link is not switched off drives `image` and the extra output bytes after
    /// it, in turn, timed; the first failure ends the write, and the bytes are then not committed.
    fn write_image(&mut self, image: &[u8], in_time: &InTime<'_>) -> Result<(), RuntimeError> {
        let result = {
            let drivers = Arc::clone(&self.drivers);
            let mut drivers = lock_drivers(&drivers);
            let extra = Arc::clone(&self.extra);
            let mut extra = lock(&extra);
            self.keep_switched_off(&mut drivers, &extra);
            join(&mut self.joined, image, extra.start(image), &extra.outputs);
            let result =
                io_subsystem::write_outputs(&mut drivers, &self.joined, image.len(), in_time);
            if result.is_ok() {
                all_took(&mut drivers);
                extra.commit();
                std::mem::swap(&mut self.held, &mut self.joined);
                self.held_own = image.len();
            }
            result
        };
        self.update_health();
        result
    }

    /// Keeps the outputs that the drivers took last for each driver that was switched off since
    /// (specification 42, §4 item 6), before others take their place.
    fn keep_switched_off(&self, drivers: &mut [IoDriverEntry], extra: &ExtraImages) {
        keep_outputs(drivers, &self.held[..self.held_own], &extra.committed);
    }

    /// Gives the images that a stop or a fault hands the drivers room for `own` bytes up to the MQTT
    /// mappings' storage and the `mapped` bytes of that.
    fn reserve_outputs(&mut self, own: usize, mapped: usize) -> Result<(), TryReserveError> {
        let whole = own.saturating_add(mapped);
        for image in [&mut self.held, &mut self.joined, &mut self.with_identify] {
            reserve(image, whole)?;
        }
        lock_drivers(&self.drivers)
            .iter_mut()
            .try_for_each(|entry| entry.reserve_kept(own, mapped))
    }

    /// Every driver that `hand` reaches is attempted with `image` and the extra output bytes that the
    /// drivers last took after it, and the first failure is reported; the image is kept as the one
    /// the drivers got last, for the waits' turns. What a failed scan captured stays out
    /// (specification 11 §6.6).
    fn hand_every_driver(&mut self, image: &[u8], hand: Hand) -> Result<(), RuntimeError> {
        let result = {
            let drivers = Arc::clone(&self.drivers);
            let mut drivers = lock_drivers(&drivers);
            let extra = Arc::clone(&self.extra);
            let extra = lock(&extra);
            self.keep_switched_off(&mut drivers, &extra);
            join(&mut self.held, image, extra.start(image), &extra.committed);
            self.held_own = image.len();
            let handed = Handed {
                outputs: &self.held,
                own: self.held_own,
                kept: &mut self.joined,
            };
            match hand {
                Hand::SafeState => {
                    io_subsystem::write_safe_outputs(&mut drivers, handed, &self.safe_state)
                }
                Hand::Identify(bit) => io_subsystem::republish_outputs(&mut drivers, handed, bit),
            }
        };
        self.update_health();
        result
    }

    /// Hands every driver the image it got last from the safe state, or from identify while no
    /// scan ran, for its turn while the safe state is in force (specification 11 §6.5), and
    /// publishes their health.
    pub(crate) fn hold_safe_outputs(&mut self) {
        let mut drivers = lock_drivers(&self.drivers);
        let handed = Handed {
            outputs: &self.held,
            own: self.held_own,
            kept: &mut self.joined,
        };
        io_subsystem::hold_safe_outputs(&mut drivers, handed);
        drop(drivers);
        self.update_health();
    }
}
