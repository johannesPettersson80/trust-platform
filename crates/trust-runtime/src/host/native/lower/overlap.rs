//! The structures and arrays that lie in a `STRUCT OVERLAP`'s backing (IEC 61131-3 §6.4.4.7.1, its
//! example `Com_data`; specification 02 §3.6): a region of the backing's bytes in the layout of its
//! type's region type (`Types::region`), whose members and elements are views of those bytes. A
//! whole structure or array is copied into a region, and out of it, member by member between its own
//! type and its region type; a region of the same layout has its bytes copied. A reference to a
//! member and an in-out reach it as the variable that lies at its bytes (specification 44 §7.3).

use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::call::ident;
use super::{unparenthesized, Lowerer, Place};
use crate::native::types::{Elem, Kind, Ty};
use crate::native::NativeError;

impl Lowerer<'_, '_> {
    /// The element of the array region `array` that `indices` name: the view of an elementary
    /// element, or the region of a structure; an index outside the array faults
    /// (`IndexOutOfBounds`, specification 10 §2.1).
    pub(super) fn region_element(
        &mut self,
        node: &SyntaxNode,
        array: &Place,
        indices: &[SyntaxNode],
    ) -> Result<Place, NativeError> {
        let Kind::Array { elem, dims } = self.info(array.ty).kind.clone() else {
            return Err(self.unsupported(node, "an index of a value that is no array"));
        };
        if indices.len() != dims.len() {
            return Err(self.unsupported(node, "an index list unlike the array's dimensions"));
        }
        // The bytes of one step of each dimension; the last dimension's is the element's.
        let mut strides = vec![0usize; dims.len()];
        let mut stride = self.info(elem).size as usize;
        for (slot, (lower, upper)) in strides.iter_mut().zip(&dims).rev() {
            *slot = stride;
            stride = stride.saturating_mul(length(*lower, *upper));
        }
        let lint = self.model.types.elem(Elem::LInt);
        let mut region = array.expr.clone();
        for ((index, (lower, upper)), stride) in indices.iter().zip(&dims).zip(&strides) {
            if let Some(constant) = self
                .constant_index(index, lint)
                .filter(|constant| (*lower..=*upper).contains(constant))
            {
                let offset = usize::try_from(constant - lower)
                    .unwrap_or(0)
                    .saturating_mul(*stride);
                region = format!("ov::Region::of({region}.sub({offset}))");
                continue;
            }
            let value = self.scalar_to(index, lint)?;
            let count = length(*lower, *upper);
            let element = self.bind(&format!(
                "{region}.element(cx, {value}, {lower}, {count}, {stride})?"
            ));
            region = format!("ov::Region::of({element})");
        }
        Ok(Place {
            expr: self.view(&region, elem, 0, None).unwrap_or(region),
            ty: elem,
            is_ref: false,
            shares: array.shares,
        })
    }

    /// The variable that lies at the bytes of `place`, the view of the member or element `node` of an
    /// overlap's backing, for a reference to it or an in-out (specification 02 §3.6). The build
    /// refuses a bit of a byte, a structure, whose layout in the backing is not that of its type, and
    /// a value whose address its alignment does not divide in every place that holds the overlap.
    pub(super) fn member_variable(
        &mut self,
        node: &SyntaxNode,
        place: &Place,
    ) -> Result<Place, NativeError> {
        let info = self.info(place.ty).clone();
        let refused = if place.is_overlap_bit() {
            Some("it is one bit of a byte".to_string())
        } else if self.model.types.natural(place.ty).is_some() {
            Some("a structure lies there in the layout of its SIZEOF".to_string())
        } else if self.member_alignment(node) < info.align {
            let align = info.align;
            Some(format!(
                "its address and the bytes of the STRUCT OVERLAP must be multiples of {align}"
            ))
        } else {
            None
        };
        if let Some(why) = refused {
            return Err(NativeError::Compile(format!(
                "{}: the member {} of a STRUCT OVERLAP has no address for a reference or a \
                 VAR_IN_OUT: {why} (specification 02 §3.6)",
                self.src.at(node),
                node.text().to_string().trim(),
            )));
        }
        let bytes = if place.is_overlap_region() {
            format!("bytes(0, {})", info.size)
        } else {
            "bytes()".to_string()
        };
        let expr = self.bind(&format!(
            "ov::variable::<{}>(cx, &w.areas, {}.{bytes})?",
            info.rust, place.expr
        ));
        Ok(Place {
            expr,
            ty: place.ty,
            is_ref: true,
            shares: place.shares,
        })
    }

