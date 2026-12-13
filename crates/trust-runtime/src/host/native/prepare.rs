//! The preparation the build, the generated source and the check share (specification 44 §3.1):
//! one generation of the program, its laid-out model and its statement identifiers, and the
//! starting memory of that model, computed before anything links.

use smol_str::SmolStr;
use trust_runtime_core::native::image::Target;

use super::emit::Generated;
use super::front::{Front, StatementIds};
use super::init::{self, StartingMemory};
use super::model::Model;
use super::recursion;
use super::NativeError;
use crate::stdlib::conversions::ConversionProfile;

/// The facts the generator takes from the output it prepares (specification 44 §3.1): the calling
/// convention of its entry points (§8.3), and whether it links the freestanding memory functions
/// of `trust_plc_mem` rather than taking them from its compiler's built-ins (§4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Generation {
    /// The ABI of every program, lifecycle and tool entry.
    pub(super) entry_abi: &'static str,
    /// Whether the generated crate links `trust_plc_mem` for its large copies and fills.
    pub(super) needs_mem: bool,
}

impl Generation {
    /// The facts of a CPU target: `sysv64` on x86-64, `C` elsewhere, and the memory functions for
    /// the computer targets that link no C library. A chip target takes them from its compiler's
    /// built-ins.
    pub(super) fn for_target(target: Target) -> Self {
        Self {
            entry_abi: if target == Target::X86_64 {
                "sysv64"
            } else {
                "C"
            },
            needs_mem: target.is_computer(),
        }
    }
}

/// One generation of a project's front for the output `generation`: the model the generator
/// recorded its layout and its entries in, the generated crate, and the statement identifiers both
/// name, with the front they borrow.
pub(super) struct Prepared<'a> {
    pub(super) front: &'a Front,
    pub(super) model: Model<'a>,
    pub(super) generated: Generated,
    pub(super) ids: StatementIds,
}

impl Prepared<'_> {
    /// The starting bytes of the prepared model's areas (specification 44 §7.4), after the
    /// generator recorded the layout they lie at.
    ///
    /// # Errors
    ///
    /// What [`init::starting_memory`] refuses.
    pub(super) fn starting_memory(&mut self) -> Result<StartingMemory, NativeError> {
        init::starting_memory(&self.front.lowered, &mut self.model)
    }
}

/// Generates the program of `front` once for the output `generation`: its model, laid out with the
/// test programs `tests` under the conversion rules `conversions`, and its generated crate. The
/// build, the generated source and the check share this preparation, whether the project is
/// entirely Structured Text or its crate declares Rust POUs (specification 44 §3.1).
///
/// # Errors
///
/// [`NativeError`] for a construct the generator does not compile.
pub(super) fn generate<'a>(
    front: &'a Front,
    tests: &[SmolStr],
    conversions: ConversionProfile,
    generation: Generation,
    hooks: bool,
) -> Result<Prepared<'a>, NativeError> {
    let ids = front.statement_ids();
    let registry = front.lowered.builder.registry().clone();
    let mut model = Model::new(&front.lowered, registry, tests, &front.direct_addresses()?)?;
    model.conversions = conversions;
    let generated = recursion::generate(front, &mut model, &ids, generation, hooks)?;
    Ok(Prepared {
        front,
        model,
        generated,
        ids,
    })
}

#[cfg(test)]
mod tests;
