//! The variables of a body's own frame, its parameters, locals, temporaries and result
//! (specification 44 §6.4), and which of them something refers to (§7.3, "References to a call's
//! own variables"): those lie in the structure that the call's record names, in a debug image all
//! of them. A body is lowered once to learn them and, when there are any, once more with them
//! known (`emit::bodies::body`).

use smol_str::SmolStr;
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::super::types::{rust_field, Ty};
use super::{call, Lowerer};

/// A variable of the body's own frame: a parameter, a local, a temporary or the return value.
#[derive(Clone)]
pub(in crate::native) struct Local {
    pub(in crate::native) name: SmolStr,
    /// The Rust name.
    pub(in crate::native) rust: String,
    pub(in crate::native) ty: Ty,
    /// Whether the Rust name is a reference to the storage, as a `VAR_IN_OUT` parameter is.
    pub(in crate::native) is_ref: bool,
    /// Whether the variable is the call's own, which starts and ends with it: not the caller's, as
    /// a `VAR_IN_OUT` is, nor one that lies outside the frame, as a `VAR_STAT` does.
    pub(in crate::native) own: bool,
    /// Whether a write of the variable is shared (`Place::shares`).
    pub(in crate::native) shares: bool,
}

/// A variable of the frame's structure: its declared name, its field, its type and whether the
/// lists a reader browses leave it out (`{attribute 'hide'}`).
#[derive(Clone, Debug)]
pub(in crate::native) struct FrameVar {
    pub(in crate::native) name: SmolStr,
    pub(in crate::native) field: String,
    pub(in crate::native) ty: Ty,
    pub(in crate::native) hidden: bool,
}

/// The name of the variable that `node` names, or names a part of: `Recipe` for
/// `Recipe.Steps[i].Time`; `None` for a dereference, a call or `THIS`, which reach another
/// variable.
pub(super) fn root_name(node: &SyntaxNode) -> Option<SmolStr> {
    let mut root = node.clone();
    while matches!(
        root.kind(),
        SyntaxKind::IndexExpr | SyntaxKind::FieldExpr | SyntaxKind::ParenExpr
    ) {
        root = root.children().next()?;
    }
    (root.kind() == SyntaxKind::NameRef).then(|| SmolStr::new(call::ident(&root)))
}

impl Lowerer<'_, '_> {
    /// Declares a local of the frame at its type's zero value; `frame_init` gives it its starting
    /// value. A `hidden` one is left out of the debugger's list of the frame's variables.
    ///
    /// It lies in the frame's structure `fr` when something refers to it and in a debug image,
    /// whose kernel reads it there at a stop (specification 44 §13.2); otherwise it is a Rust
    /// local.
    pub(in crate::native) fn declare(&mut self, name: &SmolStr, ty: Ty, hidden: bool) -> String {
        let field = rust_field(name);
        let rust = if self.hooks || self.is_referred(name) {
            self.frame_vars.push(FrameVar {
                name: name.clone(),
                field: field.clone(),
                ty,
                hidden,
            });
            format!("fr.{field}")
        } else {
            let storage = self.info(ty).rust.clone();
            self.line(&format!(
                "let {field}: {storage} = <{storage} as Plain>::ZEROED;"
            ));
            field
        };
        self.locals.push(Local {
            name: name.clone(),
            rust: rust.clone(),
            ty,
            is_ref: false,
            own: true,
            shares: false,
        });
        rust
    }

    /// Names `rust`, a variable that lies outside the frame, `name` in the body: a `VAR_STAT`
    /// variable (specification 01 §3); `shares` as [`Place::shares`](super::Place).
    pub(in crate::native) fn bind_static(
        &mut self,
        name: &SmolStr,
        rust: String,
        ty: Ty,
        shares: bool,
    ) {
        self.locals.push(Local {
            name: name.clone(),
            rust,
            ty,
            is_ref: false,
            own: false,
            shares,
        });
    }

    /// Names the parameter `argument`, a reference to the caller's variable, `name` in the frame:
    /// a function's or a method's `VAR_IN_OUT` (IEC §6.6.1.2.2).
    pub(in crate::native) fn declare_reference(&mut self, name: &SmolStr, ty: Ty, argument: &str) {
        self.locals.push(Local {
            name: name.clone(),
            rust: argument.to_string(),
            ty,
            is_ref: true,
            own: false,
            shares: self.model.types.reference_shares(ty),
        });
    }

    /// Declares the output `name`, whose place in the caller is `argument`, and gives the Rust name
    /// of the variable the body writes and whether that is a reference: the caller's place, or,
    /// when something refers to the output, a variable of the frame that the body copies there as
    /// it returns (specification 44 §7.3).
    pub(in crate::native) fn declare_output(
        &mut self,
        name: &SmolStr,
        ty: Ty,
        hidden: bool,
        argument: &str,
    ) -> (String, bool) {
        if self.is_referred(name) {
            return (self.declare(name, ty, hidden), false);
        }
        self.locals.push(Local {
            name: name.clone(),
            rust: argument.to_string(),
            ty,
            is_ref: true,
            own: true,
            shares: false,
        });
        (argument.to_string(), true)
    }

    /// Whether the first lowering of the body found something that refers to its own variable
    /// `name`.
    pub(in crate::native) fn is_referred(&self, name: &str) -> bool {
        self.referred
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
    }

    /// Notes that something may refer to the variable `node` names, or names a part of, when it is
    /// the call's own: the body takes a reference to it here, or hands it by reference to a POU
    /// that may take one (specification 44 §7.3, "Which variables these are").
    pub(super) fn note_referred(&mut self, node: &SyntaxNode) {
        if let Some(name) = root_name(node) {
            self.note_own(&name);
        }
    }

    /// Notes that something may refer to the variable `name`, as [`Self::note_referred`] does.
    pub(in crate::native) fn note_own(&mut self, name: &str) {
        let own = self
            .locals
            .iter()
            .rev()
            .find(|local| local.name.eq_ignore_ascii_case(name))
            .filter(|local| local.own)
            .map(|local| local.name.clone());
        self.refers.extend(own);
    }
}
