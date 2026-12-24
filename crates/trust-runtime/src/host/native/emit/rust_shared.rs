//! What a Rust POU writes to a variable whose address another one's overlaps (specification 48
//! RU-28; specification 44 §7.7). The body works on copies of its variables, so a value that it left
//! alone is older than one that another write gave the variable meanwhile: a write of an overlapping
//! variable, by the body or by code that it called. Of such a variable go back only the elementary
//! values that the body changed, in the order of their declarations, each in one step with what it
//! shares.

use super::super::types::{Elem, Kind, Ty, Types};
use super::super::NativeError;

/// Whether of a variable of type `ty` goes back what the body changed, value by value: a variable at
/// an address consists of elementary values alone, and a structure may declare components at
/// addresses of their own beside others. An instance's variables are written on their own.
pub(super) fn by_value(types: &Types<'_>, ty: Ty) -> bool {
    elementary(types, ty) || (types.holds_address(ty) && !types.holds_instance(ty))
}

/// Whether a value of type `ty` consists of elementary values alone.
fn elementary(types: &Types<'_>, ty: Ty) -> bool {
    match &types.info(ty).kind {
        Kind::Elem(_) | Kind::Enum { .. } | Kind::Subrange { .. } => true,
        Kind::Array { elem, .. } => elementary(types, *elem),
        Kind::Struct { members } => members.iter().all(|member| elementary(types, member.ty)),
        _ => false,
    }
}

/// The statement that writes into `place`, a variable of type `ty` ([`by_value`]), what `now`
/// changed of `before`, both of them values that the SDK holds; `blank` names the generated
/// code's function of cells that hold zeros, and `store` writes a value into cells.
///
/// # Errors
///
/// Those of `store`.
pub(super) fn store_changed(
    types: &Types<'_>,
    ty: Ty,
    place: &str,
    [before, now]: [&str; 2],
    blank: &str,
    mut store: impl FnMut(&str, &str) -> Result<String, NativeError>,
) -> Result<String, NativeError> {
    let old = store("old", before)?;
    let new = store("new", now)?;
    let changes = changes(types, ty, place, "old", "new", 0);
    Ok(format!(
        "{{ let old = {blank}(&{place}); {old} let new = {blank}(&{place}); {new} {changes} }}"
    ))
}

/// The statements that write into `place` each elementary value of the cells `new` that the cells
/// `old` do not hold, and share it at once, and every other value, which has no address, as it is;
/// `depth` names the loops' variables apart.
fn changes(types: &Types<'_>, ty: Ty, place: &str, old: &str, new: &str, depth: usize) -> String {
    let info = types.info(ty);
    match &info.kind {
        // An array of several dimensions lies as the array of arrays of them (specification 44
        // §6.2): one loop for each.
        Kind::Array { elem, dims } => {
            let of =
                |level: usize| ["p", "o", "n"].map(|name| format!("(*{name}{})", depth + level));
            let last = dims.len().saturating_sub(1);
            let [item, was, is] = of(last);
            let inner = changes(types, *elem, &item, &was, &is, depth + dims.len());
            (0..dims.len()).rev().fold(inner, |inner, level| {
                let [place, old, new] = match level.checked_sub(1) {
                    Some(outer) => of(outer),
                    None => [place, old, new].map(str::to_owned),
                };
                let at = depth + level;
                format!(
                    "for ((p{at}, o{at}), n{at}) in {place}.iter().zip({old}.iter()).zip({new}.iter()) \
                     {{ {inner} }}"
                )
            })
        }
        Kind::Struct { members } => members
            .iter()
            .map(|member| {
                let [place, old, new] =
                    [place, old, new].map(|cells| format!("{cells}.{}", member.field()));
                changes(types, member.ty, &place, &old, &new, depth)
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ if info.scalar().is_none() => {
            format!("trust_plc_abi::Plain::copy_cells(&{place}, &{new});")
        }
        // A `REAL`'s bits are its value here: a NaN equals itself, and -0.0 is not 0.0.
        _ => {
            let bits = match info.scalar() {
                Some(Elem::Real | Elem::LReal) => ".to_bits()",
                _ => "",
            };
            format!(
                "if {old}.get(){bits} != {new}.get(){bits} {{ {place}.set({new}.get()); \
                 w.areas.share(cx, &{place}); }}"
            )
        }
    }
}
