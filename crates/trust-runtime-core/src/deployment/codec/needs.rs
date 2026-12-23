//! The bytes of the record's needs (specification 34 §5.1.1, section 11): the system families that the
//! program image's `NEEDS` lists (specification 44 §5.15).

use super::Reader;
use crate::components::{Component, Need};
use crate::deployment::DeploymentRecordError as Error;
use alloc::vec::Vec;

/// One need's bytes before its name: the name's length, three reserved bytes and the version.
const NEED_HEADER_BYTES: usize = 1 + 3 + 4;

/// The length of section 11's payload in bytes, exactly what [`encode`] writes.
pub(super) fn encoded_len(needs: &[Need]) -> usize {
    needs.iter().fold(4usize, |bytes, need| {
        bytes
            .saturating_add(NEED_HEADER_BYTES)
            .saturating_add(need.component.name().len())
    })
}

/// Writes section 11's payload.
///
/// # Errors
///
/// More than 65,535 needs, a component that is no system family, a version of 0, or needs out of
/// their order or repeated.
pub(super) fn encode(needs: &[Need], out: &mut Vec<u8>) -> Result<(), Error> {
    let count = u16::try_from(needs.len()).map_err(|_| Error::Field("the count of needs"))?;
    check(needs)?;
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    for need in needs {
        let name = need.component.name();
        // Every name of the catalogue is shorter than 256 bytes.
        out.push(u8::try_from(name.len()).unwrap_or(u8::MAX));
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(&need.version.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    Ok(())
}

/// Reads section 11's payload.
///
/// # Errors
///
/// A reserved byte other than 0, a name that is empty, no UTF-8 or no system family, a version of 0,
/// needs out of their order or repeated, or a count the payload does not hold.
pub(super) fn read(reader: &mut Reader<'_>) -> Result<Vec<Need>, Error> {
    let count = usize::from(reader.u16()?);
    if reader.u16()? != 0 {
        return Err(Error::Reserved);
    }
    // Every need takes at least its header and one byte of name.
    if count.saturating_mul(NEED_HEADER_BYTES + 1) > reader.remaining() {
        return Err(Error::Truncated);
    }
    let mut needs = Vec::new();
    needs.try_reserve_exact(count).map_err(|_| Error::Memory)?;
    for _ in 0..count {
        let length = usize::from(reader.u8()?);
        if reader.take(3)?.iter().any(|byte| *byte != 0) {
            return Err(Error::Reserved);
        }
        let version = reader.u32()?;
        let component = core::str::from_utf8(reader.take(length)?)
            .ok()
            .and_then(Component::from_name)
            .ok_or(Error::Field("the name of a needed system family"))?;
        needs.push(Need { component, version });
    }
    check(&needs)?;
    Ok(needs)
}

/// System families alone, each at a version above 0, ordered by the bytes of their names, each once.
fn check(needs: &[Need]) -> Result<(), Error> {
    if !needs.iter().all(|need| need.component.is_system_family()) {
        return Err(Error::Field("the name of a needed system family"));
    }
    if needs.iter().any(|need| need.version == 0) {
        return Err(Error::Field("the version of a needed system family"));
    }
    let ordered = |pair: &[Need]| pair[0].component.name() < pair[1].component.name();
    if needs.windows(2).all(ordered) {
        Ok(())
    } else {
        Err(Error::Field("the order of the needs"))
    }
}
