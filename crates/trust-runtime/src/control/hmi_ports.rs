//! The HMI web routes' port into the running resource. The web layer is a transport adapter: it
//! reaches the resource, its HMI exchange and the historian only through this control port, never
//! through `ControlState`'s fields (the architecture policy's host-surface rule, FULLMAP-CHECK-07).

use std::sync::Arc;

use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::program::AdmittedImage;

use super::ControlState;
use crate::historian::HistorianService;
use crate::hmi::binding_checks::RunningProgram;
use crate::hmi::exchange::HmiExchange;
use crate::scheduler::{ResourceControl, ResourceState, StdClock};

/// The exchange between the screens and the program's `Hmi.Display` calls.
#[must_use]
pub(crate) fn hmi_exchange(state: &ControlState) -> Arc<HmiExchange> {
    state.resource.hmi_exchange()
}

/// The resource that the HMI's alarm list and value stream read.
#[must_use]
pub(crate) fn resource(state: &ControlState) -> ResourceControl<StdClock> {
    state.resource.clone()
}

/// The runtime's historian, when it keeps one.
#[must_use]
pub(crate) fn historian(state: &ControlState) -> Option<&Arc<HistorianService>> {
    state.historian.as_ref()
}

/// The image of the program that the HMI's checks read (specification 39 §16.2 item 2).
pub(crate) enum CheckedImage {
    /// The program that the resource runs, or holds while it is Stopped and its project folder
    /// holds no program image.
    Loaded(Arc<AdmittedImage>),
    /// The installed program, the project folder's program image, which the next start of a
    /// Stopped resource loads (specification 34 STATE-08).
    Installed(Vec<u8>),
}

impl CheckedImage {
    /// The program, read from its image as the running program is read.
    ///
    /// # Errors
    ///
    /// The installed program's image cannot be read.
    pub(crate) fn program(&self) -> Result<RunningProgram<'_>, String> {
        match self {
            Self::Loaded(image) => Ok(RunningProgram::new(image.image())),
            Self::Installed(bytes) => Image::parse(bytes)
                .map(RunningProgram::new)
                .map_err(|error| format!("the installed program cannot be read: {error}")),
        }
    }

    /// The program as a refusal names it.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Loaded(_) => "the running program",
            Self::Installed(_) => "the installed program",
        }
    }
}

/// The program that the HMI's checks read: the one that the resource runs, and while it is
/// Stopped, the installed program, the program image of its project folder, which its next start
/// loads (specification 34 STATE-08; specification 39 §16.2 item 2). A project folder without a
/// program image, as a runtime that does not load its program from it has, leaves the program that
/// stopped. `None` while the runtime holds no program.
///
/// # Errors
///
/// The project folder's program image cannot be read.
pub(crate) fn checked_image(state: &ControlState) -> Result<Option<CheckedImage>, String> {
    if state.resource.state() == ResourceState::Stopped
        && let Some(root) = state.project_root.as_deref()
    {
        match std::fs::read(root.join(crate::native::PROGRAM_IMAGE_FILE)) {
            Ok(bytes) => return Ok(Some(CheckedImage::Installed(bytes))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("the installed program cannot be read: {error}")),
        }
    }
    Ok(state.program_image().map(CheckedImage::Loaded))
}
