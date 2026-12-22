//! The firmware folder of a chip (specification 34 TARGET-04): the files that the first install writes
//! through the chip's own boot loader. Every truST release carries the folder of each chip that it
//! installs beside its programs, so an install needs no network and no file of the user's.

use std::path::{Path, PathBuf};

/// The files of a chip's firmware folder, in the order they are written.
pub const FIRMWARE_FILES: [&str; 3] = ["bootloader.bin", "partitions.bin", "firmware.bin"];

/// The firmware folder of `chip` that came with the truST program at `program`, `firmware/<chip>`
/// beside it; none when a file of it is missing.
#[must_use]
pub fn firmware_beside(program: &Path, chip: &str) -> Option<PathBuf> {
    // A program on the PATH is often a link to the folder that holds the release.
    let program = program.canonicalize().ok()?;
    let folder = program.parent()?.join("firmware").join(chip);
    FIRMWARE_FILES
        .iter()
        .all(|file| folder.join(file).is_file())
        .then_some(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TARGET-04: the firmware that truST carries is the folder beside its own program, also when that
    /// program was started through a link. Catches an install that takes a folder with a file missing,
    /// which would leave the chip without a boot loader or a program to boot.
    #[test]
    fn the_firmware_of_a_chip_lies_beside_the_program() {
        let root = std::env::temp_dir().join(format!("trust-chips-folder-{}", std::process::id()));
        let folder = root.join("release/firmware/esp32c6");
        std::fs::create_dir_all(&folder).expect("a folder");
        let program = root.join("release/trust-runtime");
        std::fs::write(&program, "").expect("a program");
        for file in ["bootloader.bin", "partitions.bin"] {
            std::fs::write(folder.join(file), "x").expect("a file");
        }
        assert_eq!(firmware_beside(&program, "esp32c6"), None);
        std::fs::write(folder.join("firmware.bin"), "x").expect("a file");
        let folder = folder.canonicalize().expect("the folder");
        assert_eq!(firmware_beside(&program, "esp32c6"), Some(folder.clone()));
        assert_eq!(firmware_beside(&program, "stm32u5a9"), None);
        #[cfg(unix)]
        {
            let link = root.join("trust-runtime");
            std::os::unix::fs::symlink(&program, &link).expect("a link");
            assert_eq!(firmware_beside(&link, "esp32c6"), Some(folder));
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
