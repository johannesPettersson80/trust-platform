//! The admission of a program image on a device (specification 44 §10.2): the checks that run
//! before an image runs, in their order, the first failure naming its reason. The image is read
//! where it lies and nothing is allocated.

use core::fmt;

use smol_str::SmolStr;
use trust_plc_abi::INTERFACE_VERSION;

use super::image::{Header, Image, ImageError, IoBindRecord, Target};
use super::library::{library_hash, PROGRAM_LIBRARY};
use super::signature::{self, Prehash, SignatureError, TrustedKey};
use crate::components::{Component, Unmet};
use crate::deployment::{AdmissionRefusal, DeploymentRecord};
use crate::error::RuntimeError;

/// What a device offers a program (specification 44 §10.2, steps 2 and 6).
#[derive(Clone, Copy, Debug)]
pub struct Device {
    /// The device's CPU.
    pub target: Target,
    /// The bytes the device has for programs.
    pub program_memory: u64,
    /// The bytes of the task stack.
    pub task_stack: u64,
    /// The statements one activation may execute (specification 44 §8.4).
    pub max_statements: u32,
    /// The keys the device trusts (§5.11): only an image one of them signed is admitted; with none,
    /// every image, its signature unchecked; with an entry the device cannot read, no image.
    pub trusted_keys: &'static [TrustedKey],
    /// The components of the device's runtime (specification 34 Appendix H.3), each at its version of
    /// this release: an image is admitted when they hold every system family that it needs.
    pub components: &'static [Component],
    /// Whether the device supplies the platform wall clock that `CURRENT_DT` reads (§8.2).
    pub wall_clock: bool,
}

/// Why a device refuses an image; the first failed check names its reason (specification 44
/// §10.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The image is damaged or inconsistent.
    Image(ImageError),
    /// The image is for another CPU.
    Target {
        /// The image's target number.
        image: u32,
        /// The device's.
        device: Target,
    },
    /// The image was built against another kernel interface.
    Interface {
        /// The image's version.
        image: u16,
    },
    /// The image links a program library this kernel does not know (§10.2, step 2).
    Library {
        /// The library hash of the image's header.
        image: [u8; 16],
        /// The hash of this kernel's library for the device's CPU.
        kernel: [u8; 16],
    },
    /// The I/O binding of this index lies outside its process image (§10.2, step 5).
    Binding(u32),
    /// The program's library code needs a system family that the device's runtime does not implement,
    /// or implements only in an earlier version (§10.2, step 5).
    Need(Unmet),
    /// The deployment record that came with the image says something else than the image about what
    /// the program needs of the runtime (§10.2, step 5).
    Record(AdmissionRefusal),
    /// The program reads the wall clock and the device has none (§10.2, step 5).
    WallClock,
    /// The image's signature is malformed, does not verify, or is not by a key the device trusts
    /// (§10.2, step 4).
    Signature(SignatureError),
    /// The program needs more memory than the device has.
    Memory {
        /// The program's memory figure.
        needs: u64,
        /// The device's memory for programs.
        has: u64,
    },
    /// The program's stack bound exceeds the task stack.
    Stack {
        /// The bound.
        needs: u64,
        /// The task stack.
        has: u64,
    },
    /// A stack bound of the program's library code exceeds the task stack (§8.11 NX-33).
    LibraryStack {
        /// The largest bound.
        needs: u64,
        /// The task stack.
        has: u64,
    },
    /// The program's stack bound and that of the operations which run on its stack while the debugger
    /// holds it exceed the task stack together (§8.11 NX-33).
    HeldStack {
        /// The two bounds together.
        needs: u64,
        /// The task stack.
        has: u64,
    },
    /// An entry point the platform cannot reach.
    Entry(u32),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Image(error) => error.fmt(f),
            Self::Target { image, device } => write!(
                f,
                "the image is for target {image}, this device is {device:?}: rebuild the project for it"
            ),
            Self::Interface { image } => write!(
                f,
                "kernel interface {image} required, this runtime has {INTERFACE_VERSION}: rebuild the project"
            ),
            Self::Library { image, kernel } => {
                f.write_str("the program was built with another program library (")?;
                write_hex(f, image)?;
                write!(f, "), this runtime has {PROGRAM_LIBRARY} (")?;
                write_hex(f, kernel)?;
                f.write_str("): rebuild the project with this release's toolchain")
            }
            Self::Binding(index) => write!(
                f,
                "I/O binding {index} lies outside its process image"
            ),
            Self::Need(unmet) => unmet.fmt(f),
            Self::Record(refusal) => refusal.fmt(f),
            Self::WallClock => {
                f.write_str("the program reads the wall clock, which this runtime does not have")
            }
            Self::Signature(SignatureError::Malformed) => {
                f.write_str("the program's signature section is malformed")
            }
            Self::Signature(SignatureError::Invalid) => f.write_str(
                "the program's signature does not verify: it was changed after signing",
            ),
            Self::Signature(SignatureError::Untrusted) => {
                f.write_str("the program is not signed by a key this device trusts")
            }
            Self::Signature(SignatureError::Unreadable(why)) => write!(
                f,
                "the device admits no program, since it cannot read its trusted keys: {why}"
            ),
            Self::Memory { needs, has } => write!(
                f,
                "insufficient memory: the program needs {needs} bytes, the device has {has}"
            ),
            Self::Stack { needs, has } => write!(
                f,
                "insufficient stack: the program needs {needs} bytes, the task stack has {has}"
            ),
            Self::LibraryStack { needs, has } => write!(
                f,
                "insufficient stack: the program's library code needs {needs} bytes, the task stack has {has}"
            ),
            Self::HeldStack { needs, has } => write!(
                f,
                "insufficient stack: the program and its library's operations, which run on while a \
                 debugger holds it, need {needs} bytes together, the task stack has {has}"
            ),
            Self::Entry(offset) => write!(f, "the entry point at code offset {offset} cannot be reached"),
        }
    }
}

