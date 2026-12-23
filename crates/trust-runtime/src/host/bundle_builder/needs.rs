//! What a project needs of the runtime that it is built for (specification 34 §5.1.1, "Checks before a
//! program reaches a device"; specification 52 RC-43). The build checks it before it writes the image and
//! its record, so that a project that no runtime of its target could run is refused where it is built,
//! with the name of the component and of the chips that have it.

use anyhow::Context as _;
use trust_runtime_core::components::{Component, Need};
use trust_runtime_core::deployment::DeploymentRecord;

use crate::components::{has_landed, refusal};
use crate::native::{triple, Target, Toolchain};

/// A runtime of the release that runs the images of a target.
struct Runtime {
    /// What a refusal calls it, such as "the runtime of the esp32c6".
    name: String,
    /// The components it implements, each with its version.
    components: Vec<(Component, u32)>,
}

impl Runtime {
    /// The refusal of the first of `needs` that the runtime does not meet; none when it meets them all.
    fn refusal(&self, needs: &[Need]) -> Option<String> {
        let version = |component| {
            let mut parts = self.components.iter();
            parts
                .find(|(part, _)| *part == component)
                .map(|(_, version)| *version)
        };
        needs
            .iter()
            .find_map(|need| need.check_version(version(need.component)).err())
            .map(|unmet| refusal(unmet, &self.name))
    }
}

/// Refuses the project of the deployment record `record` for `target`, when it needs a component that no
/// runtime of the release for that target implements: the system families of its image, which the record
/// lists, and what its configuration needs. A chip's triple may serve several chips; one of them that
/// meets every need is enough, since the build names a processor and not a chip.
///
/// # Errors
///
/// The refusal, or a record, a chip file or a list of the toolchain that does not read.
pub(super) fn check(record: &[u8], target: Target, toolchain: &Toolchain) -> anyhow::Result<()> {
    let record = DeploymentRecord::decode(record).context("read the deployment record")?;
    let needs: Vec<Need> = record
        .needs
        .iter()
        .copied()
        .chain(record.configuration.needs())
        .collect();
    check_needs(&needs, &runtimes(target, toolchain)?)
}

fn check_needs(needs: &[Need], runtimes: &[Runtime]) -> anyhow::Result<()> {
    let mut refusals = Vec::new();
    for runtime in runtimes {
        match runtime.refusal(needs) {
            None => return Ok(()),
            Some(refusal) => refusals.push(refusal),
        }
    }
    match refusals.into_iter().next() {
        Some(refusal) => anyhow::bail!(refusal),
        // No chip file of this release names the target: the device's own check decides.
        None => Ok(()),
    }
}

/// The runtimes of the release for `target`: a computer's, which holds every component that has landed;
/// that of each chip whose file names the target, with the components that the file lists; and the
/// WebAssembly module, with those that the toolchain's list of it names.
fn runtimes(target: Target, toolchain: &Toolchain) -> anyhow::Result<Vec<Runtime>> {
    let of_this_release = |component: Component| (component, component.version());
    Ok(match target {
        Target::X86_64 | Target::Aarch64 | Target::Armv7 => vec![Runtime {
            name: "the runtime of a computer".into(),
            components: Component::ALL
                .into_iter()
                .filter(|component| has_landed(*component))
                .map(of_this_release)
                .collect(),
        }],
        Target::Wasm => vec![Runtime {
            name: "the WebAssembly runtime".into(),
            components: toolchain.wasm_components()?,
        }],
        Target::Rv32imac | Target::ThumbV8mMainHf => trust_chips::Catalog::embedded()?
            .chips()
            .iter()
            .filter(|chip| chip.processor.rust_target == triple(target))
            .map(|chip| Runtime {
                name: format!("the runtime of the {}", chip.identity.name),
                components: chip
                    .firmware
                    .components
                    .iter()
                    .map(|component| of_this_release(*component))
                    .collect(),
            })
            .collect(),
    })
}

#[cfg(test)]
#[path = "needs_tests.rs"]
mod tests;
