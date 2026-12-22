//! What a call leaves to do when it returns (specification 10 §7.5, step 6): each output copied to
//! the variable that the call names for it.

use trust_syntax::syntax::SyntaxNode;

use super::{Lowerer, Place};
use crate::native::NativeError;

/// The outputs to copy when the call returns, and the in-outs that a pointer to bytes gave, whose
/// string's length follows what the call wrote into them (`after_write`; docs/IEC_DEVIATIONS.md
/// DEV-039).
#[derive(Default)]
pub(super) struct Outputs {
    pub(super) copies: Vec<OutputCopy>,
    pub(super) written: Vec<Place>,
}

/// The copy of one output.
pub(super) struct OutputCopy {
    /// The output's position among the callee's parameters, in whose order the outputs are copied.
    position: usize,
    /// The output's place: in the caller, or in the instance called.
    output: Place,
    /// The variable that takes it.
    variable: Place,
    /// The actual that names the variable.
    target: SyntaxNode,
}

impl Lowerer<'_, '_> {
    /// The copy of `output` to the variable that the actual `target` names. The variable is
    /// resolved here, at the actual's place among the others (specification 06 §3.1): what the
    /// call writes changes no index of it.
    pub(super) fn output_copy(
        &mut self,
        position: usize,
        output: Place,
        target: SyntaxNode,
    ) -> Result<OutputCopy, NativeError> {
        // The value would go to the `GET`'s result, and the property's `SET` would not run.
        if self.property_name(&target).is_some() {
            return Err(self.unsupported(
                &target,
                "an output connected to a property; assign it to the property after the call",
            ));
        }
        let variable = self.place(&target)?;
        Ok(OutputCopy {
            position,
            output,
            variable,
            target,
        })
    }

    /// After the call: sets the length of each string whose bytes an in-out names (`after_write`),
    /// then copies each output's place to its variable, in the order of the callee's parameters
    /// (IEC §6.6.1.4).
    pub(super) fn copy_outputs(&mut self, mut outputs: Outputs) -> Result<(), NativeError> {
        for place in &outputs.written {
            self.after_write(place);
        }
        outputs.copies.sort_by_key(|copy| copy.position);
        for OutputCopy {
            output,
            variable,
            target,
            ..
        } in outputs.copies
        {
            if !super::is_scalar(&self.info(output.ty).kind) {
                self.copy_place(&variable, &output, &target)?;
                continue;
            }
            let value = self.load(&output);
            let value = self.convert(&target, &value, output.ty, variable.ty)?;
            let value = self.narrowed_output(&target, &variable, value);
            self.store_scalar(&variable, &value);
        }
        Ok(())
    }
}
