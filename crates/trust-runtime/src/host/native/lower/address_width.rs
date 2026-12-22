//! The address-width integers `__XINT`, `__UXINT` and `__XWORD` (specification 02 §1, "Address-Width
//! Integers"; specification 44 §6.2). The native compiler holds them as `LINT`, `ULINT` and `LWORD`
//! on every target, in 8 bytes, and the generated code is the same for every target. A value of one
//! of them is made in a few places, and the lowering gives each place the library's check of the
//! type (`lib::address_int`, `lib::address_uint`, `lib::address_bits` and the bit functions of
//! `trust_plc_lib::address_width`), which decides by the width of the target the code is compiled
//! for: on a 64-bit target each check leaves its value as it is, on a 32-bit target it keeps the
//! value within 32 bits.
//!
//! - An operator's result, an assignment, an argument, an output copied to its variable, a literal
//!   and a loop's bounds and steps are checked as the type they become (`narrowed_value`,
//!   `address_result`, `address_literal`).
//! - An explicit conversion into the type converts as the 64-bit type does and then goes into 32
//!   bits as a conversion into `DINT`, `UDINT` or `DWORD` does (`address_conversion`).
//! - `NOT`, `SHL`, `SHR`, `ROL` and `ROR` of a `__XWORD` work in the address width
//!   (`complement`, `shifted`).
//!
//! trust-hir types the result of an operator as the 64-bit type, so which of the three a value is
//! comes from its operands (`address_width_of`). A value that is no more than 32 bits wide, or a
//! literal that is within them, needs no check on any target and gets none.

use trust_hir::{ReferenceSpelling, Symbol, SymbolKind, Type, TypeId};
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::effects::operator;
use super::expr::untyped_arithmetic;
use super::literal::{signed_literal, Literal};
use super::{call, Lowerer, Place};
use crate::native::types::{Elem, Ty};
use crate::native::NativeError;
use crate::stdlib::conversions::ConversionProfile;

/// Which of CODESYS's integers as wide as an address a value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AddressWidth {
    /// `__XINT`, held as an `LINT`.
    Int,
    /// `__UXINT`, held as a `ULINT`.
    UInt,
    /// `__XWORD`, held as an `LWORD`.
    Bits,
}

impl AddressWidth {
    /// The 64-bit element that holds a value of the type on every target.
    pub(super) fn elem(self) -> Elem {
        match self {
            Self::Int => Elem::LInt,
            Self::UInt => Elem::ULInt,
            Self::Bits => Elem::LWord,
        }
    }

    /// Whether every value of the element `source` lies within 32 bits of the type, so that a
    /// value of `source` needs no check on any target.
    fn holds_every(self, source: Elem) -> bool {
        match self {
            Self::Int => matches!(
                source,
                Elem::Bool | Elem::SInt | Elem::Int | Elem::DInt | Elem::USInt | Elem::UInt
            ),
            Self::UInt => matches!(source, Elem::Bool | Elem::USInt | Elem::UInt | Elem::UDInt),
            Self::Bits => matches!(source, Elem::Bool | Elem::Byte | Elem::Word | Elem::DWord),
        }
    }

    /// Whether the integer `value` lies within 32 bits of the type.
    fn holds(self, value: i128) -> bool {
        match self {
            Self::Int => (i128::from(i32::MIN)..=i128::from(i32::MAX)).contains(&value),
            Self::UInt | Self::Bits => (0..=i128::from(u32::MAX)).contains(&value),
        }
    }
}

/// The address-width type that the registry type `id` is or stands for, as `lookup` finds the
/// types of the table `id` belongs to: `__XINT`, `__UXINT` or `__XWORD` itself, an alias of one of
/// them, or a `REFERENCE TO` one, whose value is the value of the variable it names.
fn address_width_in<'t>(
    lookup: impl Fn(TypeId) -> Option<&'t Type>,
    id: TypeId,
) -> Option<AddressWidth> {
    let mut current = id;
    // An alias chain is as long as the project's declarations; a cycle stops at the bound.
    for _ in 0..64 {
        match current {
            TypeId::XINT => return Some(AddressWidth::Int),
            TypeId::UXINT => return Some(AddressWidth::UInt),
            TypeId::XWORD => return Some(AddressWidth::Bits),
            _ => {}
        }
        match lookup(current)? {
            Type::Alias { target, .. }
            | Type::Reference {
                target,
                spelling: ReferenceSpelling::ReferenceTo,
            } => current = *target,
            _ => return None,
        }
    }
    None
}

