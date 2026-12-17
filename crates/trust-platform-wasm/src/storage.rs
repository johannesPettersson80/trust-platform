//! The host's durable storage (specification 44 NX-19, `read` and `write`): the program slots, the
//! checkpoint slots, and the two sectors each of the device settings and the pairings. The host
//! keeps bytes as they are written, and [`crate::flash`] programs and erases them as a flash does.
//! The shared stores decide what is written where, and check and recover what they read.

use trust_runtime_core::ports::ProgramFlash;
use trust_runtime_core::retain::checkpoint::{CheckpointFlash, FlashError, FlashGeometry, Slot};
use trust_runtime_services::flash_record::SectorFlash;

use crate::abi;
use crate::flash::{self, AreaBytes};
use crate::interface::SECTOR_BYTES;

/// The host's storage through the interface's `read` and `write`.
struct Host;

impl AreaBytes for Host {
    fn read(&mut self, area: u32, offset: u32, bytes: &mut [u8]) -> bool {
        abi::read_area(area, offset, bytes)
    }

    fn write(&mut self, area: u32, offset: u32, bytes: &[u8]) -> bool {
        abi::write_area(area, offset, bytes)
    }
}

/// Two slots of the host's storage, areas `first` and `first + 1`: the program slots or the
/// checkpoint slots.
#[derive(Debug, Clone, Copy)]
pub struct Slots {
    first: u32,
    geometry: FlashGeometry,
}

impl Slots {
    /// The slots from area `first`, each of `geometry`.
    pub fn new(first: u32, geometry: FlashGeometry) -> Self {
        Self { first, geometry }
    }

    fn area(self, slot: Slot) -> u32 {
        self.first + u32::from(slot == Slot::B)
    }

    fn read_slot(self, slot: Slot, offset: u32, bytes: &mut [u8]) -> Result<(), FlashError> {
        abi::read_area(self.area(slot), offset, bytes)
            .then_some(())
            .ok_or(FlashError::Read)
    }

    fn program_slot(self, slot: Slot, offset: u32, bytes: &[u8]) -> Result<(), FlashError> {
        let slot_len = self.geometry.slot_len();
        flash::program(&mut Host, self.area(slot), slot_len, offset, bytes)
            .then_some(())
            .ok_or(FlashError::Program)
    }

    fn erase_slot(self, slot: Slot, offset: u32) -> Result<(), FlashError> {
        let unit = self.geometry.erase_unit();
        flash::erase(
            &mut Host,
            self.area(slot),
            self.geometry.slot_len(),
            offset,
            unit,
        )
        .then_some(())
        .ok_or(FlashError::Erase)
    }
}

impl ProgramFlash for Slots {
    fn geometry(&self) -> FlashGeometry {
        self.geometry
    }

    fn read(&mut self, slot: Slot, offset: u32, bytes: &mut [u8]) -> Result<(), FlashError> {
        self.read_slot(slot, offset, bytes)
    }

    fn program(&mut self, slot: Slot, offset: u32, bytes: &[u8]) -> Result<(), FlashError> {
        self.program_slot(slot, offset, bytes)
    }

    fn erase(&mut self, slot: Slot, offset: u32) -> Result<(), FlashError> {
        self.erase_slot(slot, offset)
    }
}

impl CheckpointFlash for Slots {
    fn geometry(&self) -> FlashGeometry {
        self.geometry
    }

    fn read(&mut self, slot: Slot, offset: u32, bytes: &mut [u8]) -> Result<(), FlashError> {
        self.read_slot(slot, offset, bytes)
    }

    fn program(&mut self, slot: Slot, offset: u32, bytes: &[u8]) -> Result<(), FlashError> {
        self.program_slot(slot, offset, bytes)
    }

    fn erase(&mut self, slot: Slot, offset: u32) -> Result<(), FlashError> {
        self.erase_slot(slot, offset)
    }
}

/// Two sectors of 4,096 bytes of the host's storage, areas `first` and `first + 1`: the device
/// settings' or the pairings'.
#[derive(Debug, Clone, Copy)]
pub struct Sectors {
    first: u32,
}

impl Sectors {
    /// The sectors from area `first`.
    pub fn new(first: u32) -> Self {
        Self { first }
    }

    fn area(self, sector: usize, error: FlashError) -> Result<u32, FlashError> {
        match sector {
            0 | 1 => Ok(self.first + u32::from(sector == 1)),
            _ => Err(error),
        }
    }
}

impl SectorFlash for Sectors {
    fn sector_bytes(&self) -> usize {
        SECTOR_BYTES as usize
    }

    fn read(&mut self, sector: usize, bytes: &mut [u8]) -> Result<(), FlashError> {
        abi::read_area(self.area(sector, FlashError::Read)?, 0, bytes)
            .then_some(())
            .ok_or(FlashError::Read)
    }

    fn erase(&mut self, sector: usize) -> Result<(), FlashError> {
        let area = self.area(sector, FlashError::Erase)?;
        flash::erase(&mut Host, area, SECTOR_BYTES, 0, SECTOR_BYTES)
            .then_some(())
            .ok_or(FlashError::Erase)
    }

    fn program(&mut self, sector: usize, bytes: &[u8]) -> Result<(), FlashError> {
        let area = self.area(sector, FlashError::Program)?;
        flash::program(&mut Host, area, SECTOR_BYTES, 0, bytes)
            .then_some(())
            .ok_or(FlashError::Program)
    }
}
