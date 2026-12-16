//! Relative addresses of a structure's members (`head AT %B0 : INT`, `flag AT %X3.0 : BOOL`;
//! specification 02 §3.6, IEC 61131-3 Ed.3 §6.4.4.7): where a member lies in its structure. The
//! checks of a structure's layout and `SIZEOF` read them here, and so does what tells two members
//! of a `STRUCT OVERLAP` that share their bits apart.

/// The bits `[start, end)` that a member of `bit_width` bits covers at the relative address
/// `address`: `%B<n>`, `%W<n>`, `%D<n>` and `%L<n>` from bit 0 of byte `n`, and `%X<n>.<m>` from
/// bit `m` of byte `n`. `None` for a text that is no relative address, a bit past 7, and bits that
/// a `u128` cannot count.
#[must_use]
pub fn relative_address_bit_interval(address: &str, bit_width: u128) -> Option<(u128, u128)> {
    let address = address.strip_prefix('%')?;
    let (unit, offset) = address.split_at_checked(1)?;
    if !matches!(
        unit,
        "X" | "x" | "B" | "b" | "W" | "w" | "D" | "d" | "L" | "l"
    ) {
        return None;
    }
    let (byte, bit) = match offset.split_once('.') {
        Some((byte, bit)) if unit.eq_ignore_ascii_case("X") => {
            let bit = bit.parse::<u8>().ok()?;
            if bit > 7 {
                return None;
            }
            (byte.parse::<u128>().ok()?, u128::from(bit))
        }
        Some(_) => return None,
        None => (offset.parse::<u128>().ok()?, 0),
    };
    let start = byte.checked_mul(8)?.checked_add(bit)?;
    let end = start.checked_add(bit_width)?;
    Some((start, end))
}
