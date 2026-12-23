//! The components of a runtime (specification 52 RC-40 to RC-45; specification 34 Appendix H.3): the
//! one closed list of their names. A runtime reports the components compiled into it, a chip file
//! lists those of the chip's released firmware, and a program needs some of them: the system families
//! that its library code calls, and the board I/O and the services that its configuration uses.

use core::fmt;

/// A component of a runtime, in the order of specification 34 Appendix H.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Component {
    /// The engine, this crate: the kernel that runs the program image, its tasks and cycles, and the
    /// process image.
    Engine,
    /// The system family of sockets, for library code (specification 52 RC-12).
    Net,
    /// The system family of serial ports.
    Serial,
    /// The system family of CAN buses.
    Can,
    /// The system family of raw Ethernet frames.
    EthernetFrames,
    /// The system family of the OPC UA stack.
    OpcuaStack,
    /// The `gpio` driver's board I/O.
    Gpio,
    /// The `analog` driver's board I/O.
    Analog,
    /// The `counter` driver's board I/O.
    Counter,
    /// The `pwm` driver's board I/O.
    Pwm,
    /// The control connection and its protocol.
    Control,
    /// Live Values: read, write, force and release.
    LiveValues,
    /// Debugging (specification 13).
    Debug,
    /// Program loading, including online change.
    Deploy,
    /// Access rights: tokens, roles and pairing, TLS and signed deployment.
    Access,
    /// Traces and the flight recorder (specification 48 RU-59).
    Traces,
    /// The identify request (specification 11).
    Identify,
    /// Discovery (specification 34 ARCH-12), with Bluetooth devices.
    Discovery,
    /// The web pages and the HMI.
    WebHmi,
    /// The OPC UA server (specification 34 SERVICE-03).
    OpcuaServer,
    /// The Beckhoff ADS server.
    AdsServer,
    /// The mesh (specification 34 ARCH-12).
    Mesh,
    /// The runtime cloud and the fleet.
    Cloud,
    /// The historian with its alerts, and the Prometheus metrics.
    Observability,
    /// OpenOT telemetry (specification 34 SERVICE-04).
    Openot,
    /// Simulation (specification 34 SERVICE-05).
    Simulation,
}

impl Component {
    /// Every component, in the order of the catalogue.
    pub const ALL: [Self; 26] = [
        Self::Engine,
        Self::Net,
        Self::Serial,
        Self::Can,
        Self::EthernetFrames,
        Self::OpcuaStack,
        Self::Gpio,
        Self::Analog,
        Self::Counter,
        Self::Pwm,
        Self::Control,
        Self::LiveValues,
        Self::Debug,
        Self::Deploy,
        Self::Access,
        Self::Traces,
        Self::Identify,
        Self::Discovery,
        Self::WebHmi,
        Self::OpcuaServer,
        Self::AdsServer,
        Self::Mesh,
        Self::Cloud,
        Self::Observability,
        Self::Openot,
        Self::Simulation,
    ];

    /// The component's name, as a chip file, `capabilities` and a program image write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::Net => "net",
            Self::Serial => "serial",
            Self::Can => "can",
            Self::EthernetFrames => "ethernet-frames",
            Self::OpcuaStack => "opcua-stack",
            Self::Gpio => "gpio",
            Self::Analog => "analog",
            Self::Counter => "counter",
            Self::Pwm => "pwm",
            Self::Control => "control",
            Self::LiveValues => "live-values",
            Self::Debug => "debug",
            Self::Deploy => "deploy",
            Self::Access => "access",
            Self::Traces => "traces",
            Self::Identify => "identify",
            Self::Discovery => "discovery",
            Self::WebHmi => "web-hmi",
            Self::OpcuaServer => "opcua-server",
            Self::AdsServer => "ads-server",
            Self::Mesh => "mesh",
            Self::Cloud => "cloud",
            Self::Observability => "observability",
            Self::Openot => "openot",
            Self::Simulation => "simulation",
        }
    }

    /// The component named `name`; none for a name that the catalogue does not hold.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|component| component.name() == name)
    }

    /// Whether the component is a system family, which library code calls (specification 52 RC-41).
    #[must_use]
    pub const fn is_system_family(self) -> bool {
        matches!(
            self,
            Self::Net | Self::Serial | Self::Can | Self::EthernetFrames | Self::OpcuaStack
        )
    }

    /// The component's version in this release: a runtime that has it implements every function of the
    /// versions 1 to this one (specification 52 RC-41).
    #[must_use]
    pub const fn version(self) -> u32 {
        1
    }
}

/// A component that a program needs, at `version` or a later one (specification 52 RC-42).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    /// The component.
    pub component: Component,
    /// The lowest version that serves the program.
    pub version: u32,
}