/// The address-width type that the conversion function `name`, in capitals, converts into:
/// `TO___XINT`, `LINT_TO___XINT`, `DWORD_TO___XWORD`.
fn conversion_target(name: &str) -> Option<AddressWidth> {
    if name.ends_with("TO___XINT") {
        Some(AddressWidth::Int)
    } else if name.ends_with("TO___UXINT") {
        Some(AddressWidth::UInt)
    } else if name.ends_with("TO___XWORD") {
        Some(AddressWidth::Bits)
    } else {
        None
    }
}

impl Lowerer<'_, '_> {
    /// Which of the three the value of the expression `node` is, `None` for any other value. The
    /// type trust-hir gave a name, a member, an element, a dereference or a call tells it; an
    /// operator's result, which trust-hir types as the 64-bit type, is of the type of its operands
    /// when they are all of one type, an untyped literal taking the type of the others.
    pub(super) fn address_width_of(&mut self, node: &SyntaxNode) -> Option<AddressWidth> {
        match node.kind() {
            SyntaxKind::ParenExpr => self.address_width_of(&node.children().next()?),
            SyntaxKind::UnaryExpr => match operator(node)? {
                SyntaxKind::Minus | SyntaxKind::Plus | SyntaxKind::KwNot => {
                    self.address_width_of(&node.children().next()?)
                }
                _ => None,
            },
            SyntaxKind::BinaryExpr => match operator(node)? {
                SyntaxKind::Plus
                | SyntaxKind::Minus
                | SyntaxKind::Star
                | SyntaxKind::Slash
                | SyntaxKind::KwMod
                | SyntaxKind::Power
                | SyntaxKind::KwAnd
                | SyntaxKind::Ampersand
                | SyntaxKind::KwOr
                | SyntaxKind::KwXor => {
                    let operands: Vec<SyntaxNode> = node.children().collect();
                    self.address_width_of_operands(&operands)
                }
                _ => None,
            },
            SyntaxKind::CallExpr => self.address_width_of_call(node),
            _ => self.hir_address_width(node),
        }
    }

    /// The type that trust-hir gave `node` is one of the three, an alias or a `REFERENCE TO` one
    /// followed.
    fn hir_address_width(&self, node: &SyntaxNode) -> Option<AddressWidth> {
        let id = self.src.type_of(node)?;
        let symbols = &self.src.analysis.symbols;
        address_width_in(|id| symbols.type_by_id(id), id)
    }

    /// The type that the project's registry gave the parameter or the variable of registry type
    /// `id`.
    pub(super) fn address_width_of_registry(&self, id: TypeId) -> Option<AddressWidth> {
        let registry = self.model.types.registry();
        address_width_in(|id| registry.get(id), id)
    }

    /// The one type of `operands`: one is of it, and every other is of it too, an untyped literal,
    /// or a type of at most 32 bits that it holds whole (`DINT` with an `__XINT`).
    fn address_width_of_operands(&mut self, operands: &[SyntaxNode]) -> Option<AddressWidth> {
        let mut found = None;
        let mut others = Vec::new();
        for operand in operands {
            match self.address_width_of(operand) {
                Some(class) if found.is_none_or(|known| known == class) => found = Some(class),
                Some(_) => return None,
                None => others.push(operand),
            }
        }
        let class = found?;
        others
            .into_iter()
            .all(|operand| {
                untyped_arithmetic(operand, false) || self.holds_whole_type(class, operand)
            })
            .then_some(class)
    }

    /// Whether the expression `node` is of a type of at most 32 bits that `class` holds whole.
    fn holds_whole_type(&mut self, class: AddressWidth, node: &SyntaxNode) -> bool {
        self.type_of(node)
            .ok()
            .and_then(|own| self.info(own).scalar())
            .is_some_and(|elem| class.holds_every(elem))
    }

