//! The components of a computer's runtime (specification 34 Appendix H.3; specification 52 RC-41 and
//! RC-44): what its `capabilities` reports, and what a program and its configuration may need.

use trust_runtime_core::components::{Component, Need};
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
