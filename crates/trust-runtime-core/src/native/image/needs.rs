//! The needs `NEEDS` (specification 44 §5.15; specification 52 RC-42): the system families that the
//! module's library code calls, each with the lowest version that serves it. The table lies before
//! `SIGN`, so the signature covers it with the module.

use super::records::u32_at;
use super::{record, Image, ImageError, Record, SectionId};
use crate::components::{Component, Need};

/// One need: 8 bytes (specification 44 §5.15, `NEEDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeedRecord {
    /// The system family's name, a string offset.
    pub name: u32,
    /// The lowest version of it that the program needs.
    pub version: u32,
}

impl Record for NeedRecord {
    const SECTION: SectionId = SectionId::Needs;
    const BYTES: usize = 8;
    fn read(bytes: &[u8]) -> Self {
        Self {
            name: u32_at(bytes, 0),
            version: u32_at(bytes, 4),
        }
    }
    fn write(&self, out: &mut [u8]) {
        out[0..4].copy_from_slice(&self.name.to_le_bytes());
        out[4..8].copy_from_slice(&self.version.to_le_bytes());
    }
}

impl<'a> Image<'a> {
    /// The system families that the program needs, in the order of their names; none for an image
    /// without the table. [`Image::check_tables`] refuses an image with a record that this leaves out.
    pub fn needs(&self) -> impl Iterator<Item = Need> + 'a {
        let image = *self;
        self.section(SectionId::Needs)
            .and_then(|_| self.table::<NeedRecord>().ok())
            .into_iter()
            .flat_map(|needs| needs.iter())
            .filter_map(move |need| {
                Some(Need {
                    component: image.system_family(&need)?,
                    version: need.version,
                })
            })
    }

    /// The system family that `need` names.
    fn system_family(&self, need: &NeedRecord) -> Option<Component> {
        Component::from_name(self.string(need.name)?).filter(|family| family.is_system_family())
    }

    /// The table with library code alone, never empty and as long as its section, each name a string of
    /// the pool that names a system family of specification 34 Appendix H.3, each version above 0, and
    /// the records ordered by the bytes of the name, each once (specification 44 §10.2, step 5). An image
    /// without the table needs no system family.
    pub(super) fn check_needs(&self) -> Result<(), ImageError> {
        if self.section(SectionId::Needs).is_none() {
            return Ok(());
        }
        if !self.has_library_code() {
            return Err(ImageError::MissingSection(SectionId::Families));
        }
        let needs = self.table::<NeedRecord>()?;
        // A count that leaves records out would hide a need.
        let section = self.section_bytes(SectionId::Needs);
        if needs.is_empty() || needs.section_bytes() != section.len() {
            return Err(ImageError::Table(SectionId::Needs));
        }
        let mut previous = "";
        for (index, need) in (0u32..).zip(needs.iter()) {
            let refused = |reason| record(SectionId::Needs, index, reason);
            let family = self
                .system_family(&need)
                .ok_or_else(|| refused("name of no system family"))?;
            if need.version == 0 {
                return Err(refused("version 0"));
            }
            if previous >= family.name() {
                return Err(refused("out of order or repeated"));
            }
            previous = family.name();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "needs_tests.rs"]
mod tests;
