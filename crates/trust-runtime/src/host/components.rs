//! The components of a computer's runtime (specification 34 Appendix H.3; specification 52 RC-41 and
//! RC-44): what its `capabilities` reports, and what a program and its configuration may need.

use trust_runtime_core::components::{Component, Need, Unmet};
use trust_runtime_core::deployment::{admit_needs, configuration_needs, DeviceDescriptor};

use crate::config::{IoConfig, RuntimeConfig};
use crate::error::RuntimeError;

/// The components compiled into this runtime. It holds every component that has landed and that the
/// computer's operating system can hold: the drivers of `analog`, `counter` and `pwm` use Linux's own
/// device files, and OpenOT's records go into a memory that Unix programs share. A system family joins
/// the list with the step of specification 52 that brings its implementation.
pub const COMPONENTS: &[Component] = &[
    Component::Engine,
    Component::Gpio,
    #[cfg(target_os = "linux")]
    Component::Analog,
    #[cfg(target_os = "linux")]
    Component::Counter,
    #[cfg(target_os = "linux")]
    Component::Pwm,
    Component::Control,
    Component::LiveValues,
    Component::Debug,
    Component::Deploy,
    Component::Access,
    Component::Traces,
    Component::Identify,
    Component::Discovery,
    Component::WebHmi,
    #[cfg(feature = "opcua-wire")]
    Component::OpcuaServer,
    #[cfg(feature = "ads-server")]
    Component::AdsServer,
    Component::Mesh,
    Component::Cloud,
    Component::Observability,
    #[cfg(unix)]
    Component::Openot,
    Component::Simulation,
];

/// Whether a release's runtime for a computer holds `component`, unless its operating system cannot: a
/// component that has landed. A build for a computer checks a project against these, since its target
/// names a processor and not an operating system (specification 34 §5.1.1).
#[must_use]
pub fn has_landed(component: Component) -> bool {
    !component.is_system_family()
}

/// The refusal of a project that needs `unmet` from the runtime `runtime`, such as "the runtime of the
/// stm32u5a9", with the chips whose firmware has the component (specification 34 ARCH-14).
#[must_use]
pub fn refusal(unmet: Unmet, runtime: &str) -> String {
    let Unmet { need, implemented } = unmet;
    let name = need.component.name();
    let refusal = match implemented {
        Some(implemented) => format!(
            "the program needs {name} version {}, {runtime} implements {name} version {implemented}",
            need.version
        ),
        None => format!("the program needs {name}, which {runtime} does not implement"),
    };
    // The catalogue's own tests read its files, so none is left out here.
    let chips = trust_chips::Catalog::embedded()
        .map(|catalog| {
            let chips = catalog.chips_with(need.component);
            chips.into_iter().map(String::from).collect::<Vec<_>>()
        })
        .unwrap_or_default();
    // A chip file lists the components of this release's firmware, each at this release's version.
    if chips.is_empty() || need.version > need.component.version() {
        return refusal;
    }
    format!(
        "{refusal}; chips whose firmware has it: {}",
        chips.join(", ")
    )
}

/// Refuses what a program needs and this runtime lacks (specification 34 §5.1.1, admission step 5).
///
/// # Errors
///
/// [`RuntimeError::DeploymentRefused`] with the component.
pub(crate) fn admit(needs: impl IntoIterator<Item = Need>) -> Result<(), RuntimeError> {
    admit_needs(needs, &DeviceDescriptor::hosted(COMPONENTS))
}