    /// The largest power of two, 8 at most, that divides the address of `node`, a member or an
    /// element in an overlap's backing, wherever the outermost overlap is held.
    fn member_alignment(&mut self, node: &SyntaxNode) -> u32 {
        self.backed(node).map_or(1, |(_, align)| align)
    }

    /// The type of `node` in a backing and what [`Self::member_alignment`] gives for it; `None` for
    /// a variable that lies in no overlap.
    fn backed(&mut self, node: &SyntaxNode) -> Option<(Ty, u32)> {
        let node = unparenthesized(node);
        let mut children = node.children();
        let base = children.next()?;
        match node.kind() {
            SyntaxKind::FieldExpr => {
                let name = ident(&children.next()?);
                let (holder, align) = match self.backed(&base) {
                    Some(held) => held,
                    None => {
                        let ty = self.type_of(&base).ok()?;
                        // A reference where its structure is wanted (DEV-031).
                        let ty = match self.info(ty).kind {
                            Kind::Ref {
                                target,
                                pointer: false,
                            } => target,
                            _ => ty,
                        };
                        (ty, self.info(ty).align)
                    }
                };
                let Kind::Overlap { members, .. } = &self.info(holder).kind else {
                    return None;
                };
                let member = members
                    .iter()
                    .find(|member| member.name.eq_ignore_ascii_case(&name))?;
                Some((member.ty, align.min(power_of_two_in(member.offset))))
            }
            SyntaxKind::IndexExpr => {
                let (array, align) = self.backed(&base)?;
                let Kind::Array { elem, .. } = self.info(array).kind else {
                    return None;
                };
                Some((elem, align.min(power_of_two_in(self.info(elem).size))))
            }
            _ => None,
        }
    }

    /// `place := value` for `place`, a region: a value of the same layout has its bytes copied, a
    /// value of the region type's own type is copied in member by member.
    pub(super) fn store_region(
        &mut self,
        place: &Place,
        value: &SyntaxNode,
    ) -> Result<(), NativeError> {
        let natural = self.model.types.natural(place.ty);
        let source = self.region_source(value, place.ty, natural)?;
        self.copy_into_region(place, &source);
        Ok(())
    }

    /// Copies `source`, a value of the type of the region `place` or of its own type, into it.
    pub(super) fn copy_into_region(&mut self, place: &Place, source: &Place) {
        let same_bytes = source.ty == place.ty
            && (source.is_overlap_region()
                || matches!(self.info(place.ty).kind, Kind::Overlap { .. }));
        if same_bytes {
            let size = self.info(place.ty).size;
            let from = bytes(source, size);
            self.line(&format!(
                "ov::copy({}.bytes(0, {size}), {from});",
                place.expr
            ));
        } else {
            self.copy_region(&place.expr, source, place.ty, true);
        }
        self.after_write(place);
    }

    /// The value of the region `place` as a value of `ty`, its region type's own type: a temporary
    /// that its members are copied into.
    pub(super) fn region_value(&mut self, place: &Place, ty: Ty) -> Place {
        let temp = self.temp();
        let storage = self.info(ty).rust.clone();
        self.line(&format!(
            "let {temp}: {storage} = <{storage} as Plain>::ZEROED;"
        ));
        let value = Place {
            expr: temp,
            ty,
            is_ref: false,
            shares: false,
        };
        self.copy_region(&place.expr, &value, place.ty, false);
        value
    }

    /// The value that `value` assigns to a region of type `region`, whose own type is `natural`: a
    /// place of either type, or a function's result of the own type.
    fn region_source(
        &mut self,
        value: &SyntaxNode,
        region: Ty,
        natural: Option<Ty>,
    ) -> Result<Place, NativeError> {
        match value.kind() {
            SyntaxKind::ParenExpr => match value.children().next() {
                Some(inner) => self.region_source(&inner, region, natural),
                None => Err(self.unsupported(value, "an empty parenthesis")),
            },
            SyntaxKind::NameRef
            | SyntaxKind::FieldExpr
            | SyntaxKind::IndexExpr
            | SyntaxKind::DerefExpr => {
                let place = self.place(value)?;
                if place.ty == region || Some(place.ty) == natural {
                    return Ok(place);
                }
                // A structure of a type that extends the region's own type (`TYPE Derived
                // EXTENDS Base`, specification 02 §3.5.1) gives its base part, which lies
                // first in it (`base_part`); `copy_region` pairs the region's members with
                // the value's.
                match natural {
                    Some(own) if matches!(self.info(own).kind, Kind::Struct { .. }) => {
                        self.aggregate(value, own)
                    }
                    _ => Err(self.unsupported(value, "an assignment between different types")),
                }
            }
            _ => self.aggregate(value, natural.unwrap_or(region)),
        }
    }

