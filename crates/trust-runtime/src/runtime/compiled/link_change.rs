//! The links of a running program through an online change (specification 11 §6.7.1): preparation
//! finds in the changed program every variable that the runtime's links bind by name, as a start
//! does, and the commit gives each link the changed program's. The sessions and the connections go
//! on.

use smol_str::SmolStr;
use trust_runtime_core::error::{LinkPlace, LinksUnfit, UnfitPoint};
use trust_runtime_core::native::variables::CompiledVariables;

use super::named::ProgramNames;
use super::tags::{tag_links, TagLink};
use super::CompiledRuntime;
use crate::error::RuntimeError;
use crate::io::{resolve_compiled_mqtt_tag_mappings, MqttPoints, MqttTags, TagStorage};
use crate::memory::IoArea;
use crate::value::Value;

/// An `mqtt` driver of the runtime with tag mappings (specification 32 §5).
pub(super) struct MqttTagDriver {
    /// Its place among the drivers of `io.toml`.
    pub(super) place: usize,
    /// Its parameters of `io.toml`, with the mappings.
    pub(super) params: toml::Value,
    /// The running driver's points.
    pub(super) points: MqttPoints,
}

/// A point of a connection that does not fit a changed program.
pub(in crate::runtime) struct UnfitVariable {
    /// The connection's name.
    pub(in crate::runtime) connection: SmolStr,
    /// The variable, as the connection's configuration names it.
    pub(in crate::runtime) variable: SmolStr,
}

/// What the runtime's links bind in the program of an online change, each kind of link in the
/// order in which the runtime has them.
pub(super) struct ChangedLinks {
    /// Each `mqtt` driver's points.
    mqtt: Vec<MqttTags>,
    /// The tags of all of them that the program does not bind in its process image, an output tag
    /// with what the drivers hold of its variable.
    tags: Vec<(TagLink, Option<Value>)>,
    s7: Vec<Vec<crate::s7::Binding>>,
    enip: Vec<Vec<crate::enip::Binding>>,
    ads: Vec<Vec<crate::ads::AdsBinding>>,
    opcua: Vec<Vec<crate::opcua::OpcUaClientBinding>>,
}

impl CompiledRuntime {
    /// What the runtime's links bind in `changed`, the program of an online change.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::LinksUnfit`] when the changed program does not declare a variable, or declares it
    /// with a type that the link does not take: the start's words for the first one, and the points of
    /// all.
    pub(super) fn links_in(
        &self,
        changed: &ProgramNames<'_>,
    ) -> Result<ChangedLinks, RuntimeError> {
        self.bind_links(changed).map_err(|error| {
            let why = match error {
                RuntimeError::InvalidConfig(why) => why,
                other => other.to_string().into(),
            };
            let points = self.unfit_points(changed);
            RuntimeError::LinksUnfit(Box::new(LinksUnfit { why, points }))
        })
    }

    /// Every point of the runtime's links that does not fit `changed`, each bound alone.
    fn unfit_points(&self, changed: &ProgramNames<'_>) -> Vec<UnfitPoint> {
        let mut unfit = Vec::new();
        for driver in &self.mqtt {
            let tags = crate::io::unfit_mqtt_tags(changed, &driver.params);
            unfit.extend(tags.into_iter().map(|variable| UnfitPoint {
                protocol: "mqtt",
                link: LinkPlace::Driver(driver.place),
                variable,
            }));
        }
        let connections = [
            ("s7", self.s7.unfit_in(changed)),
            ("enip", self.enip.unfit_in(changed)),
            ("ads", self.ads.unfit_in(changed)),
            ("opcua_client", self.opcua_client.unfit_in(changed)),
        ];
        for (protocol, points) in connections {
            unfit.extend(points.into_iter().map(|point| UnfitPoint {
                protocol,
                link: LinkPlace::Connection(point.connection),
                variable: point.variable,
            }));
        }
        unfit
    }

    fn bind_links(&self, changed: &ProgramNames<'_>) -> Result<ChangedLinks, RuntimeError> {
        let refused = |why: String| RuntimeError::InvalidConfig(why.into());
        let [inputs, outputs] =
            [IoArea::Input, IoArea::Output].map(|area| self.tags_start(changed, area));
        let mut storage = TagStorage::past(inputs, outputs);
        let mqtt = self
            .mqtt
            .iter()
            .map(|driver| resolve_compiled_mqtt_tag_mappings(changed, &driver.params, &mut storage))
            .collect::<Result<Vec<_>, _>>()?;
        let mut tags = Vec::new();
        for (driver, bound) in self.mqtt.iter().zip(&mqtt) {
            let kept = self.cycle.process_io().kept_outputs(driver.place);
            for tag in tag_links(inputs, outputs, &bound.links)? {
                let held =
                    (tag.area() == IoArea::Output).then(|| self.held_output(&tag, kept.as_ref()));
                tags.push((tag, held.flatten()));
            }
        }
        Ok(ChangedLinks {
            mqtt,
            tags,
            s7: self.s7.bindings_in(changed)?,
            enip: self.enip.bindings_in(changed).map_err(refused)?,
            ads: self.ads.bindings_in(changed).map_err(refused)?,
            opcua: self.opcua_client.bindings_in(changed)?,
        })
    }

    /// Gives each link what it binds in the program that the online change has just started.
    pub(super) fn rebind_links(&mut self, links: ChangedLinks) {
        self.replace_mqtt_tags(links.tags);
        for (driver, tags) in self.mqtt.iter().zip(links.mqtt) {
            let dropped = driver
                .points
                .change(tags.typed.input_points, tags.typed.output_points);
            // A direct input whose message counts no more takes the value that the change gave its
            // variable, in place of the message's bytes (specification 32 §5).
            let program = self.cycle.program_mut();
            for (_, name) in tags
                .direct_inputs
                .iter()
                .filter(|(point, _)| dropped.contains(point))
            {
                if let Ok(value) = program.read_named(name) {
                    let _ = program.write_named(name, &value);
                }
            }
        }
        self.s7.rebind(links.s7);
        self.enip.rebind(links.enip);
        self.ads.rebind(links.ads);
        self.opcua_client.rebind(links.opcua);
    }
}

#[cfg(test)]
mod tests;
