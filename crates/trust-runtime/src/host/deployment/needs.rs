//! What a program needs, checked against the device that is to run it before any of it is sent
//! (specification 34 §5.1.1, "Checks before a program reaches a device"; specification 52 RC-43): the
//! device's own check, with the components and the capabilities that its `capabilities` reports, in the
//! words with which it admits a record. A program that the device would refuse for them erases no slot.
//!
//! The tool reads the needs of a program that this release built, with its own record. What does not read,
//! and what another release built, goes to the device as it is, whose checks say what is wrong with it
//! (specification 44 §10.2, steps 1 to 5).

use serde_json::Value;
use trust_plc_abi::INTERFACE_VERSION;
use trust_runtime_client::ControlClient;
use trust_runtime_core::components::{Component, Need};
use trust_runtime_core::deployment::{AdmissionRefusal, Capabilities, DeploymentRecord};
use trust_runtime_core::native::image::{Image, Target};
use trust_runtime_core::native::library::{library_hash, PROGRAM_LIBRARY};
use trust_runtime_services::capabilities::reported_capabilities;
use trust_runtime_services::installation::decode_sequenced;

use super::step_failed;

/// A device of an earlier release, which runs no program that this one built (specification 44 §10.2,
/// step 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EarlierRelease;

impl std::fmt::Display for EarlierRelease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "the runtime is of an earlier truST release, which runs no program of this one: update the \
             runtime, or build the project with the runtime's release",
        )
    }
}

impl std::error::Error for EarlierRelease {}

/// Checks the program of `container` against the device of `client`: what its code needs, what the
/// configuration of its record needs, and that the record says the same of the code as the image does. A
/// computer keeps its own configuration beside a record that names no resource (specification 34 §11.2),
/// which then needs nothing.
///
/// # Errors
///
/// The refusal, or a device that does not say what it implements.
pub(super) fn check_container(client: &mut ControlClient, container: &[u8]) -> anyhow::Result<()> {
    let Ok(container) = decode_sequenced(container) else {
        return Ok(());
    };
    let program = container.installed.program;
    let record = DeploymentRecord::decode(container.installed.record).ok();
    let record = record.filter(|record| record.is_of(program));
    let (Some(image), Some(record)) = (of_this_release(program), record) else {
        return Ok(());
    };
    record.agrees_with(&image)?;
    let configuration = &record.configuration;
    let computer = Target::from_raw(image.header().target).is_some_and(Target::is_computer);
    let taken = !(computer && configuration.resource_name.is_empty());
    let configured = configuration.needs().filter(|_| taken);
    check(
        client,
        record.contracts.capabilities,
        image.needs().chain(configured),
    )
}

/// Checks the program image `image` of an online change, which keeps the configuration that the device
/// runs with, against the device of `client`.
///
/// # Errors
///
/// Those of [`check_container`].
pub(super) fn check_image(client: &mut ControlClient, image: &[u8]) -> anyhow::Result<()> {
    let Some(image) = of_this_release(image) else {
        return Ok(());
    };
    let required = if image.header().reads_wall_clock() {
        Capabilities::WALL_CLOCK
    } else {
        Capabilities::NONE
    };
    check(client, required, image.needs())
}

/// The image in `bytes` when it reads with its tables and this release built it: for its kernel interface
/// and with its program library.
fn of_this_release(bytes: &[u8]) -> Option<Image<'_>> {
    let image = Image::parse(bytes).ok()?;
    image.check_tables().ok()?;
    let header = image.header();
    let library = library_hash(PROGRAM_LIBRARY, Target::from_raw(header.target)?);
    let ours =
        u32::from(header.interface_version) == INTERFACE_VERSION && header.library == library;
    ours.then_some(image)
}

/// Checks the capabilities that a program requires, `required`, and its `needs` against the
/// `capabilities` of the device. A device that reports no components is of a release before this one, and
/// runs no program that this one built (specification 44 §10.2, step 2).
fn check(
    client: &mut ControlClient,
    required: Capabilities,
    needs: impl Iterator<Item = Need>,
) -> anyhow::Result<()> {
    let reply = client
        .request("capabilities", None)
        .map_err(|error| step_failed("capabilities", &error))?;
    let components = reply["components"].as_array().ok_or(EarlierRelease)?;
    let missing = required.missing_from(reported_capabilities(&reply["capabilities"]));
    if !missing.is_empty() {
        return Err(AdmissionRefusal::Capability(missing).into());
    }
    for need in needs {
        need.check_version(version_in(components, need.component))
            .map_err(AdmissionRefusal::Component)?;
    }
    Ok(())
}

/// The version of `component` in `components`, the list of a device's `capabilities`; none when the list
/// does not name it.
fn version_in(components: &[Value], component: Component) -> Option<u32> {
    let listed = components
        .iter()
        .find(|listed| listed["name"] == component.name())?;
    u32::try_from(listed["version"].as_u64()?).ok()
}

#[cfg(test)]
#[path = "needs_tests.rs"]
pub(crate) mod tests;
