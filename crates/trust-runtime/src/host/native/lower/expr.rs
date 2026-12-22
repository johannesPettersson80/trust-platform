//! Expressions (IEC §7.3.2; specification 05; specification 44 §6.5, §6.6): names, operators and
//! their checks, and the implicit conversions of an assignment or an operand; literals are
//! lowered in `literal`, texts in `text`.

use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::address_width::complement;
use super::literal::{signed_literal, Literal};
use super::{is_scalar, unparenthesized, Lowerer, Place};
use crate::native::types::{Elem, Kind, Ty};
use crate::native::NativeError;

/// The rank of a scalar type among the types an operand may widen to (IEC §6.4.2, Table 11's
/// implicit conversions): a wider type of the same family ranks higher.
fn rank(elem: Elem) -> Option<(u8, u32)> {
    let family = if elem.is_signed() {
        0
    } else if elem.is_unsigned() {
        1
    } else if elem.is_real() {
        2
    } else if elem.is_bits() {
        3
    } else if elem.is_duration() {
        4
    } else {
        return None;
    };
    Some((family, elem.size()))
}

impl Lowerer<'_, '_> {
    /// The scalar value of `node` as a Rust value of the type trust-hir gave it.
    pub(super) fn scalar(&mut self, node: &SyntaxNode) -> Result<String, NativeError> {
        let ty = self.type_of(node)?;
        self.scalar_typed(node, ty)
    }

    /// The scalar value of `node` converted to `target`, as an assignment, an argument or an
    /// operand converts it.
    pub(super) fn scalar_to(
        &mut self,
        node: &SyntaxNode,
        target: Ty,
    ) -> Result<String, NativeError> {
        // A literal, also one with a sign (`-273.15`), takes the type of where it goes, as the
        // runtime lowers it.
        if (node.kind() == SyntaxKind::Literal || signed_literal(node))
            && is_scalar(&self.info(target).kind)
        {
            let Some(own) = self.literal_beyond(node, target)? else {
                return self.literal(node, target);
            };
            let value = self.literal(node, own)?;
            return self.convert(node, &value, own, target);
        }
        // Arithmetic of untyped literals alone is computed in the type of where it goes, as each of
        // its literals would be (specification 05 §5.2.1): `(16 * 45 + 1) / 2` given to an `INT`
        // is 360, never an overflow of the smallest type of 16.
        if let Some(elem) = self.info(target).scalar()
            && (elem.is_integer() || elem.is_real())
            && untyped_arithmetic(node, elem.is_real())
        {
            return self.scalar_typed(node, target);
        }
        let ty = self.type_of(node)?;
        // Under the CODESYS profile a reference where its value is wanted is that value
        // (docs/IEC_DEVIATIONS.md DEV-031).
        if let Kind::Ref {
            target: referenced,
            pointer: false,
        } = self.info(ty).kind
            && !matches!(self.info(target).kind, Kind::Ref { .. })
            && is_scalar(&self.info(referenced).kind)
        {
            let reference = self.reference(node)?;
            let variable = self.dereference(&reference, referenced);
            let value = self.load(&variable);
            let value = self.read_here(node, value);
            return self.convert(node, &value, referenced, target);
        }
        let value = self.scalar_typed(node, ty)?;
        self.convert(node, &value, ty, target)
    }

    fn scalar_typed(&mut self, node: &SyntaxNode, ty: Ty) -> Result<String, NativeError> {
        if !is_scalar(&self.info(ty).kind) {
            return Err(
                self.unsupported(node, "a value that is no scalar where a scalar is needed")
            );
        }
        match node.kind() {
            // The parenthesis has its inner expression's type, or the type of where untyped
            // literal arithmetic goes.
            SyntaxKind::ParenExpr => match node.children().next() {
                Some(inner) => self.scalar_to(&inner, ty),
                None => Err(self.unsupported(node, "an empty parenthesis")),
            },
            SyntaxKind::Literal => self.literal(node, ty),
            SyntaxKind::NameRef => {
                if let Some(value) = self.enum_value(node, ty) {
                    return Ok(value);
                }
                let place = self.place(node)?;
                let value = self.load(&place);
                Ok(self.read_here(node, value))
            }
            SyntaxKind::FieldExpr | SyntaxKind::IndexExpr => {
                if let Some(value) = self.enum_value(node, ty) {
                    return Ok(value);
                }
                if let Some((base, access)) = self.partial_access(node) {
                    return self.partial_read(node, &base, access, ty);
                }
                if let Some(value) = self.string_element(node)? {
                    return Ok(value);
                }
                let place = self.place(node)?;
                let value = self.load(&place);
                Ok(self.read_here(node, value))
            }
            SyntaxKind::DerefExpr => {
                let place = self.place(node)?;
                let value = self.load(&place);
                Ok(self.read_here(node, value))
            }
            SyntaxKind::BinaryExpr => {
                let value = self.binary(node, ty)?;
                Ok(self.address_result(node, ty, value))
            }
            SyntaxKind::UnaryExpr => {
                let value = self.unary(node, ty)?;
                Ok(self.address_result(node, ty, value))
            }
            SyntaxKind::CallExpr => self.call_scalar(node, ty),
            SyntaxKind::SizeOfExpr => self.size_of(node, ty),
            other => Err(self.unsupported(node, format!("the expression {other:?}"))),
        }
    }

