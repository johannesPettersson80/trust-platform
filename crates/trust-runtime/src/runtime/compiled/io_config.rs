//! A project's `io.toml` on a compiled program (specification 44 §8.8): the enabled drivers in their
//! order, each with the link it runs (specification 42, §2) and an MQTT driver's tag mappings
//! bound to the program's variables first (§13.3). The start builds the drivers of this plan, and
//! `trust-runtime validate`, which builds none, finds from it the composed drivers that would fill
//! the same input bytes (specification 11 §6.5).

use std::path::Path;

use smol_str::SmolStr;
use trust_runtime_services::io_drivers::mqtt::MqttParams;

use super::super::io_subsystem::bytes_before;
use super::link_change::MqttTagDriver;
use super::CompiledRuntime;
use crate::config::IoConfig;
use crate::error::RuntimeError;
use crate::io::{InputOverlap, IoDriver, IoDriverRegistry, MqttIoDriver, TagStorage};
use crate::memory::IoArea;

/// One enabled driver of `io.toml` as the start adds it.
struct PlannedDriver {
    /// Its name in `io.toml`.
    name: SmolStr,
    /// The link it runs (specification 42, §2).
    link: Option<String>,
    /// The number of its settings as the file holds them.
    settings: u64,
    /// Its parameters, an MQTT driver's tag mappings resolved to points (specification 32 §5).
    params: toml::Value,
    /// An MQTT driver's configuration.
    mqtt: Option<PlannedMqtt>,
}

/// An MQTT driver's configuration (specification 32 §5).
struct PlannedMqtt {
    /// Its place among the drivers of `io.toml`.
    place: usize,
    /// Its parameters of `io.toml`, with its tag mappings, which an online change resolves again.
    configured: toml::Value,
    /// Its typed points, with the values that the variables of its tags can hold (§6).
    typed: MqttParams,
}

impl CompiledRuntime {
    /// Takes `io`, a project's `io.toml`, as trust-runtime starts a compiled program
    /// (specification 44 §8.8): its safe outputs, and each enabled driver after the others, an MQTT
    /// driver with its tag mappings bound to the program's variables first (§13.3). `project` is the
    /// folder of the project's files, where the files lie that a driver names by a relative path
    /// (specification 32 §3).
    ///
    /// # Errors
    ///
    /// The error of a tag mapping or a driver that does not build, and that of a safe state which the
    /// program's outputs cannot take (specification 34 STATE-02).
    pub fn add_io_config(&mut self, io: &IoConfig, project: &Path) -> Result<(), RuntimeError> {
        self.set_io_safe_state(io.safe_state.clone());
        let registry = IoDriverRegistry::default_registry();
        for driver in self.plan_io_drivers(io, project)? {
            let (name, started) = match driver.mqtt {
                Some(mqtt) => (
                    registry
                        .canonical_name(driver.name.as_str())
                        .unwrap_or(driver.name),
                    self.start_mqtt_driver(mqtt)?,
                ),
                None => match registry.build(driver.name.as_str(), &driver.params)? {
                    Some(spec) => (spec.name, spec.driver),
                    None => continue,
                },
            };
            self.cycle.process_io_mut().add_configured_driver(
                name,
                driver.link.map(SmolStr::from),
                Some(driver.settings),
                started,
            );
        }
        self.reserve_safe_state()
    }

    /// The MQTT driver of `mqtt`, its worker started. An online change gives a driver with tag
    /// mappings the points that they have in the changed program.
    fn start_mqtt_driver(&mut self, mqtt: PlannedMqtt) -> Result<Box<dyn IoDriver>, RuntimeError> {
        let maps = mqtt.typed.maps_variables();
        let driver = MqttIoDriver::from_typed(mqtt.typed)?;
        if maps {
            self.mqtt.push(MqttTagDriver {
                place: mqtt.place,
                params: mqtt.configured,
                points: driver.points(),
            });
        }
        Ok(Box::new(driver))
    }

    /// The composed drivers of `io` that would fill the same bytes of the input image, from their
    /// parameters alone, as `trust-runtime validate` reports them (specification 11 §6.5): each
    /// enabled driver's declared bytes (specification 42, §5 item 4), in their order, within the
    /// image the driver would get: the program's own, for a driver with MQTT mappings with their
    /// storage after it. It builds no driver.
    ///
    /// # Errors
    ///
    /// The error of a tag mapping, a driver the registry does not know or parameters it refuses.
    pub fn io_config_input_overlaps(
        &mut self,
        io: &IoConfig,
    ) -> Result<Vec<InputOverlap>, RuntimeError> {
        // The places do not depend on where the drivers' files lie.
        let planned = self.plan_io_drivers(io, Path::new(""))?;
        let registry = IoDriverRegistry::default_registry();
        let inputs = self.driver_input_len();
        let outputs = self.process_image_bytes(IoArea::Output);
        let declared = planned
            .iter()
            .map(|driver| {
                let name = driver
                    .link
                    .as_deref()
                    .map_or_else(|| driver.name.clone(), SmolStr::new);
                let bytes = match &driver.mqtt {
                    // The mappings of one variable have one place, which the points alone say.
                    Some(mqtt) => crate::io::declared_inputs::mqtt(&mqtt.typed),
                    None => {
                        registry.declared_inputs(driver.name.as_str(), &driver.params, outputs)?
                    }
                };
                let mqtt = driver.mqtt.as_ref();
                let reach = if mqtt.is_some_and(|mqtt| mqtt.typed.maps_variables()) {
                    inputs.whole
                } else {
                    inputs.own
                };
                Ok((name, bytes_before(bytes, reach)))
            })
            .collect::<Result<Vec<_>, RuntimeError>>()?;
        Ok(crate::io::input_overlaps(&declared, inputs.whole))
    }

    /// The enabled drivers of `io` in their order, as the start adds them. Each runs the link
    /// Devices & Connections names it by (specification 42, §2), and a driver switched off in
    /// `io.toml` reads Disabled (§3 item 1). An MQTT driver's tag mappings are resolved against
    /// the program and the bytes past its image that they bind are bound now, so that the image
    /// the drivers see has its final size (§13.3).
    fn plan_io_drivers(
        &mut self,
        io: &IoConfig,
        project: &Path,
    ) -> Result<Vec<PlannedDriver>, RuntimeError> {
        let mut planned = Vec::new();
        // Each driver's tags lie past those of the drivers before it (specification 32 §5).
        let outputs = self.tags_start(&self.names(), IoArea::Output);
        let mut storage = TagStorage::past(
            self.driver_input_len().whole,
            self.driver_output_len().max(outputs),
        );
        for (position, driver) in io.drivers.iter().enumerate() {
            let link = crate::io::io_link_name(driver.name.as_str(), position);
            if !driver.enabled {
                if let Some(link) = link {
                    self.add_disabled_link(link);
                }
                continue;
            }
            let params = crate::io::params_in_project(&driver.name, &driver.params, project);
            let (params, mqtt) = if crate::io::takes_tag_mappings(driver.name.as_str()) {
                let tags = crate::io::resolve_compiled_mqtt_tag_mappings(
                    &self.names(),
                    &params,
                    &mut storage,
                )?;
                self.link_mqtt_tags(position, &tags.links)?;
                let mqtt = PlannedMqtt {
                    place: position,
                    configured: params,
                    typed: tags.typed,
                };
                (tags.params, Some(mqtt))
            } else {
                (params, None)
            };
            planned.push(PlannedDriver {
                name: driver.name.clone(),
                link,
                settings: driver.settings_number(),
                params,
                mqtt,
            });
        }
        Ok(planned)
    }
}
