//! What a call leaves to do when it returns (specification 10 §7.5, step 6): each output copied to
//! the variable that the call names for it.

use trust_syntax::syntax::SyntaxNode;

use super::{unparenthesized, Lowerer, Place};
use crate::native::NativeError;

/// The outputs to copy when the call returns, and the in-outs that a pointer to bytes gave, whose
/// string's length follows what the call wrote into them (`after_text_bytes`;
/// docs/IEC_DEVIATIONS.md DEV-039).
#[derive(Default)]
pub(super) struct Outputs {
    pub(super) copies: Vec<OutputCopy>,
    pub(super) written: Vec<Place>,
}

/// What an output gives its variable, taken before any variable is written.
enum Taken {
    /// A scalar in the variable's type.
    Scalar(String),
    /// Any other value, where it lies.
    Place(Place),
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
        self.refuse_property_output(&target)?;
        let variable = self.place(&target)?;
        Ok(OutputCopy {
            position,
            output,
            variable,
            target,
        })
    }

    /// Refuses a property as the variable of an output: the value would go to the result of its
    /// `GET`, and its `SET` would not run.
    pub(super) fn refuse_property_output(&self, target: &SyntaxNode) -> Result<(), NativeError> {
        if self.property_name(&unparenthesized(target)).is_none() {
            return Ok(());
        }
        Err(self.unsupported(
            target,
            "an output connected to a property; assign it to the property after the call",
        ))
    }

    /// After the call: sets the length of each string whose bytes an in-out names
    /// (`after_text_bytes`), then copies each output's place to its variable, in the order of the callee's parameters
    /// (IEC §6.6.1.4). Every value is taken before the first variable is written, so that a value
    /// that does not fit its variable leaves them all as they were, and a variable that is itself
    /// an output of the instance changes no later copy (specification 06 §3.1).
    pub(super) fn copy_outputs(&mut self, mut outputs: Outputs) -> Result<(), NativeError> {
        for place in &outputs.written {
            self.after_text_bytes(place);
        }
        outputs.copies.sort_by_key(|copy| copy.position);
        let mut taken = Vec::with_capacity(outputs.copies.len());
        for (index, copy) in outputs.copies.iter().enumerate() {
            taken.push(self.take_output(copy, &outputs.copies[..index])?);
        }
        for (copy, taken) in outputs.copies.iter().zip(taken) {
            match taken {
                Taken::Scalar(value) => self.store_scalar(&copy.variable, &value),
                Taken::Place(output) => self.copy_place(&copy.variable, &output, &copy.target)?,
            }
        }
        Ok(())
    }

    /// The value of the output of `copy`, whose variable is written after those of `earlier`: in a
    /// temporary, but for one that is no scalar and that none of them can change, which stays where
    /// it lies.
    fn take_output(
        &mut self,
        copy: &OutputCopy,
        earlier: &[OutputCopy],
    ) -> Result<Taken, NativeError> {
        let output = &copy.output;
        if super::is_scalar(&self.info(output.ty).kind) {
            let value = self.load(output);
            let value = self.convert(&copy.target, &value, output.ty, copy.variable.ty)?;
            let value = self.narrowed_output(&copy.target, &copy.variable, value);
            return Ok(Taken::Scalar(self.bind(&value)));
        }
        if !earlier
            .iter()
            .any(|earlier| self.may_change(&earlier.variable, output))
        {
            return Ok(Taken::Place(output.clone()));
        }
        let value = self.zeroed(output.ty);
        self.copy_place(&value, output, &copy.target)?;
        Ok(Taken::Place(value))
    }

    /// Whether writing `variable` could change `output`: `variable` is reached through a reference,
    /// names the output, a part of it or a variable that holds it, or has an address that the
    /// output's may overlap (specification 44 §7.7). A function's or a method's output is a temporary
    /// of the caller, which no variable names.
    fn may_change(&self, variable: &Place, output: &Place) -> bool {
        let holds = |whole: &str, part: &str| {
            part.strip_prefix(whole)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
        };
        let root = variable.expr.split(['.', '[']).next().unwrap_or_default();
        let named = matches!(root, "w" | "me" | "mr" | "fr")
            || self
                .locals
                .iter()
                .any(|local| !local.is_ref && local.rust == root);
        output.expr.contains('.')
            && (!named
                || (variable.shares && output.shares)
                || holds(&variable.expr, &output.expr)
                || holds(&output.expr, &variable.expr))
    }
}