    /// `SIZEOF(operand)` (specification 29 §1): the byte count of the type trust-hir resolved its
    /// operand to, a constant of the target the program is built for, as a value of `ty`. An
    /// address takes 4 bytes on a 32-bit target and 8 on a 64-bit one: where the two counts differ,
    /// the code chooses by the target it is compiled for, so that one text serves every target
    /// (specification 48 RU-39).
    fn size_of(&mut self, node: &SyntaxNode, ty: Ty) -> Result<String, NativeError> {
        let Some(operand) = node
            .children()
            .find(|child| child.kind() == SyntaxKind::TypeRef || child.kind().is_expression_node())
        else {
            return Err(self.unsupported(node, "SIZEOF without an operand"));
        };
        let Some(hir) = self.src.type_of(&operand) else {
            return Err(self.unsupported(node, "SIZEOF of an operand without a type"));
        };
        let symbols = self.src.analysis.symbols.clone();
        let narrow = self.model.types.size_of_hir(&symbols, hir, 4)?;
        let wide = self.model.types.size_of_hir(&symbols, hir, 8)?;
        let Some(elem) = self.info(ty).scalar() else {
            return Err(self.unsupported(node, "SIZEOF as a value that is no scalar"));
        };
        let narrow = self.size_value(node, narrow, elem)?;
        let wide = self.size_value(node, wide, elem)?;
        if narrow == wide {
            return Ok(wide);
        }
        Ok(format!(
            "(if cfg!(target_pointer_width = \"64\") {{ {wide} }} else {{ {narrow} }})"
        ))
    }

    /// The literal of `bytes` as a value of the integer type `elem`, which must hold it.
    fn size_value(&self, node: &SyntaxNode, bytes: u64, elem: Elem) -> Result<String, NativeError> {
        let fits = match elem.rust() {
            "i8" => i8::try_from(bytes).is_ok(),
            "i16" => i16::try_from(bytes).is_ok(),
            "i32" => i32::try_from(bytes).is_ok(),
            "i64" => i64::try_from(bytes).is_ok(),
            "u8" => u8::try_from(bytes).is_ok(),
            "u16" => u16::try_from(bytes).is_ok(),
            "u32" => u32::try_from(bytes).is_ok(),
            "u64" => true,
            _ => false,
        };
        if !fits || !(elem.is_signed() || elem.is_unsigned()) {
            return Err(self.unsupported(
                node,
                format!("SIZEOF of {bytes} bytes as a {}", elem.name()),
            ));
        }
        Ok(format!("{bytes}{}", elem.rust()))
    }

    /// The reference value of `node` (IEC §6.4.4.10): `NULL`, `REF(variable)`, a variable or a
    /// dereference that holds a reference, or the result of a call that is one.
    pub(super) fn reference(&mut self, node: &SyntaxNode) -> Result<String, NativeError> {
        self.reference_to(node, None)
    }

    /// The reference value of `node` for a reference to `target`: `REF` of an instance of a type
    /// derived from `target`, and a reference to one, take the instance's part of type `target`,
    /// which lies first in it (IEC §6.6.8.4).
    pub(super) fn reference_to(
        &mut self,
        node: &SyntaxNode,
        target: Option<Ty>,
    ) -> Result<String, NativeError> {
        match node.kind() {
            SyntaxKind::ParenExpr => match node.children().next() {
                Some(inner) => self.reference_to(&inner, target),
                None => Err(self.unsupported(node, "an empty parenthesis")),
            },
            SyntaxKind::Literal if self.is_null(node) => Ok("abi::RefValue::NULL_REF".into()),
            SyntaxKind::CallExpr if reference_call(node).is_some() => {
                // `REF` gives a reference, `ADR` a pointer, to the variable (specification 02 §4.2).
                let kind = reference_call(node).unwrap_or("VARIABLE");
                let Some(variable) = node
                    .children()
                    .find(|child| child.kind() == SyntaxKind::ArgList)
                    .and_then(|list| list.children().find(|arg| arg.kind() == SyntaxKind::Arg))
                    .and_then(|arg| arg.children().last())
                else {
                    return Err(self.unsupported(node, "REF or ADR without its variable"));
                };
                self.refer(node, &variable, target, kind)
            }
            // The result of any other call whose value is a reference: the reference the
            // callee's result holds when it returns, which names the variable or the instance it
            // names (IEC §6.4.4.10.3).
            SyntaxKind::CallExpr => {
                let result = self.call_reference(node)?;
                let value = self.read_here(node, format!("{}.get()", result.expr));
                Ok(self.taken_as(value, result.ty, target))
            }
            // `ADR(variable)` with `ADR` as its keyword: a pointer to the variable.
            SyntaxKind::AddrExpr => {
                let Some(variable) = node
                    .children()
                    .find(|child| super::is_expression(child.kind()))
                else {
                    return Err(self.unsupported(node, "ADR without its variable"));
                };
                self.refer(node, &variable, target, "POINTER")
            }
            SyntaxKind::NameRef
            | SyntaxKind::FieldExpr
            | SyntaxKind::IndexExpr
            | SyntaxKind::DerefExpr => {
                let place = self.place(node)?;
                if !matches!(self.info(place.ty).kind, Kind::Ref { .. } | Kind::Interface) {
                    return Err(self.unsupported(node, "a value that is no reference"));
                }
                let value = self.read_here(node, format!("{}.get()", place.expr));
                Ok(self.taken_as(value, place.ty, target))
            }
            other => Err(self.unsupported(node, format!("the reference expression {other:?}"))),
        }
    }