    /// The type of a call: the type trust-hir gave it, or for a standard function that computes in
    /// the type of its inputs, the type its inputs are of (trust-hir gives such a result the 64-bit
    /// type).
    fn address_width_of_call(&mut self, node: &SyntaxNode) -> Option<AddressWidth> {
        if let Some(class) = self.hir_address_width(node) {
            return Some(class);
        }
        let callee = node.children().next()?;
        let name = call::ident(&callee).to_ascii_uppercase();
        let values: Vec<SyntaxNode> = call::arguments(node)
            .into_iter()
            .filter(|arg| !arg.output)
            .map(|arg| arg.value)
            .collect();
        match name.as_str() {
            "ADD" | "SUB" | "MUL" | "DIV" | "MOD" | "ABS" | "MAX" | "MIN" | "LIMIT" | "MOVE"
            | "AND" | "OR" | "XOR" | "NOT" => self.address_width_of_operands(&values),
            "SHL" | "SHR" | "ROL" | "ROR" => self.address_width_of_operands(values.get(..1)?),
            "SEL" | "MUX" => self.address_width_of_operands(values.get(1..)?),
            _ => None,
        }
    }

    /// The POU that holds `node`: the symbol declared at the name of its nearest enclosing
    /// declaration that has one.
    fn enclosing_pou(&self, node: &SyntaxNode) -> Option<&Symbol> {
        let symbols = &self.src.analysis.symbols;
        node.ancestors().find_map(|ancestor| {
            let name = ancestor
                .children()
                .find(|child| child.kind() == SyntaxKind::Name)?;
            let token = name
                .descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .find(|token| token.kind() == SyntaxKind::Ident)?;
            symbols
                .iter()
                .find(|symbol| symbol.origin.is_none() && symbol.range == token.text_range())
        })
    }

    /// The type of the variable `name` as the POU that holds `node` declares it: trust-hir types an
    /// expression, and a `FOR` loop's control variable is none.
    fn address_width_of_name(&self, node: &SyntaxNode, name: &str) -> Option<AddressWidth> {
        let symbols = &self.src.analysis.symbols;
        let scope = symbols.scope_for_owner(self.enclosing_pou(node)?.id)?;
        let symbol = symbols.get(symbols.resolve(name, scope)?)?;
        address_width_in(|id| symbols.type_by_id(id), symbol.type_id)
    }

    /// The type that the function or the method that holds `node` returns.
    pub(super) fn address_width_of_return(&self, node: &SyntaxNode) -> Option<AddressWidth> {
        let symbols = &self.src.analysis.symbols;
        let return_type = match &self.enclosing_pou(node)?.kind {
            SymbolKind::Function { return_type, .. } => *return_type,
            SymbolKind::Method {
                return_type: Some(return_type),
                ..
            } => *return_type,
            _ => return None,
        };
        address_width_in(|id| symbols.type_by_id(id), return_type)
    }

    /// The type of the control variable `control` of a `FOR` loop, of the integer element `elem`.
    pub(super) fn loop_address_width(
        &self,
        control: &SyntaxNode,
        elem: Elem,
    ) -> Option<AddressWidth> {
        self.address_width_of_name(control, &call::ident(control))
            .filter(|class| class.elem() == elem)
    }

    /// A bound or the step `node` of a `FOR` loop, a Rust value of the control variable's type `ty`,
    /// which has the address-width type `class` when it is `Some`.
    pub(super) fn scalar_to_loop(
        &mut self,
        node: &SyntaxNode,
        ty: Ty,
        class: Option<AddressWidth>,
    ) -> Result<String, NativeError> {
        let scalar = self.scalar_to(node, ty)?;
        Ok(match class {
            Some(class) => self.narrowed_value(class, node, ty, scalar),
            None => scalar,
        })
    }

    /// The control variable `current` of a `FOR` loop advanced by `step`: an increment that leaves
    /// its type is a fault, not a wrapped value (specification 10 §5.3), and a variable of an
    /// address-width type `class` has the range of that type.
    pub(super) fn loop_sum(
        &mut self,
        class: Option<AddressWidth>,
        current: &str,
        step: &str,
    ) -> String {
        let sum = format!("lib::add(cx, {current}, {step})?");
        match class {
            Some(class) => {
                let sum = self.bind(&sum);
                self.narrowed(class, &sum)
            }
            None => sum,
        }
    }

    /// `value`, a Rust value of the 64-bit type that holds `class`, as a value of `class`: itself
    /// when it lies in the type, else an `Overflow` for an `__XINT` and a `__UXINT`, and the
    /// low-order bits for a `__XWORD`.
    pub(super) fn narrowed(&mut self, class: AddressWidth, value: &str) -> String {
        match class {
            AddressWidth::Int => self.bind(&format!("lib::address_int(cx, {value})?")),
            AddressWidth::UInt => self.bind(&format!("lib::address_uint(cx, {value})?")),
            AddressWidth::Bits => format!("lib::address_bits({value})"),
        }
    }

