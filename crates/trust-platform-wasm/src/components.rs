//! The components of the WebAssembly runtime (specification 34 Appendix H.3 and D.6; specification 52
//! RC-41).

use trust_runtime_core::components::Component;

/// The components compiled into the module, which its `capabilities` reports. It has no board I/O,
/// the host giving and taking the process image, and no network.
pub const COMPONENTS: &[Component] = &[
    Component::Engine,
    Component::Control,
    Component::LiveValues,
    Component::Debug,
    Component::Deploy,
    Component::Traces,
];

#[cfg(test)]
mod tests {
    use super::COMPONENTS;

    /// Specification 44 §4.6: the toolchain bundle's list of the module's components has one
    /// `<name> <version>` per line, ordered by name, and is the list that the module reports, since the
    /// build checks a `--target wasm` project against it (specification 34 §5.1.1). Catches a component
    /// that joins or leaves the module without the list, with which a project would build that the module
    /// refuses.
    #[test]
    fn the_toolchain_bundles_list_is_the_modules() {
        let mut lines: Vec<String> = COMPONENTS
            .iter()
            .map(|component| format!("{} {}\n", component.name(), component.version()))
            .collect();
        lines.sort();
        assert_eq!(include_str!("../COMPONENTS"), lines.concat());
    }
}