impl Need {
    /// The need of `component` at its first version, which is what a configuration needs.
    #[must_use]
    pub const fn of(component: Component) -> Self {
        Self {
            component,
            version: 1,
        }
    }

    /// Checks the need against a runtime of this release that has `components`.
    ///
    /// # Errors
    ///
    /// [`Unmet`] when the runtime lacks the component or implements only an earlier version of it.
    pub fn check(self, components: &[Component]) -> Result<(), Unmet> {
        let implemented = components
            .contains(&self.component)
            .then(|| self.component.version());
        self.check_version(implemented)
    }

    /// Checks the need against a runtime that implements the component at the version `implemented`, as
    /// its `capabilities` says, or lacks it: a runtime of another release may have a later version.
    ///
    /// # Errors
    ///
    /// [`Unmet`] when the runtime lacks the component or implements only an earlier version of it.
    pub fn check_version(self, implemented: Option<u32>) -> Result<(), Unmet> {
        if implemented.is_some_and(|version| version >= self.version) {
            return Ok(());
        }
        Err(Unmet {
            need: self,
            implemented,
        })
    }
}

/// A need that a runtime does not meet; its text is the refusal of a program image (specification 44
/// §10.2, step 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmet {
    /// The need.
    pub need: Need,
    /// The version of the component that the runtime implements; none when it lacks the component.
    pub implemented: Option<u32>,
}

impl fmt::Display for Unmet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.need.component.name();
        match self.implemented {
            Some(version) => write!(
                f,
                "the program needs {name} version {}, this runtime implements version {version}",
                self.need.version
            ),
            None => write!(
                f,
                "the program needs {name}, which this runtime does not implement"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Component, Need, Unmet};
    use alloc::string::ToString;

    /// The names of the catalogue, copied from specification 34 Appendix H.3 in its order, the five
    /// system families of specification 52 RC-41 after the engine. Catches a component that is
    /// missing, spelled otherwise or in another group: a chip file, a reply and an image name it by
    /// this text.
    #[test]
    fn the_catalogue_is_the_specifications() {
        let names = [
            "engine",
            "net",
            "serial",
            "can",
            "ethernet-frames",
            "opcua-stack",
            "gpio",
            "analog",
            "counter",
            "pwm",
            "control",
            "live-values",
            "debug",
            "deploy",
            "access",
            "traces",
            "identify",
            "discovery",
            "web-hmi",
            "opcua-server",
            "ads-server",
            "mesh",
            "cloud",
            "observability",
            "openot",
            "simulation",
        ];
        assert_eq!(Component::ALL.map(Component::name), names);
        for (place, name) in names.into_iter().enumerate() {
            let component = Component::from_name(name).expect("a component of the catalogue");
            assert_eq!(component.name(), name);
            assert_eq!(component.is_system_family(), (1..=5).contains(&place));
            assert_eq!(
                component.version(),
                1,
                "H.3: every component is at version 1"
            );
        }
        for unknown in ["", "Net", "network", "communication", "modbus-rtu"] {
            assert_eq!(Component::from_name(unknown), None, "{unknown:?}");
        }
    }

    /// Specification 52 RC-41 and RC-42: a runtime that implements version `n` serves a need of the
    /// versions 1 to `n`, and one that lacks the component serves none. The runtime here has `net` at
    /// this release's version 1; the refusals are specification 44's words (§10.2, step 5). Catches a
    /// later version taken as met, a missing component taken as an old one, and a component found by
    /// its place in the list.
    #[test]
    fn a_need_is_met_by_the_component_at_its_version_or_a_later_one() {
        let has = [Component::Gpio, Component::Net];
        let net = |version| Need {
            component: Component::Net,
            version,
        };
        assert_eq!(net(1).check(&has), Ok(()));
        assert_eq!(
            net(2).check(&has),
            Err(Unmet {
                need: net(2),
                implemented: Some(1),
            })
        );
        assert_eq!(
            Need::of(Component::Pwm).check(&has),
            Err(Unmet {
                need: Need {
                    component: Component::Pwm,
                    version: 1,
                },
                implemented: None,
            })
        );
        // A later release's runtime with `net` at version 3 serves a program that needs version 2.
        assert_eq!(net(2).check_version(Some(3)), Ok(()));
        assert_eq!(net(2).check_version(Some(2)), Ok(()));
        let words = |need: Need| need.check(&has).expect_err("unmet").to_string();
        assert_eq!(
            words(net(2)),
            "the program needs net version 2, this runtime implements version 1"
        );
        assert_eq!(
            words(Need::of(Component::Pwm)),
            "the program needs pwm, which this runtime does not implement"
        );
    }
}