    /// `scalar`, the Rust value of the expression `node` converted to the type `ty` of the variable
    /// or the parameter that takes it, as a value of the address-width type `class` of that
    /// variable: unchanged when `node` is of that type already, or lies within 32 bits whatever it
    /// is (a value of a type of at most 32 bits that the type holds, a literal within them).
    pub(super) fn narrowed_value(
        &mut self,
        class: AddressWidth,
        node: &SyntaxNode,
        ty: Ty,
        scalar: String,
    ) -> String {
        if self.address_width_of(node) == Some(class) || self.inside_every_target(class, node, ty) {
            return scalar;
        }
        self.narrowed(class, &scalar)
    }

    /// Whether the expression `node` holds only values that `class` holds on every target.
    fn inside_every_target(&mut self, class: AddressWidth, node: &SyntaxNode, ty: Ty) -> bool {
        // Arithmetic of untyped literals is computed in the type of where it goes, so its own
        // type tells nothing; a literal is known.
        if untyped_arithmetic(node, false) {
            return (node.kind() == SyntaxKind::Literal || signed_literal(node))
                && matches!(
                    self.literal_value(node, ty),
                    Ok(Literal::Int(value)) if class.holds(value)
                );
        }
        self.holds_whole_type(class, node)
    }

    /// Stores the value of `value` into `place` as `store` does, as a value of the address-width
    /// type `class` of the variable the place is, when it is one (`None` otherwise, or when the
    /// place is no such scalar).
    pub(super) fn store_narrowed(
        &mut self,
        place: &Place,
        value: &SyntaxNode,
        class: Option<AddressWidth>,
    ) -> Result<(), NativeError> {
        let Some(class) = class.filter(|class| {
            self.info(place.ty).scalar() == Some(class.elem()) && !place.is_overlap_region()
        }) else {
            return self.store(place, value);
        };
        let scalar = self.scalar_to(value, place.ty)?;
        let scalar = self.narrowed_value(class, value, place.ty, scalar);
        self.store_scalar(place, &scalar);
        Ok(())
    }

    /// The argument `node` of a parameter of registry type `type_id`, a Rust value of the type `ty`
    /// of the parameter, checked as the parameter's type when that is an address-width one.
    pub(super) fn scalar_to_input(
        &mut self,
        node: &SyntaxNode,
        ty: Ty,
        type_id: TypeId,
    ) -> Result<String, NativeError> {
        let scalar = self.scalar_to(node, ty)?;
        match self
            .address_width_of_registry(type_id)
            .filter(|class| self.info(ty).scalar() == Some(class.elem()))
        {
            Some(class) => Ok(self.narrowed_value(class, node, ty, scalar)),
            None => Ok(scalar),
        }
    }

    /// `value`, the output of a call as the type `destination` of the variable `target` that takes
    /// it, checked as the variable's type when that is an address-width one.
    pub(super) fn narrowed_output(
        &mut self,
        target: &SyntaxNode,
        destination: &Place,
        value: String,
    ) -> String {
        match self
            .address_width_of(target)
            .filter(|class| self.info(destination.ty).scalar() == Some(class.elem()))
        {
            Some(class) => self.narrowed(class, &value),
            None => value,
        }
    }

    /// `value`, the result of the operator `node` in a Rust value of type `ty`, as a value of the
    /// type the operator's operands are of, when that is an address-width one: an arithmetic result
    /// that leaves the type is an `Overflow` for an `__XINT` and a `__UXINT` (specification 05
    /// §3), and a `__XWORD` keeps its low-order bits.
    pub(super) fn address_result(&mut self, node: &SyntaxNode, ty: Ty, value: String) -> String {
        let arithmetic = match node.kind() {
            SyntaxKind::BinaryExpr => matches!(
                operator(node),
                Some(
                    SyntaxKind::Plus
                        | SyntaxKind::Minus
                        | SyntaxKind::Star
                        | SyntaxKind::Slash
                        | SyntaxKind::KwMod
                        | SyntaxKind::Power
                )
            ),
            SyntaxKind::UnaryExpr => operator(node) == Some(SyntaxKind::Minus),
            _ => false,
        };
        match self
            .address_width_of(node)
            .filter(|class| arithmetic && self.info(ty).scalar() == Some(class.elem()))
        {
            Some(class) => self.narrowed(class, &value),
            None => value,
        }
    }

