//! The copy of a value that holds a function block or class instance: an instance, or a structure
//! or an array that holds one (specification 44 §6.2; docs/IEC_DECISIONS.md, "Copy of a function
//! block instance").

use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::{Lowerer, Place};
use crate::native::types::Ty;
use crate::native::NativeError;

impl Lowerer<'_, '_> {
    /// `place := value` for a place that holds an instance: every variable of `place`, the internal
    /// ones and a standard block's hidden state included, takes the value of the same variable of
    /// `value`, a variable of the place's type. The place stays an instance of its own.
    pub(super) fn store_instance(
        &mut self,
        place: &Place,
        value: &SyntaxNode,
    ) -> Result<(), NativeError> {
        let source = match value.kind() {
            SyntaxKind::NameRef
            | SyntaxKind::FieldExpr
            | SyntaxKind::IndexExpr
            | SyntaxKind::DerefExpr => {
                // A reference where its instance is wanted is that instance (DEV-031).
                let source = self.place(value)?;
                self.referenced_place(source)
            }
            // The result of a function or a method that is a structure or an array: the caller's
            // copy of it.
            SyntaxKind::CallExpr if !self.info(place.ty).kind.is_instance() => {
                self.call_aggregate(value, place.ty)?
            }
            _ => {
                return Err(self.unsupported(
                    value,
                    "an assignment of a value that holds a function block or class instance, \
                     from no variable",
                ));
            }
        };
        if source.ty != place.ty {
            return Err(self.unsupported(
                value,
                "an assignment of a value that holds a function block or class instance, from a \
                 variable of another type",
            ));
        }
        self.copy_place(place, &source, value)
    }

    /// The statement that copies the value `source` names to `destination`, two references to
    /// values of type `ty`: every variable as an assignment gives it, or, when the value holds an
    /// instance, every cell of it.
    pub(in crate::native) fn whole_copy(&self, ty: Ty, destination: &str, source: &str) -> String {
        let copy = if self.model.types.holds_instance(ty) {
            "Plain::copy_cells"
        } else {
            "Assign::assign"
        };
        format!("{copy}({destination}, {source});")
    }
}