/// Refuses a project whose configuration needs a component that this runtime lacks: the board I/O of
/// the enabled drivers of its `io.toml`, debugging and the flight recorder (specification 34 §5.1.1,
/// admission step 5). A start and a restart check it before a driver of the project starts.
///
/// # Errors
///
/// [`RuntimeError::DeploymentRefused`] with the component.
pub fn admit_configuration(runtime: &RuntimeConfig, io: &IoConfig) -> Result<(), RuntimeError> {
    let enabled = io.drivers.iter().filter(|driver| driver.enabled);
    admit(configuration_needs(
        enabled.map(|driver| driver.name.as_str()),
        runtime.control_debug_enabled,
        runtime.flight_recorder != 0,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::IoDriverConfig;

    /// Specification 34 Appendix H.3: the runtime that a release builds for Linux, with every feature,
    /// holds every component that has landed, so that a project that builds for a computer runs on Linux.
    /// Catches a component that joins one of the two lists alone.
    #[cfg(all(target_os = "linux", feature = "opcua-wire", feature = "ads-server"))]
    #[test]
    fn linux_holds_every_component_that_has_landed() {
        let landed = Component::ALL.into_iter().filter(|part| has_landed(*part));
        assert_eq!(COMPONENTS, landed.collect::<Vec<_>>());
    }

    /// Specification 34 §5.1.1 and ARCH-14: a refusal names the component, what lacks it and the chips
    /// whose files list it. Of the two chips the C6 alone drives PWM outputs (`chips/*.toml`), both read
    /// digital inputs, and neither finds devices; no chip has a later version than this release's. Catches
    /// a chip that is left out or that has not got the component, and an empty list of chips.
    #[test]
    fn a_refusal_names_the_component_and_the_chips_that_have_it() {
        let lacks = |component| Unmet {
            need: Need::of(component),
            implemented: None,
        };
        let u5 = "the runtime of the stm32u5a9";
        assert_eq!(
            refusal(lacks(Component::Pwm), u5),
            "the program needs pwm, which the runtime of the stm32u5a9 does not implement; chips whose \
             firmware has it: esp32c6"
        );
        assert_eq!(
            refusal(lacks(Component::Gpio), "the WebAssembly runtime"),
            "the program needs gpio, which the WebAssembly runtime does not implement; chips whose \
             firmware has it: esp32c6, stm32u5a9"
        );
        assert_eq!(
            refusal(lacks(Component::Discovery), u5),
            "the program needs discovery, which the runtime of the stm32u5a9 does not implement"
        );
        let later = Unmet {
            need: Need {
                component: Component::Gpio,
                version: 2,
            },
            implemented: Some(1),
        };
        assert_eq!(
            refusal(later, u5),
            "the program needs gpio version 2, the runtime of the stm32u5a9 implements gpio version 1"
        );
    }

    /// Specification 34 Appendix H.3 and §5.1.1, step 5: Linux drives every line of `gpio`, `analog`,
    /// `counter` and `pwm`; macOS and Windows drive none of the last three, whose drivers use Linux's
    /// device files, so a project with one of them is refused there with the component before any
    /// driver starts, and one whose driver is switched off starts. Catches a Mac that starts a
    /// project without its analog inputs, and one that refuses a project for a driver it never starts.
    #[test]
    fn a_projects_configuration_needs_the_lines_of_its_enabled_drivers() {
        let driver = |name: &str, enabled| IoDriverConfig {
            name: name.into(),
            params: toml::Value::Table(toml::map::Map::new()),
            enabled,
        };
        let settings = crate::bundle_template::render_runtime_toml(&"Controller".into(), 10);
        let runtime = RuntimeConfig::from_text(&settings).expect("the settings read");
        let admit = |name: &str, enabled| {
            let io = IoConfig {
                drivers: vec![driver("gpio", true), driver(name, enabled)],
                safe_state: crate::io::IoSafeState::default(),
            };
            admit_configuration(&runtime, &io)
        };
        for name in ["analog", "counter", "pwm"] {
            assert_eq!(admit(name, false), Ok(()));
            let enabled = admit(name, true);
            if cfg!(target_os = "linux") {
                assert_eq!(enabled, Ok(()));
            } else {
                assert_eq!(
                    enabled.expect_err("refused").to_string(),
                    format!(
                        "deployment refused: the program needs {name}, which the device does not \
                         implement"
                    )
                );
            }
        }
    }
}
