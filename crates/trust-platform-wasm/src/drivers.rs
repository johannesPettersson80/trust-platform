//! The drivers of a record that the host's process image takes the place of (specification 44
//! NX-17): the host gives and takes the whole image, so the instance runs no driver of a project's
//! `io.toml`.

use trust_runtime_core::deployment::IoDriver;
use trust_runtime_services::chip::process_io::unsupported_driver;
use trust_runtime_services::simulation::leaves_the_image_alone;

/// Checks that the enabled drivers of a record are all ones the host's image takes the place of: those
/// that touch no real I/O and leave the image alone. `loopback` is not among them: it would copy the
/// outputs to the inputs, and the host's inputs take their place.
///
/// # Errors
///
/// For the first other enabled driver, the text a chip gives for a driver it does not carry out
/// (specification 34 ARCH-13).
pub fn check(drivers: &[IoDriver]) -> Result<(), String> {
    match drivers
        .iter()
        .find(|driver| driver.enabled && !leaves_the_image_alone(&driver.name))
    {
        Some(driver) => Err(unsupported_driver(&driver.name, "WebAssembly host")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