    /// The reference that a reference to `target` takes from `value`, by an assignment or as an
    /// argument: an instance, `THIS` among them, binds it to that instance (§6.4; specification 06
    /// §3.1), and any other value is the reference it is ([`Self::reference_to`]).
    pub(super) fn reference_or_instance(
        &mut self,
        value: &SyntaxNode,
        target: Ty,
    ) -> Result<String, NativeError> {
        match self.instance_source(target, value)? {
            Some(source) => {
                let instance = self.as_type(value, &source, target)?;
                Ok(self.bind(&format!(
                    "w.areas.refer(cx, {instance}, abi::RefValue::INSTANCE)?"
                )))
            }
            None => self.reference_to(value, Some(target)),
        }
    }

    /// The reference value `value`, of the reference type `held`, as a reference to `target` when
    /// given: a reference to an instance of a type derived from `target` assigned to a reference
    /// of `target`'s type names the instance's part of that type, which lies first in it and spans
    /// that type's bytes, as `REF` takes it (IEC §6.4.4.10.3, §6.6.8.4; specification 44 §7.3), so
    /// that a dereference of the type it is bound to finds the bytes it spans; `NULL` stays `NULL`.
    /// A pointer to a pointer gives a pointer to what that one points at the pointer behind it, and
    /// `NULL` when it is `NULL`; and a pointer to a string gives a pointer to bytes the string's
    /// (specification 02 §4.4; docs/IEC_DEVIATIONS.md DEV-039).
    fn taken_as(&mut self, value: String, held: Ty, target: Option<Ty>) -> String {
        let (Kind::Ref { target: named, .. }, Some(target)) = (&self.info(held).kind, target)
        else {
            return value;
        };
        let named = *named;
        if target == named {
            return value;
        }
        if self.model.types.upcast(named, target).is_some() {
            return format!("as_base({value}, {})", self.info(target).size);
        }
        if self.points_deeper(named, target) {
            let outer = self.bind(&value);
            let storage = self.info(named).rust.clone();
            let behind = self.bind(&format!(
                "if same_target({outer}, abi::RefValue::NULL_REF) {{ {outer} }} else {{ \
                 w.areas.deref::<{storage}>(cx, &{outer})?.get() }}"
            ));
            return self.taken_as(behind, named, Some(target));
        }
        self.pointed_string_bytes(&value, named, target)
            .unwrap_or(value)
    }

    /// Whether a value of type `a` is a pointer with more pointers behind it than one of type `b`.
    fn points_deeper(&self, a: Ty, b: Ty) -> bool {
        let pointer = |ty: Ty| match self.info(ty).kind {
            Kind::Ref {
                target,
                pointer: true,
            } => Some(target),
            _ => None,
        };
        match (pointer(a), pointer(b)) {
            (Some(a), Some(b)) => a != b && self.points_deeper(a, b),
            (behind, None) => behind.is_some(),
            (None, Some(_)) => false,
        }
    }

    /// The result of the call `node` whose value is a reference, in a temporary of its type: the
    /// result of a function, a method, `SUPER.m()`, `THIS.m()` or a method called through an
    /// interface whose type is a `REF_TO`, a `POINTER TO` or an interface (IEC §6.4.4.10.3,
    /// §6.6.6), or of a function block's type, which is the reference to the instance assigned to
    /// it (specification 44 §6.4).
    pub(super) fn call_reference(&mut self, node: &SyntaxNode) -> Result<Place, NativeError> {
        let ty = self.type_of(node)?;
        let result = if self.info(ty).kind.is_instance() {
            self.model.types.reference(ty)
        } else {
            ty
        };
        let refused = match self.info(result).kind {
            // trust-hir declares no result of a reference to an open array, which only a
            // parameter may be (specification 03 §6).
            Kind::Ref { target, .. } if matches!(self.info(target).kind, Kind::Open { .. }) => {
                Some("a call whose value is a reference to an open array")
            }
            Kind::Ref { .. } | Kind::Interface => None,
            _ => Some("a call whose value is no reference"),
        };
        if let Some(refused) = refused {
            return Err(self.unsupported(node, refused));
        }
        self.call_aggregate(node, result)
    }