impl From<Refusal> for RuntimeError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Record(refusal) => RuntimeError::DeploymentRefused(refusal),
            other => RuntimeError::InvalidBundle(SmolStr::new(alloc::format!("{other}"))),
        }
    }
}

/// Admits the image in `bytes` on `device`: its header and the program library it links, its section
/// table, its signature against the device's trusted keys, its tables and I/O bindings, what it needs
/// of the device's runtime, its memory figure and its stack bounds (specification 44 §10.2, steps 2 to
/// 6). The image is read where it lies and nothing is allocated.
///
/// # Errors
///
/// The first [`Refusal`].
pub fn admit<'i>(bytes: &'i [u8], device: &Device) -> Result<Image<'i>, Refusal> {
    admit_with(bytes, device, None, None)
}

/// [`admit`] of the image that came with the deployment record `record`, which step 5 compares with it
/// ([`DeploymentRecord::agrees_with`]).
///
/// # Errors
///
/// The first [`Refusal`].
pub fn admit_recorded<'i>(
    bytes: &'i [u8],
    device: &Device,
    record: &DeploymentRecord,
) -> Result<Image<'i>, Refusal> {
    admit_with(bytes, device, None, Some(record))
}

/// [`admit`] with `prehash`, which the device built of `bytes` as an upload's parts arrived, so that
/// step 4 does not hash them again and takes the prehash's verdict on an SLH-DSA signature
/// (specification 44 §5.11). The prehash must be the device's own work over these very bytes, as
/// [`check_prehashed`](crate::native::signature::check_prehashed) says.
///
/// # Errors
///
/// The first [`Refusal`].
pub fn admit_prehashed<'i>(
    bytes: &'i [u8],
    device: &Device,
    prehash: Prehash,
) -> Result<Image<'i>, Refusal> {
    admit_with(bytes, device, Some(prehash), None)
}

