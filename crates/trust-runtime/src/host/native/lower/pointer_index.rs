//! A pointer indexed, and the pointer to an element (specification 02 §4.2, specification 44
//! §7.3): `p[i]` is the value `i` places of `SIZEOF(T)` bytes on from the one the pointer `p`
//! points at, or back from it, within the whole object it reaches (`lib::pointer_index`);
//! `ADR(p[i])` is that pointer; and `ADR(a[k])` points at the element `k` of an array and reaches
//! the whole array (`lib::reach`).

use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::super::types::{Elem, Kind, Ty};
use super::super::NativeError;
use super::{Lowerer, Place};

impl Lowerer<'_, '_> {
    /// The type `base` points to when it is a `POINTER TO`; `None` for any other value, which an
    /// index takes as an array, a string or a reference to one.
    fn pointer_target(&mut self, base: &SyntaxNode) -> Result<Option<Ty>, NativeError> {
        let ty = self.type_of(base)?;
        Ok(match self.info(ty).kind {
            Kind::Ref {
                target,
                pointer: true,
            } => Some(target),
            _ => None,
        })
    }

    /// `pointer[i]` as a place: the value `i` places on from the one `base`, a `POINTER TO`, points
    /// at, or back from it, dereferenced as `^` dereferences it (§7.3): a `NULL` pointer ends the
    /// scan with `NullReference`, and an index outside the object the pointer reaches with
    /// `IndexOutOfBounds`, before any read or write. `None` when `base` is no pointer.
    pub(super) fn pointer_index_place(
        &mut self,
        base: &SyntaxNode,
        indices: &[SyntaxNode],
    ) -> Result<Option<Place>, NativeError> {
        let Some(target) = self.pointer_target(base)? else {
            return Ok(None);
        };
        let moved = self.moved_pointer(base, indices, target)?;
        Ok(Some(self.dereference(&moved, target)))
    }

    /// `ADR(p[i])`: the pointer `p` moved on by `i`, which reaches the same object as `p` does
    /// (§7.3). `None` when `variable` indexes no pointer, and when the pointer is bound to a
    /// type other than the one `p` points to, which takes the element as a place and its own bytes.
    pub(super) fn moved_element_pointer(
        &mut self,
        variable: &SyntaxNode,
        target: Option<Ty>,
    ) -> Result<Option<String>, NativeError> {
        if variable.kind() != SyntaxKind::IndexExpr {
            return Ok(None);
        }
        let mut children = variable.children();
        let Some(base) = children.next() else {
            return Ok(None);
        };
        let Some(pointed) = self.pointer_target(&base)? else {
            return Ok(None);
        };
        if target.is_some_and(|target| target != pointed) {
            return Ok(None);
        }
        let indices: Vec<SyntaxNode> = children.collect();
        self.moved_pointer(&base, &indices, pointed).map(Some)
    }

    /// The pointer `reference`, which `ADR` took to an element of `array`, a plain array or the view
    /// of an array of variable length, as one that reaches the whole array (§7.3).
    pub(super) fn reaching_whole_array(&mut self, reference: &str, array: &Place) -> String {
        let whole = if matches!(self.info(array.ty).kind, Kind::Open { .. }) {
            format!(
                "w.areas.refer_elements(cx, {}.elements(), abi::RefValue::POINTER)?",
                array.expr
            )
        } else {
            format!(
                "w.areas.refer(cx, {}, abi::RefValue::POINTER)?",
                array.reference()
            )
        };
        let whole = self.bind(&whole);
        self.bind(&format!("lib::reach({reference}, {whole})"))
    }

    /// The pointer `base` moved on by its one index, to values of type `target`, in a temporary
    /// (`lib::pointer_index`).
    fn moved_pointer(
        &mut self,
        base: &SyntaxNode,
        indices: &[SyntaxNode],
        target: Ty,
    ) -> Result<String, NativeError> {
        let [index] = indices else {
            return Err(self.unsupported(base, "a pointer indexed by other than one index"));
        };
        if matches!(self.info(target).kind, Kind::Open { .. }) {
            return Err(self.unsupported(base, "an index of a pointer to an open array"));
        }
        let pointer = self.reference(base)?;
        let lint = self.model.types.elem(Elem::LInt);
        let index = self.scalar_to(index, lint)?;
        let size = self.info(target).size;
        Ok(self.bind(&format!(
            "lib::pointer_index(cx, {pointer}, {index}, {size})?"
        )))
    }
}