    /// Copies between the region `region` of the region type `region_ty` and `own`, a place of its
    /// own type, member by member and element by element: into the region (`into`) or out of it.
    fn copy_region(&mut self, region: &str, own: &Place, region_ty: Ty, into: bool) {
        let info = self.info(region_ty).clone();
        match info.kind {
            // A nested overlap is its own region type: its bytes.
            Kind::Overlap { .. } if own.ty == region_ty => {
                let size = info.size;
                let own_bytes = bytes(own, size);
                let region_bytes = format!("{region}.bytes(0, {size})");
                let (target, source) = if into {
                    (region_bytes, own_bytes)
                } else {
                    (own_bytes, region_bytes)
                };
                self.line(&format!("ov::copy({target}, {source});"));
            }
            Kind::Overlap { members, bits } => {
                let own_members = self.info(own.ty).members().to_vec();
                for ((member, bit), own_member) in members.iter().zip(&bits).zip(&own_members) {
                    let own_place = Place {
                        expr: format!("{}.{}", own.expr, own_member.field()),
                        ty: own_member.ty,
                        is_ref: false,
                        shares: false,
                    };
                    match self.view(region, member.ty, member.offset as usize, *bit) {
                        Some(view) => self.copy_leaf(&view, &own_place, into),
                        None => self.copy_region(
                            &format!("ov::Region::of({region}.sub({}))", member.offset),
                            &own_place,
                            member.ty,
                            into,
                        ),
                    }
                }
            }
            Kind::Array { elem, dims } => {
                let Kind::Array { elem: own_elem, .. } = self.info(own.ty).kind.clone() else {
                    return;
                };
                let stride = self.info(elem).size;
                let mut own_expr = own.expr.clone();
                let mut flat = String::from("0");
                for (lower, upper) in &dims {
                    let index = self.temp();
                    let count = length(*lower, *upper);
                    self.line(&format!("for {index} in 0..{count}usize {{"));
                    self.indent += 1;
                    own_expr = format!("{own_expr}[{index}]");
                    flat = format!("({flat}) * {count} + {index}");
                }
                let element_region = format!("ov::Region::of({region}.sub(({flat}) * {stride}))");
                let own_place = Place {
                    expr: own_expr,
                    ty: own_elem,
                    is_ref: false,
                    shares: false,
                };
                match self.view(&element_region, elem, 0, None) {
                    Some(view) => self.copy_leaf(&view, &own_place, into),
                    None => self.copy_region(&element_region, &own_place, elem, into),
                }
                for _ in &dims {
                    self.indent -= 1;
                    self.line("}");
                }
            }
            _ => {}
        }
    }

    /// The view of the elementary value of type `ty` `offset` bytes into `region`, at bit `bit` for
    /// a `BOOL` member of an overlap; `None` for a structure or an array, which is a region of its
    /// own. A `BOOL` without a bit takes its whole byte, 0 or 1, as a stored `BOOL` does.
    fn view(&self, region: &str, ty: Ty, offset: usize, bit: Option<u8>) -> Option<String> {
        if let Some(bit) = bit {
            return Some(format!("ov::Bit::in_region({region}, {offset}, {bit})"));
        }
        let storage = match self.info(ty).scalar()? {
            Elem::Bool => "u8",
            elem => elem.rust(),
        };
        Some(format!(
            "ov::At::<{storage}>::in_region({region}, {offset})"
        ))
    }

    /// Copies one elementary value between the view `view` and `own`: into the view (`into`) or
    /// out of it.
    fn copy_leaf(&mut self, view: &str, own: &Place, into: bool) {
        if into {
            self.line(&format!("{view}.set({}.get());", own.expr));
        } else {
            self.line(&format!("{}.set({view}.get());", own.expr));
        }
    }
}

/// The bytes of `place`, a value of an overlap type of `size` bytes: a region's, or the backing of
/// a variable of that type.
fn bytes(place: &Place, size: u32) -> String {
    if place.is_overlap_region() {
        format!("{}.bytes(0, {size})", place.expr)
    } else {
        format!("&({}).B[..]", place.expr)
    }
}

/// The largest power of two, 8 at most, that divides `bytes`; 8 for 0.
fn power_of_two_in(bytes: u32) -> u32 {
    1 << bytes.trailing_zeros().min(3)
}

/// The elements of a dimension from `lower` to `upper`.
fn length(lower: i64, upper: i64) -> usize {
    usize::try_from(upper.saturating_sub(lower).saturating_add(1)).unwrap_or(0)
}
