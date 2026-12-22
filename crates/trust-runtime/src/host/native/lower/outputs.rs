//! What a call leaves to do when it returns (specification 10 §7.5, step 6): each output copied to
//! the variable that the call names for it.

use trust_syntax::syntax::SyntaxNode;

use super::{Lowerer, Place};
use crate::native::types::Kind;
use crate::native::NativeError;

/// The outputs to copy when the call returns, in the order of the parameters, and the in-outs that
/// a pointer to bytes gave, whose string's length follows what the call wrote into them
/// (`after_write`; docs/IEC_DEVIATIONS.md DEV-039).
#[derive(Default)]
pub(super) struct Outputs {
    pub(super) copies: Vec<OutputCopy>,
    pub(super) written: Vec<Place>,
}

/// The copy of one output.
pub(super) struct OutputCopy {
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
        output: Place,
        target: SyntaxNode,
    ) -> Result<OutputCopy, NativeError> {
        let variable = self.place(&target)?;
        Ok(OutputCopy {
            output,
            variable,
            target,
        })
    }

    /// After the call: sets the length of each string whose bytes an in-out names (`after_write`),
    /// then copies each output's place to its variable (IEC §6.6.1.4).
    pub(super) fn copy_outputs(&mut self, outputs: Outputs) -> Result<(), NativeError> {
        for place in &outputs.written {
            self.after_write(place);
        }
        for OutputCopy {
            output,
            variable,
            target,
        } in outputs.copies
        {
            let kind = self.info(output.ty).kind.clone();
            match kind {
                kind if super::is_scalar(&kind) => {
                    let value = self.load(&output);
                    let value = self.convert(&target, &value, output.ty, variable.ty)?;
                    let value = self.narrowed_output(&target, &variable, value);
                    self.store_scalar(&variable, &value);
                }
                Kind::Str(_) => self.line(&format!(
                    "lib::assign(({}).view(), ({}).view());",
                    variable.reference(),
                    output.reference()
                )),
                Kind::WStr(_) => self.line(&format!(
                    "lib::assign_wide(({}).view(), ({}).view());",
                    variable.reference(),
                    output.reference()
                )),
                // An instance, or a value that holds one, copies every variable of it, cell by
                // cell, into a variable of its type (specification 44 §6.2; docs/IEC_DECISIONS.md).
                _ if self.model.types.holds_instance(output.ty) => {
                    if output.ty != variable.ty {
                        return Err(self.unsupported(
                            &target,
                            "an output that holds a function block or class instance, to a \
                             variable of another type",
                        ));
                    }
                    self.copy_instance(&variable, &output);
                }
                _ if output.ty == variable.ty => {
                    self.line(&format!(
                        "Assign::assign({}, {});",
                        variable.reference(),
                        output.reference()
                    ));
                    self.after_write(&variable);
                }
                _ => {
                    return Err(self.unsupported(&target, "an output of another type"));
                }
            }
        }
        Ok(())
    }
}
