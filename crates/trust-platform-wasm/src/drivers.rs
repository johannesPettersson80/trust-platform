//! The drivers of a record that the host's process image takes the place of (specification 44
//! NX-17): the host gives and takes the whole image, so the instance runs no driver of a project's
//! `io.toml`.

use trust_runtime_core::deployment::IoDriver;
use trust_runtime_services::chip::process_io::unsupported_driver;

/// The drivers that touch no real I/O and leave the image to the host. `loopback` is not among
/// them: it would copy the outputs to the inputs, and the host's inputs take their place.
const HOST_IMAGE: [&str; 4] = ["simulated", "sim", "noop", "none"];

/// Checks that the enabled drivers of a record are all ones the host's image takes the place of.
///
/// # Errors
///
/// For the first other enabled driver, the text a chip gives for a driver it does not carry out
/// (specification 34 ARCH-13).
pub fn check(drivers: &[IoDriver]) -> Result<(), String> {
    match drivers.iter().find(|driver| {
        driver.enabled
            && !HOST_IMAGE
                .iter()
                .any(|name| driver.name.trim().eq_ignore_ascii_case(name))
    }) {
        Some(driver) => Err(unsupported_driver(&driver.name, "WebAssembly host")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