/// [`admit`], with the signed bytes' hash and the image's record when the caller has them.
pub(super) fn admit_with<'i>(
    bytes: &'i [u8],
    device: &Device,
    prehash: Option<Prehash>,
    record: Option<&DeploymentRecord>,
) -> Result<Image<'i>, Refusal> {
    let image = read(bytes, device)?;
    match prehash {
        Some(prehash) => signature::check_prehashed(&image, device.trusted_keys, prehash),
        None => signature::check(&image, device.trusted_keys),
    }
    .map_err(Refusal::Signature)?;
    image.check_tables().map_err(Refusal::Image)?;
    check_bindings(&image)?;
    for need in image.needs() {
        need.check(device.components).map_err(Refusal::Need)?;
    }
    if let Some(record) = record {
        record.agrees_with(&image).map_err(Refusal::Record)?;
    }
    if image.header().reads_wall_clock() && !device.wall_clock {
        return Err(Refusal::WallClock);
    }
    let figure = image.memory_figure();
    // The kernel gives the program's library code an area of its own beside the figure's (§8.11 NX-34).
    let library = image.library_area().map_err(Refusal::Image)?;
    let needs = figure.total.saturating_add(library.into());
    if needs > device.program_memory {
        return Err(Refusal::Memory {
            needs,
            has: device.program_memory,
        });
    }
    if figure.stack > device.task_stack {
        return Err(Refusal::Stack {
            needs: figure.stack,
            has: device.task_stack,
        });
    }
    // The operations' stack is as large: a computer's communication worker has the scan thread's, and a
    // chip and a WebAssembly host run them in the loop, on the stack of the cycle (§8.11 NX-27).
    let library = u64::from(image.library_stack().map_err(Refusal::Image)?);
    if library > device.task_stack {
        return Err(Refusal::LibraryStack {
            needs: library,
            has: device.task_stack,
        });
    }
    let held = image.held_stack().map_err(Refusal::Image)?;
    let together = figure.stack.saturating_add(held.into());
    if held > 0 && together > device.task_stack {
        return Err(Refusal::HeldStack {
            needs: together,
            has: device.task_stack,
        });
    }
    Ok(image)
}

/// The image in `bytes` after steps 2 and 3 of specification 44 §10.2: its header against `device`,
/// in full, and then its section table. So an image of another target, interface or program library
/// is refused for that, also when it holds a section that this kernel does not know. For a path that
/// reads an image before it admits it.
///
/// # Errors
///
/// The first [`Refusal`].
pub fn read<'i>(bytes: &'i [u8], device: &Device) -> Result<Image<'i>, Refusal> {
    let header = Header::parse(bytes).map_err(Refusal::Image)?;
    if Target::from_raw(header.target) != Some(device.target) {
        return Err(Refusal::Target {
            image: header.target,
            device: device.target,
        });
    }
    if u32::from(header.interface_version) != INTERFACE_VERSION {
        return Err(Refusal::Interface {
            image: header.interface_version,
        });
    }
    let kernel = library_hash(PROGRAM_LIBRARY, device.target);
    if header.library != kernel {
        return Err(Refusal::Library {
            image: header.library,
            kernel,
        });
    }
    Image::parse(bytes).map_err(Refusal::Image)
}

/// Every I/O binding at a flat address inside its process image, the inputs, the outputs or the
/// markers, as the area table sizes them (§10.2, step 5).
fn check_bindings(image: &Image<'_>) -> Result<(), Refusal> {
    let bindings = image.table::<IoBindRecord>().map_err(Refusal::Image)?;
    for (index, binding) in (0u32..).zip(bindings.iter()) {
        // A hierarchical address lies in the kernel's hierarchical image, no process image (§5.6).
        if binding.is_hierarchical() {
            continue;
        }
        // A bit and a byte take one byte, a word two, a double word four, a long word eight.
        let width = match binding.size {
            0 | 1 => 1,
            2 => 2,
            3 => 4,
            _ => 8,
        };
        let length = image.area_length(binding.area).unwrap_or(0);
        if u64::from(binding.byte) + width > length {
            return Err(Refusal::Binding(index));
        }
    }
    Ok(())
}

/// `bytes` in lowercase hexadecimal.
fn write_hex(f: &mut fmt::Formatter<'_>, bytes: &[u8]) -> fmt::Result {
    bytes.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
}