    /// A reference of kind `kind`, `VARIABLE` or `POINTER`, to `variable`, as a reference to
    /// `target` when given (specification 02 §4.2). A pointer to an element reaches the whole of
    /// its object (specification 44 §7.3): `ADR(p[i])` is `p` moved on by `i`, and `ADR(a[k])`
    /// reaches the whole array `a`.
    pub(super) fn refer(
        &mut self,
        node: &SyntaxNode,
        variable: &SyntaxNode,
        target: Option<Ty>,
        kind: &str,
    ) -> Result<String, NativeError> {
        let variable = &unparenthesized(variable);
        if kind == "POINTER"
            && let Some(moved) = self.moved_element_pointer(variable, target)?
        {
            return Ok(moved);
        }
        self.note_referred(variable);
        let (place, array) = match self.object_place(variable) {
            Some(place) => (place?, None),
            None if kind == "POINTER" && variable.kind() == SyntaxKind::IndexExpr => {
                self.indexed_place(variable)?
            }
            None => (self.place(variable)?, None),
        };
        // A string in-out names the caller's string, as the variable its type declares
        // (specification 44 §7.3).
        if place.is_text_view() {
            return self.refer_text(node, &place, target.unwrap_or(place.ty), kind);
        }
        // A string where a pointer to a byte or to an array of bytes is wanted names its bytes
        // (docs/IEC_DEVIATIONS.md DEV-039).
        if let Some(target) = target
            && let Some(bytes) = self.string_bytes(&place, target)
        {
            return Ok(bytes);
        }
        // An array where a pointer to a byte is wanted names its bytes from the first, and the
        // pointer reaches all of them (specification 02 §4.4; docs/IEC_DEVIATIONS.md DEV-039):
        // trust-hir takes the binding under the CODESYS profile only, for an array held in the bytes
        // that `SIZEOF` counts.
        if kind == "POINTER"
            && let Some(target) = target
            && self.is_byte(target)
            && matches!(self.info(place.ty).kind, Kind::Array { .. })
        {
            let bytes = self.pointer_to_array(&place);
            return Ok(match array {
                Some(array) => self.reaching_whole_array(&bytes, &array),
                None => bytes,
            });
        }
        // A reference to a function block or class instance names the instance, so that its
        // class can be asked (§6.4).
        let kind = if kind == "VARIABLE" && self.info(place.ty).kind.is_instance() {
            "INSTANCE"
        } else {
            kind
        };
        // A pointer holds its value's bytes, whatever type it is read as.
        let target = target
            .filter(|target| kind != "POINTER" || !self.names_the_bytes_of(*target, place.ty));
        let named = self.as_type(variable, &place, target.unwrap_or(place.ty))?;
        let fresh = format!("w.areas.refer(cx, {named}, abi::RefValue::{kind})?");
        let reference = self.keep_text_bytes(&place, fresh);
        let reference = self.bind(&reference);
        match array {
            Some(array) if target.is_none_or(|target| target == place.ty) => {
                Ok(self.reaching_whole_array(&reference, &array))
            }
            _ => Ok(reference),
        }
    }

    /// Whether `node` is `NULL`, or the `0` that trust-hir took as `NULL` where a pointer is wanted
    /// (specification 02 §4.2), for which it recorded the type `NULL` that `NULL` itself has.
    pub(super) fn is_null(&self, node: &SyntaxNode) -> bool {
        match node.kind() {
            SyntaxKind::ParenExpr => node
                .children()
                .next()
                .is_some_and(|inner| self.is_null(&inner)),
            SyntaxKind::Literal => {
                is_null(node) || self.src.type_of(node) == Some(trust_hir::TypeId::NULL)
            }
            _ => false,
        }
    }

    /// Whether `node` is a reference: `NULL` or a value of a reference or an interface type.
    pub(super) fn is_reference(&mut self, node: &SyntaxNode) -> bool {
        if self.is_null(node) {
            return true;
        }
        self.type_of(node)
            .is_ok_and(|ty| matches!(self.info(ty).kind, Kind::Ref { .. } | Kind::Interface))
    }

    /// Whether `node` is a value of a `POINTER TO` type: DEV-031 reads a reference as the value it
    /// names, a pointer only through `^`.
    fn is_pointer(&mut self, node: &SyntaxNode) -> bool {
        self.type_of(node)
            .is_ok_and(|ty| matches!(self.info(ty).kind, Kind::Ref { pointer: true, .. }))
    }

    /// Whether `node` is a value of an interface type.
    fn is_interface(&mut self, node: &SyntaxNode) -> bool {
        self.type_of(node)
            .is_ok_and(|ty| matches!(self.info(ty).kind, Kind::Interface))
    }

