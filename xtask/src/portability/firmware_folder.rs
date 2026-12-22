//! The firmware folder of a chip (specification 34 TARGET-04): the files that the first install writes
//! through the chip's own boot loader, made from the firmware that `build-firmware` linked. Every
//! release carries the folder, and the chip bench installs the same files.
use anyhow::{ensure, Context, Result};
use espflash::flasher::{FlashData, FlashSettings, FlashSize};
use espflash::image_format::idf::IdfBootloaderFormat;
use espflash::target::{Chip, XtalFrequency};
use std::{fs, path::Path};
use trust_chips::{ChipFile, FIRMWARE_FILES};

/// The partition of the first firmware slot, which the first install writes.
const FIRST_SLOT: &str = "ota_0";

/// Writes the firmware folder of `chip` as `<parent>/<chip>`, from the linked firmware `elf` and the
/// boot loader and the partition table of its crate. Answers whether truST installs the chip that
/// way.
pub(super) fn write(crate_dir: &Path, chip: &ChipFile, elf: &[u8], parent: &Path) -> Result<bool> {
    let (target, flash_size) = match chip.identity.name.as_str() {
        "esp32c6" => (Chip::Esp32c6, FlashSize::_8Mb),
        _ => return Ok(false),
    };
    let flash = FlashData::new(
        FlashSettings::new(None, Some(flash_size), None),
        0,
        None,
        target,
        XtalFrequency::_40Mhz,
    );
    let bootloader = crate_dir.join("bootloader/bootloader.bin");
    let image = IdfBootloaderFormat::new(
        elf,
        &flash,
        Some(&crate_dir.join("partitions.csv")),
        Some(&bootloader),
        None,
        Some(FIRST_SLOT),
    )
    .context("make the chip's firmware image")?;
    let partitions = image
        .partition_table()
        .to_bin()
        .context("write the partition table")?;
    let firmware = image
        .ota_segments()
        .next()
        .context("the firmware image is empty")?;
    ensure!(
        firmware.addr == chip.layout.firmware.start,
        "the partition table places the firmware at {:#x}, the chip file at {:#x}",
        firmware.addr,
        chip.layout.firmware.start
    );
    let folder = parent.join(&chip.identity.name);
    fs::create_dir_all(&folder)?;
    let bootloader = fs::read(&bootloader).context("read the chip's boot loader")?;
    let files: [&[u8]; 3] = [&bootloader, &partitions, &firmware.data];
    for (name, bytes) in FIRMWARE_FILES.iter().zip(files) {
        fs::write(folder.join(name), bytes)
            .with_context(|| format!("write {name} of the firmware folder"))?;
    }
    Ok(true)
}
