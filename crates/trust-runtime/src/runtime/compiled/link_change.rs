//! The links of a running program through an online change (specification 11 §6.7.1): preparation
//! finds in the changed program every variable that the runtime's links bind by name, as a start
//! does, and the commit gives each link the changed program's. The sessions and the connections go
//! on.

use smol_str::SmolStr;
use trust_runtime_core::error::{LinkPlace, LinksUnfit, UnfitPoint};
use trust_runtime_core::native::variables::CompiledVariables;

use super::named::ProgramNames;
use super::tags::{output_bytes, tag_links, HeldOutput, PublishedOutput, TagLink};
use super::CompiledRuntime;
use crate::error::RuntimeError;
use crate::io::{unfit_mqtt_tags, IoAddress, MqttPoints, MqttTags, TagStorage};
use crate::memory::IoArea;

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
    /// with what it holds right after the change.
    tags: Vec<(TagLink, HeldOutput)>,
    /// The outputs that the program declares at an address and that a driver publishes which keeps the
    /// outputs that it took last: the driver's place in `io.toml`, the address and what it holds.
    kept: Vec<(usize, IoAddress, HeldOutput)>,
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
        let mut points = Vec::new();
        self.bind_links(changed, &mut points).map_err(|error| {
            let why = match error {
                RuntimeError::InvalidConfig(why) => why,
                other => other.to_string().into(),
            };
            self.unfit_connections(changed, &mut points);
            RuntimeError::LinksUnfit(Box::new(LinksUnfit { why, points }))
        })
    }

    /// Add the connections' unfit points after the mappings the MQTT drivers already refused.
    fn unfit_connections(&self, changed: &ProgramNames<'_>, unfit: &mut Vec<UnfitPoint>) {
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
    }

    /// Where the MQTT tags of `changed` begin.
    fn tag_storage(&self, changed: &ProgramNames<'_>) -> TagStorage {
        let [inputs, outputs] =
            [IoArea::Input, IoArea::Output].map(|area| self.tags_start(changed, area));
        TagStorage::past(inputs, outputs)
    }

    fn bind_links(
        &self,
        changed: &ProgramNames<'_>,
        unfit: &mut Vec<UnfitPoint>,
    ) -> Result<ChangedLinks, RuntimeError> {
        let refused = |why: String| RuntimeError::InvalidConfig(why.into());
        let mut storage = self.tag_storage(changed);
        let (inputs, outputs) = (storage.input, storage.output);
        let mut mqtt = Vec::with_capacity(self.mqtt.len());
        let mut first = None;
        for driver in &self.mqtt {
            match unfit_mqtt_tags(changed, &driver.params, &mut storage) {
                Ok(bound) => mqtt.push(bound),
                Err((error, tags)) => {
                    first.get_or_insert(error);
                    unfit.extend(tags.into_iter().map(|variable| UnfitPoint {
                        protocol: "mqtt",
                        link: LinkPlace::Driver(driver.place),
                        variable,
                    }));
                }
            }
        }
        if let Some(error) = first {
            return Err(error);
        }
        let (mut tags, mut own) = (Vec::new(), Vec::new());
        for (driver, bound) in self.mqtt.iter().zip(&mqtt) {
            let place = driver.place;
            let kept = self.cycle.process_io().kept_outputs(place);
            for tag in tag_links(place, inputs, outputs, &bound.links)? {
                let held = tag.published().map_or(HeldOutput::Nothing, |output| {
                    self.held_output(changed, place, &output, kept.as_ref())
                });
                tags.push((tag, held));
            }
            let Some(kept) = &kept else { continue };
            for output in &bound.direct_outputs {
                let published = PublishedOutput {
                    name: &output.name,
                    codec: &output.codec,
                    size: output.address.size,
                };
                let held = self.held_output(changed, place, &published, Some(kept));
                own.push((place, output.address.clone(), held));
            }
        }
        Ok(ChangedLinks {
            mqtt,
            tags,
            kept: own,
            s7: self.s7.bindings_in(changed)?,
            enip: self.enip.bindings_in(changed).map_err(refused)?,
            ads: self.ads.bindings_in(changed).map_err(refused)?,
            opcua: self.opcua_client.bindings_in(changed)?,
        })
    }

    /// Gives the images that a stop or a fault hands the drivers room for the outputs of a changed
    /// program, `own` bytes and the bytes that the tags of its `links` bind (specification 34 §11.3, the
    /// lines, check 2).
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] when the computer has no memory for them.
    pub(super) fn reserve_outputs_of(
        &mut self,
        changed: &ProgramNames<'_>,
        links: &ChangedLinks,
        own: usize,
    ) -> Result<(), RuntimeError> {
        let mapped = output_bytes(links.tags.iter().map(|(tag, _)| tag));
        let start = self.tag_storage(changed).output;
        self.reserve_driver_outputs(own, start, mapped)
    }

    /// Gives each link what it binds in the program that the online change has just started.
    pub(super) fn rebind_links(&mut self, links: ChangedLinks) {
        self.replace_mqtt_tags(links.tags);
        for (place, address, held) in links.kept {
            self.cycle.process_io().keep_output(place, &address, held);
        }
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
        // What a global that begins anew holds now is the changed program's start and no change to write
        // (specification 11, "Points that are read and written" item 4).
        let program = self.cycle.program_mut();
        self.enip.program_changed(program);
        self.ads.note_starting_values(program);
        self.opcua_client.note_starting_values(program);
    }
}

#[cfg(test)]
mod tests;