    /// The value of an enumeration's value named by `node`, when trust-hir resolved it to one.
    fn enum_value(&self, node: &SyntaxNode, ty: Ty) -> Option<String> {
        let symbol = self.src.symbol_of(node)?;
        let symbol = self.src.analysis.symbols.get(symbol)?;
        if !matches!(symbol.kind, trust_hir::SymbolKind::EnumValue { .. }) {
            return None;
        }
        let Kind::Enum { base, values, .. } = &self.info(ty).kind else {
            return None;
        };
        let value = values
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&symbol.name))?
            .1;
        Some(format!("{value}{}", base.rust()))
    }

    /// The integer value of a constant `node` (a CASE label): a literal, an enumeration's value, or
    /// a negated literal, in the range of every integer type (`LINT` to `ULINT`).
    pub(super) fn constant_integer(
        &mut self,
        node: &SyntaxNode,
        ty: Ty,
    ) -> Result<i128, NativeError> {
        if let Some(value) = self.enum_value(node, ty) {
            let digits: String = value
                .chars()
                .take_while(|c| *c == '-' || c.is_ascii_digit())
                .collect();
            return digits
                .parse()
                .map_err(|_| self.unsupported(node, "an enumeration value"));
        }
        match node.kind() {
            SyntaxKind::Literal => {
                let elem = self.info(ty).scalar().unwrap_or(Elem::DInt);
                match self.literal_value(node, ty)? {
                    Literal::Int(value) => Ok(value),
                    Literal::Enum(value) => Ok(i128::from(value)),
                    _ => Err(self.unsupported(node, format!("a CASE label of {}", elem.name()))),
                }
            }
            SyntaxKind::UnaryExpr => {
                let negated = node
                    .children_with_tokens()
                    .any(|element| element.kind() == SyntaxKind::Minus);
                let Some(inner) = node.children().next() else {
                    return Err(self.unsupported(node, "an empty negation"));
                };
                let value = self.constant_integer(&inner, ty)?;
                Ok(if negated { -value } else { value })
            }
            _ => Err(self.unsupported(node, "a CASE label that is not a constant")),
        }
    }

    /// Converts `value` of type `from` to type `to` as IEC's implicit conversions do (Table 11):
    /// to a wider type of the same family, an integer to a real, a subrange's base to the subrange
    /// with its bounds checked (§6.5).
    pub(in crate::native) fn convert(
        &mut self,
        node: &SyntaxNode,
        value: &str,
        from: Ty,
        to: Ty,
    ) -> Result<String, NativeError> {
        if from == to {
            return Ok(value.to_string());
        }
        let (Some(source), Some(target)) = (self.info(from).scalar(), self.info(to).scalar())
        else {
            return Err(self.unsupported(node, "a conversion between types that are not scalars"));
        };
        let converted = if source == target {
            value.to_string()
        } else if source.is_integer() && target.is_integer() {
            if source.is_signed() == target.is_signed() && source.size() <= target.size() {
                format!("{}::from({value})", target.rust())
            } else if source.is_signed() {
                self.bind(&format!(
                    "lib::sint_to::<{}>(cx, i64::from({value}))?",
                    target.rust()
                ))
            } else {
                self.bind(&format!(
                    "lib::uint_to::<{}>(cx, u64::from({value}))?",
                    target.rust()
                ))
            }
        } else if source.is_integer() && target.is_real() {
            let (function, wide) = if source.is_signed() {
                ("sint", "i64")
            } else {
                ("uint", "u64")
            };
            let bits = if target == Elem::Real { 32 } else { 64 };
            format!("lib::{function}_to_real{bits}({wide}::from({value}))")
        } else if source == Elem::Real && target == Elem::LReal {
            format!("f64::from({value})")
        } else if (source.is_bits() && target.is_bits()) && source.size() <= target.size() {
            format!("{}::from({value})", target.rust())
        } else if ((source.is_bits() && target.is_integer())
            || (source.is_integer() && target.is_bits()))
            && source.size() <= target.size()
        {
            // An integer and a bit string keep their bits when one is stored as the other, as the
            // explicit conversion does and as CODESYS stores them: `UINT := WORD`, `WORD := INT`.
            // In a wider type a signed integer is extended by its sign and any other value by
            // zeros, as `as` does (specification 05; docs/IEC_DEVIATIONS.md DEV-037).
            format!("(({value}) as {})", target.rust())
        } else if source.is_duration() && target.is_duration() {
            value.to_string()
        } else {
            return Err(self.unsupported(
                node,
                format!(
                    "the implicit conversion of {} to {}",
                    source.name(),
                    target.name()
                ),
            ));
        };
        if let Kind::Subrange { lower, upper, .. } = self.info(to).kind {
            return Ok(self.bind(&format!(
                "lib::subrange(cx, {converted}, {lower}, {upper})?"
            )));
        }
        Ok(converted)
    }

    /// The type of an operand: a literal's own when it has a prefix or is a real, else the type
    /// trust-hir gave it.
    pub(super) fn operand_type(&mut self, node: &SyntaxNode) -> Result<Ty, NativeError> {
        self.type_of(node)
    }

    /// The type of `node`'s value as an operand: the referenced scalar type of a reference that is
    /// no pointer, which the CODESYS profile reads through (docs/IEC_DEVIATIONS.md DEV-031);
    /// `node`'s own type otherwise.
    pub(super) fn value_type(&mut self, node: &SyntaxNode) -> Result<Ty, NativeError> {
        let ty = self.type_of(node)?;
        Ok(match self.info(ty).kind {
            Kind::Ref {
                target,
                pointer: false,
            } if is_scalar(&self.info(target).kind) => target,
            _ => ty,
        })
    }

    /// The comparison `sign` of two integers of different families, signed, unsigned or bit string
    /// (`INT` with `UINT`, `DINT` with `DWORD`), by their mathematical values: each operand in its
    /// own type, as an `i128`, which holds every value of both (specification 05, "CODESYS-parity
    /// exceptions"; docs/IEC_DEVIATIONS.md DEV-038). `None` for any other pair, which takes the
    /// common type of [`Self::common`].
    fn compare_magnitudes(
        &mut self,
        left: &SyntaxNode,
        right: &SyntaxNode,
        a: Ty,
        b: Ty,
        sign: &str,
    ) -> Result<Option<String>, NativeError> {
        let integer_family = |ty: Ty| {
            let elem = self.info(ty).scalar()?;
            if elem.is_integer() || elem.is_bits() {
                rank(elem).map(|(family, _)| family)
            } else {
                None
            }
        };
        match (integer_family(a), integer_family(b)) {
            (Some(left_family), Some(right_family)) if left_family != right_family => {
                let x = self.scalar_to(left, a)?;
                let y = self.scalar_to(right, b)?;
                Ok(Some(format!("(i128::from({x}) {sign} i128::from({y}))")))
            }
            _ => Ok(None),
        }
    }

    /// The common type two operands of a comparison or a selection take: the wider, a real beside an
    /// integer, and the signed one of a signed and a narrower unsigned integer (specification 02 §5).
    pub(super) fn common(&self, node: &SyntaxNode, a: Ty, b: Ty) -> Result<Ty, NativeError> {
        if a == b {
            return Ok(a);
        }
        let (Some(left), Some(right)) = (self.info(a).scalar(), self.info(b).scalar()) else {
            return Err(self.unsupported(node, "a comparison of values that are not scalars"));
        };
        if left == right {
            return Ok(a);
        }
        match (rank(left), rank(right)) {
            (Some((fa, sa)), Some((fb, sb))) if fa == fb => Ok(if sa >= sb { a } else { b }),
            (Some((fa, _)), Some((2, _))) if fa <= 1 => Ok(b),
            (Some((2, _)), Some((fb, _))) if fb <= 1 => Ok(a),
            (Some((0, sa)), Some((1, sb))) if sa > sb => Ok(a),
            (Some((1, sa)), Some((0, sb))) if sb > sa => Ok(b),
            _ => Err(self.unsupported(
                node,
                format!("a comparison of {} with {}", left.name(), right.name()),
            )),
        }
    }

    fn binary(&mut self, node: &SyntaxNode, ty: Ty) -> Result<String, NativeError> {
        let mut children = node.children();
        let (Some(left), Some(right)) = (children.next(), children.next()) else {
            return Err(self.unsupported(node, "an operator without two operands"));
        };
        let Some(op) = super::effects::operator(node) else {
            return Err(self.unsupported(node, "an operator without its sign"));
        };
        use SyntaxKind as K;
        match op {
            K::Eq | K::Neq if self.is_interface(&left) || self.is_interface(&right) => {
                // Two interfaces are equal when they name the same instance, or are both `NULL`.
                let a = self.interface_value(&left)?;
                let b = self.interface_value(&right)?;
                let sign = if op == K::Eq { "" } else { "!" };
                Ok(format!("({sign}same_target({a}, {b}))"))
            }
            K::Eq | K::Neq
                if (self.is_reference(&left) || self.is_reference(&right))
                    && !self.is_null(&left)
                    && !self.is_null(&right)
                    && !self.is_pointer(&left)
                    && !self.is_pointer(&right)
                    && self.model.language.is_codesys() =>
            {
                // Under the CODESYS profile a reference compared with a value or another reference
                // takes part as the value it names (docs/IEC_DEVIATIONS.md DEV-031), a text too. A
                // pointer does not: it is compared as the address it holds, by the arm below.
                if self.is_text(&left) || self.is_text(&right) {
                    return self.compare_texts(node, &left, &right, op);
                }
                let a = self.value_type(&left)?;
                let b = self.value_type(&right)?;
                let sign = if op == K::Eq { "==" } else { "!=" };
                if let Some(compared) = self.compare_magnitudes(&left, &right, a, b, sign)? {
                    return Ok(compared);
                }
                let common = self.common(node, a, b)?;
                let a = self.scalar_to(&left, common)?;
                let b = self.scalar_to(&right, common)?;
                Ok(format!("({a} {sign} {b})"))
            }
            K::Eq | K::Neq if self.is_reference(&left) || self.is_reference(&right) => {
                // Two references are equal when they name the same variable, or are both `NULL`,
                // whatever type each was taken as.
                let a = self.reference(&left)?;
                let b = self.reference(&right)?;
                let sign = if op == K::Eq { "" } else { "!" };
                Ok(format!("({sign}same_target({a}, {b}))"))
            }
            K::Eq | K::Neq | K::Lt | K::LtEq | K::Gt | K::GtEq => {
                let a = self.value_type(&left)?;
                let b = self.value_type(&right)?;
                if matches!(self.info(a).kind, Kind::Str(_) | Kind::WStr(_))
                    || matches!(self.info(b).kind, Kind::Str(_) | Kind::WStr(_))
                {
                    return self.compare_texts(node, &left, &right, op);
                }
                let sign = match op {
                    K::Eq => "==",
                    K::Neq => "!=",
                    K::Lt => "<",
                    K::LtEq => "<=",
                    K::Gt => ">",
                    _ => ">=",
                };
                if let Some(compared) = self.compare_magnitudes(&left, &right, a, b, sign)? {
                    return Ok(compared);
                }
                let common = self.common(node, a, b)?;
                let a = self.scalar_to(&left, common)?;
                let b = self.scalar_to(&right, common)?;
                Ok(format!("({a} {sign} {b})"))
            }
            K::KwAnd | K::Ampersand | K::KwOr if self.info(ty).scalar() == Some(Elem::Bool) => {
                // `AND`, `&` and `OR` of BOOL stop once the left operand decides: the right one
                // then runs nothing, no call, fault, read or write (specification 05, rule 4).
                let and = op != K::KwOr;
                let a = self.scalar_to(&left, ty)?;
                let mark = self.out.len();
                self.indent += 1;
                let b = self.scalar_to(&right, ty);
                self.indent -= 1;
                let b = b?;
                let body = self.out.split_off(mark);
                if body.is_empty() {
                    let sign = if and { "&&" } else { "||" };
                    return Ok(format!("({a} {sign} {b})"));
                }
                let result = self.temp();
                self.line(&format!("let {result}: bool;"));
                self.line(&format!("if {}({a}) {{", if and { "" } else { "!" }));
                self.out.push_str(&body);
                self.indent += 1;
                self.line(&format!("{result} = {b};"));
                self.indent -= 1;
                self.line("} else {");
                self.indent += 1;
                self.line(&format!("{result} = {};", !and));
                self.indent -= 1;
                self.line("}");
                Ok(result)
            }
            K::KwAnd | K::Ampersand | K::KwOr | K::KwXor => {
                let a = self.scalar_to(&left, ty)?;
                let b = self.scalar_to(&right, ty)?;
                let sign = match op {
                    K::KwAnd | K::Ampersand => "&",
                    K::KwOr => "|",
                    _ => "^",
                };
                Ok(format!("({a} {sign} {b})"))
            }
            K::Plus | K::Minus | K::Star | K::Slash | K::KwMod | K::Power => {
                if let Some(value) = self.date_time_operator(node, &left, &right, op)? {
                    return Ok(value);
                }
                let Some(elem) = self.info(ty).scalar() else {
                    return Err(self.unsupported(node, "arithmetic on a value that is no scalar"));
                };
                let left_ty = self.value_type(&left)?;
                let right_ty = self.value_type(&right)?;
                let (Some(left_elem), Some(right_elem)) =
                    (self.info(left_ty).scalar(), self.info(right_ty).scalar())
                else {
                    return Err(self.unsupported(node, "arithmetic on a value that is no scalar"));
                };
                if elem.is_duration() && !(left_elem.is_duration() && right_elem.is_duration()) {
                    return Err(self.unsupported(node, "scaling a duration by a number"));
                }
                let a = self.scalar_to(&left, ty)?;
                let b = self.scalar_to(&right, ty)?;
                if elem.is_real()
                    && matches!(op, K::Plus | K::Minus | K::Star)
                    && self.inside_pure_chain(node)
                {
                    // The chain's last operation checks the result (§6.5).
                    let sign = match op {
                        K::Plus => "+",
                        K::Minus => "-",
                        _ => "*",
                    };
                    return Ok(format!("({a} {sign} {b})"));
                }
                let function = match (op, elem.is_real()) {
                    (K::Plus, false) => "add",
                    (K::Minus, false) => "sub",
                    (K::Star, false) => "mul",
                    (K::Slash, false) => "div",
                    (K::KwMod, false) => "rem",
                    (K::Power, false) => "pow",
                    (K::Plus, true) => "fadd",
                    (K::Minus, true) => "fsub",
                    (K::Star, true) => "fmul",
                    (K::Slash, true) => "fdiv",
                    (K::Power, true) => "fpow",
                    _ => return Err(self.unsupported(node, "MOD of reals")),
                };
                Ok(self.bind(&format!("lib::{function}(cx, {a}, {b})?")))
            }
            other => Err(self.unsupported(node, format!("the operator {other:?}"))),
        }
    }

    fn unary(&mut self, node: &SyntaxNode, ty: Ty) -> Result<String, NativeError> {
        let Some(operand) = node.children().next() else {
            return Err(self.unsupported(node, "an operator without its operand"));
        };
        let op = super::effects::operator(node);
        let value = self.scalar_to(&operand, ty)?;
        let Some(elem) = self.info(ty).scalar() else {
            return Err(self.unsupported(node, "an operator on a value that is no scalar"));
        };
        match op {
            Some(SyntaxKind::KwNot) => {
                let class = self
                    .address_width_of(node)
                    .filter(|class| class.elem() == elem);
                Ok(complement(class, &value))
            }
            Some(SyntaxKind::Minus) if elem.is_real() => Ok(format!("(-{value})")),
            Some(SyntaxKind::Minus) if elem.is_signed() || elem.is_duration() => {
                Ok(self.bind(&format!("lib::neg(cx, {value})?")))
            }
            Some(SyntaxKind::Plus) => Ok(value),
            _ => Err(self.unsupported(node, "this unary operator")),
        }
    }

    /// The value of `node` as an aggregate of type `ty`: a place, or a function's result.
    pub(super) fn aggregate(&mut self, node: &SyntaxNode, ty: Ty) -> Result<Place, NativeError> {
        match node.kind() {
            SyntaxKind::ParenExpr => match node.children().next() {
                Some(inner) => self.aggregate(&inner, ty),
                None => Err(self.unsupported(node, "an empty parenthesis")),
            },
            SyntaxKind::NameRef
            | SyntaxKind::FieldExpr
            | SyntaxKind::IndexExpr
            | SyntaxKind::DerefExpr => {
                let place = self.place(node)?;
                // A reference where its structure or array is wanted (DEV-031).
                let place = if place.ty == ty {
                    place
                } else {
                    self.referenced_place(place)
                };
                // A structure or an array that lies in an overlap's backing is copied out of it,
                // into a value of its own type (IEC §6.4.4.7.1; `overlap`).
                if place.is_overlap_region()
                    && self.model.types.natural(place.ty).unwrap_or(place.ty) == ty
                {
                    return Ok(self.region_value(&place, ty));
                }
                if place.ty != ty {
                    // A structure of a type that extends the wanted one (`TYPE Derived EXTENDS
                    // Base`, specification 02 §3.5.1) gives its base part, which lies first in
                    // it, as an assignment copies it (`store`); a call's input binding is that
                    // copy (IEC §6.6.1.2.2).
                    return self.base_part(node, place, ty);
                }
                Ok(place)
            }
            SyntaxKind::CallExpr => self.call_aggregate(node, ty),
            other => Err(self.unsupported(
                node,
                format!("the value {other:?} of a structure or an array"),
            )),
        }
    }

    /// Evaluates `node`, a call, for what it does, discarding its value.
    pub(super) fn discard(&mut self, node: &SyntaxNode) -> Result<(), NativeError> {
        if node.kind() != SyntaxKind::CallExpr {
            return Err(self.unsupported(node, "an expression statement that is no call"));
        }
        self.call_statement(node)
    }
}

