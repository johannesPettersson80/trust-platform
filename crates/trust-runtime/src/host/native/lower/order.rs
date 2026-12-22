//! The order in which a statement reads its variables (specification 05 §3, rule 3; specification
//! 06 §3.1; specification 44 §6.5). The Rust of an expression reads a variable where the operation
//! that uses it stands, which is after the calls that its later operands make. Code of Structured
//! Text can change any variable it reaches, so a variable named before the last such call of its
//! statement is read into a temporary where the statement names it.

use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::strings::MAX_TEXT;
use super::text::Text;
use super::{call, Lowerer, Place};
use crate::native::front;

impl Lowerer<'_, '_> {
    /// Where the last code of Structured Text that `node` runs itself starts in the source: a call
    /// of a function, a method or a block, or a property's `GET`. The statements that `node` holds,
    /// as an `IF` does, are not its own; `None` when it runs no such code.
    pub(super) fn last_code_of(&self, node: &SyntaxNode) -> Option<u32> {
        node.children()
            .filter(|child| !front::is_statement(child.kind()))
            .filter_map(|child| {
                let own = self
                    .runs_code(&child)
                    .then(|| u32::from(child.text_range().start()));
                own.max(self.last_code_of(&child))
            })
            .max()
    }

    /// Whether `node` itself, not a part of it, runs code of Structured Text. A standard function
    /// runs none: no symbol of the project has its name.
    fn runs_code(&self, node: &SyntaxNode) -> bool {
        match node.kind() {
            SyntaxKind::CallExpr => node.children().next().is_none_or(|callee| {
                callee.kind() != SyntaxKind::NameRef
                    || self.src.symbol_of(&callee).is_some()
                    || self.model.function(&call::ident(&callee)).is_some()
            }),
            SyntaxKind::NameRef | SyntaxKind::FieldExpr => self.property_name(node).is_some(),
            _ => false,
        }
    }

    /// Whether the statement runs code of Structured Text after it has read `node`.
    fn code_follows(&self, node: &SyntaxNode) -> bool {
        self.last_code
            .is_some_and(|start| u32::from(node.text_range().end()) <= start)
    }

    /// `value`, the Rust that reads the scalar or the reference `node` names, read here when code
    /// that follows could change it.
    pub(super) fn read_here(&mut self, node: &SyntaxNode, value: String) -> String {
        if self.code_follows(node) {
            self.bind(&value)
        } else {
            value
        }
    }

    /// The text `parts` that `node` names, copied here when code that follows could change it.
    pub(super) fn text_here(&mut self, node: &SyntaxNode, parts: Vec<Text>) -> Vec<Text> {
        if !self.code_follows(node) {
            return parts;
        }
        let capacity = parts
            .iter()
            .map(Text::capacity)
            .fold(0u32, u32::saturating_add)
            .min(MAX_TEXT);
        let wide = parts.iter().any(Text::is_wide);
        let reference = self.text_temp(&parts, capacity);
        vec![if wide {
            Text::WStr {
                reference,
                capacity,
            }
        } else {
            Text::Str {
                reference,
                capacity,
            }
        }]
    }

    /// The structure or the array in `place` that `node` names, copied here when code that follows
    /// could change it.
    pub(super) fn aggregate_here(&mut self, node: &SyntaxNode, place: Place) -> Place {
        if !self.code_follows(node) {
            return place;
        }
        let storage = self.info(place.ty).rust.clone();
        let temp = self.temp();
        self.line(&format!(
            "let {temp}: {storage} = <{storage} as Plain>::ZEROED;"
        ));
        self.line(&format!("Assign::assign(&{temp}, {});", place.reference()));
        Place {
            expr: temp,
            ty: place.ty,
            is_ref: false,
        }
    }
}
