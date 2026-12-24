//! What a Rust POU writes to a variable whose address another one's overlaps (specification 48
//! RU-28; specification 44 §7.7). The body works on copies of its variables, so a value that it left
//! alone is older than one that another write gave the variable meanwhile: a write of an overlapping
//! variable, by the body or by code that it called. Of such a variable go back only the elementary
//! values that the body changed, in the order of their declarations, each in one step with what it
//! shares.

use super::super::types::{Elem, Kind, Ty, Types};
use super::super::NativeError;

/// Whether a value of type `ty` consists of elementary values alone, as every variable at an
/// address does.
pub(super) fn elementary(types: &Types<'_>, ty: Ty) -> bool {
    match &types.info(ty).kind {
        Kind::Elem(_) | Kind::Enum { .. } | Kind::Subrange { .. } => true,
        Kind::Array { elem, .. } => elementary(types, *elem),
        Kind::Struct { members } => members.iter().all(|member| elementary(types, member.ty)),
        _ => false,
    }
}

/// The statement that writes into `place`, a variable of the elementary values of `ty`, what
/// `now` changed of `before`, both of them values that the SDK holds; `blank` names the
/// generated code's function of cells that hold zeros, and `store` writes a value into cells.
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
/// `old` do not hold, and share it at once; `depth` names the loops' variables apart.
fn changes(types: &Types<'_>, ty: Ty, place: &str, old: &str, new: &str, depth: usize) -> String {
    let info = types.info(ty);
    match &info.kind {
        Kind::Array { elem, .. } => {
            let [item, was, is] = ["p", "o", "n"].map(|name| format!("{name}{depth}"));
            let inner = changes(
                types,
                *elem,
                &format!("(*{item})"),
                &format!("(*{was})"),
                &format!("(*{is})"),
                depth + 1,
            );
            format!(
                "for (({item}, {was}), {is}) in {place}.iter().zip({old}.iter()).zip({new}.iter()) \
                 {{ {inner} }}"
            )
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