/// Whether `node` is the literal `NULL`.
pub(super) fn is_null(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::Literal
        && node
            .children_with_tokens()
            .any(|element| element.kind() == SyntaxKind::KwNull)
}

/// The kind of reference the call `node` takes of its variable: `VARIABLE` for `REF(variable)`,
/// `POINTER` for `ADR(variable)`; `None` for another call.
pub(super) fn reference_call(node: &SyntaxNode) -> Option<&'static str> {
    let callee = node
        .children()
        .next()
        .filter(|callee| callee.kind() == SyntaxKind::NameRef)?;
    let name = super::call::ident(&callee);
    if name.eq_ignore_ascii_case("REF") {
        Some("VARIABLE")
    } else if name.eq_ignore_ascii_case("ADR") {
        Some("POINTER")
    } else {
        None
    }
}

/// Whether `node` is arithmetic of untyped numeric literals alone, through parentheses, signs and
/// `+ - * / MOD`: integer literals, and real ones too when `reals` (specification 05 §5.2.1).
pub(super) fn untyped_arithmetic(node: &SyntaxNode, reals: bool) -> bool {
    let tokens = || {
        node.descendants_with_tokens()
            .filter_map(|element| element.into_token())
    };
    match node.kind() {
        SyntaxKind::Literal => {
            tokens().all(|token| token.kind() != SyntaxKind::TypedLiteralPrefix)
                && tokens().any(|token| {
                    token.kind() == SyntaxKind::IntLiteral
                        || (reals && token.kind() == SyntaxKind::RealLiteral)
                })
                && tokens().all(|token| {
                    token.kind().is_trivia()
                        || matches!(
                            token.kind(),
                            SyntaxKind::IntLiteral | SyntaxKind::RealLiteral | SyntaxKind::Minus
                        )
                })
        }
        SyntaxKind::ParenExpr => node
            .children()
            .next()
            .is_some_and(|inner| untyped_arithmetic(&inner, reals)),
        SyntaxKind::UnaryExpr => {
            matches!(
                super::effects::operator(node),
                Some(SyntaxKind::Minus | SyntaxKind::Plus)
            ) && node
                .children()
                .next()
                .is_some_and(|operand| untyped_arithmetic(&operand, reals))
        }
        SyntaxKind::BinaryExpr => {
            matches!(
                super::effects::operator(node),
                Some(
                    SyntaxKind::Plus
                        | SyntaxKind::Minus
                        | SyntaxKind::Star
                        | SyntaxKind::Slash
                        | SyntaxKind::KwMod
                )
            ) && node.children().count() == 2
                && node
                    .children()
                    .all(|operand| untyped_arithmetic(&operand, reals))
        }
        _ => false,
    }
}
