//! The components of the STM32U5A9's firmware (specification 34 Appendix H.3; specification 52 RC-41).

use trust_runtime_core::components::Component;

/// The components compiled into the firmware, which `[firmware] components` of
/// `chips/stm32u5a9.toml` lists, as a host test checks. It keeps no program store yet, so it does not
/// hold `deploy`.
pub const COMPONENTS: &[Component] = &[
    Component::Engine,
    Component::Gpio,
    Component::Control,
    Component::LiveValues,
    Component::Debug,
    Component::Traces,
];
