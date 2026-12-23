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