    /// `value`, the result of the standard function whose inputs are `operands`, in a Rust value
    /// of type `ty`, as `address_result` checks an operator's result.
    pub(super) fn address_function_result(
        &mut self,
        operands: &[Option<SyntaxNode>],
        ty: Ty,
        value: String,
    ) -> String {
        let operands: Vec<SyntaxNode> = operands.iter().flatten().cloned().collect();
        match self
            .address_width_of_operands(&operands)
            .filter(|class| self.info(ty).scalar() == Some(class.elem()))
        {
            Some(class) => self.narrowed(class, &value),
            None => value,
        }
    }

    /// The literal `text` of the integer `value`, given in the Rust type of `elem`: as a value of
    /// the address-width type that trust-hir gave the literal `node`, when it has one and `value`
    /// lies outside 32 bits (a literal within them is of every target's type).
    pub(super) fn address_literal(
        &mut self,
        node: &SyntaxNode,
        elem: Elem,
        value: i128,
        text: String,
    ) -> String {
        match self
            .hir_address_width(node)
            .filter(|class| class.elem() == elem && !class.holds(value))
        {
            Some(class) => self.narrowed(class, &text),
            None => text,
        }
    }

    /// The result `converted` of the conversion function `name`, in capitals, of the expression
    /// `value`, which has the element `source`: when the function converts into an address-width
    /// type, `converted` is what the 64-bit type's conversion gives, and on a 32-bit target it goes
    /// into 32 bits as a conversion into `DINT`, `UDINT` or `DWORD` does (specification 07 §2.11).
    /// A value converted by the IEC rules from a number outside 32 bits is an `Overflow`; by the
    /// CODESYS rules, and from a bit string by any rules, it keeps its low-order bits, and a
    /// `__XWORD` keeps them by every rule.
    pub(super) fn address_conversion(
        &mut self,
        name: &str,
        value: &SyntaxNode,
        source: Elem,
        converted: String,
    ) -> String {
        let Some(class) = conversion_target(name) else {
            return converted;
        };
        if self.address_width_of(value) == Some(class) || class.holds_every(source) {
            return converted;
        }
        let cut = self.model.conversions() == ConversionProfile::Codesys || source.is_bits();
        match class {
            AddressWidth::Int if cut => format!("lib::address_int_cut(({converted}) as u64)"),
            AddressWidth::UInt if cut => format!("lib::address_bits({converted})"),
            _ => self.narrowed(class, &converted),
        }
    }
}

/// `NOT value` in Rust, `value` a Rust value of the bit string or the integer that the operand of
/// `NOT` is, of the type `class`: the complement within the address width for a `__XWORD` and a
/// `__UXINT`. That of an `__XINT`, `-1 - value`, lies in its range.
pub(super) fn complement(class: Option<AddressWidth>, value: &str) -> String {
    match class {
        Some(AddressWidth::Bits | AddressWidth::UInt) => format!("lib::address_not({value})"),
        Some(AddressWidth::Int) | None => format!("(!{value})"),
    }
}

/// `SHL`, `SHR`, `ROL` or `ROR`, `name` in capitals, in Rust: of `value`, a Rust value of `elem`
/// of the type `class`, by the `u64` `count`. An integer's bits move within its width, and within
/// the address width for an address-width type; `SHR` of a signed integer fills with its sign
/// (specification 07 §4).
pub(super) fn shifted(
    name: &str,
    elem: Elem,
    class: Option<AddressWidth>,
    value: &str,
    count: &str,
) -> String {
    let function = name.to_ascii_lowercase();
    if elem.is_signed() && name == "SHR" {
        return format!("lib::shr_signed({value}, {count})");
    }
    match class {
        Some(AddressWidth::Int) => {
            format!("lib::address_int_cut(lib::address_{function}(({value}) as u64, {count}))")
        }
        Some(AddressWidth::UInt | AddressWidth::Bits) => {
            format!("lib::address_{function}({value}, {count})")
        }
        None => match elem {
            Elem::SInt => format!("(lib::{function}(({value}) as u8, {count}) as i8)"),
            Elem::Int => format!("(lib::{function}(({value}) as u16, {count}) as i16)"),
            Elem::DInt => format!("(lib::{function}(({value}) as u32, {count}) as i32)"),
            Elem::LInt => format!("(lib::{function}(({value}) as u64, {count}) as i64)"),
            _ => format!("lib::{function}({value}, {count})"),
        },
    }
}
