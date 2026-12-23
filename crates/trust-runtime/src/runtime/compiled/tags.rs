//! The MQTT tags of a compiled program on a computer (specification 44 §13.3; specification 32): a
//! tag bound at a process-image address that the program does not bind lies past the program's own
//! process image, in bytes that the drivers read and drive with the image, and the boundaries of
//! the scan copy it from and to its variable. A variable that a driver fills keeps its own value
//! while the driver has nothing for it (specification 32 §5): its bytes start each scan with that
//! value, and it takes them only where the drivers changed them. The output bytes follow the
//! program's own outputs and those that the safe state names: those of a scan count from its commit
//! on, and a safe state hands out the last committed ones (specification 11 §6.6).

use std::sync::{Arc, Mutex, MutexGuard};

use smol_str::SmolStr;
use trust_runtime_core::io_image::{read_flat_image, write_flat_image, IoValueCodec};
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::value::Value;

use super::super::io_subsystem::KeptOutputs;
use super::super::socket_subsystem::Written;
use super::named::ProgramNames;
use super::CompiledRuntime;
use crate::error::RuntimeError;
use crate::io::{IoAddress, IoSize, MqttTagLink};
use crate::memory::IoArea;

/// The process-image bytes past the program's own, which the MQTT tags bind.
#[derive(Debug, Default)]
pub(crate) struct ExtraImages {
    pub(crate) inputs: Vec<u8>,
    /// The output bytes of the scan that commits, which its drivers take.
    pub(crate) outputs: Vec<u8>,
    /// The output bytes that the drivers last took.
    pub(crate) committed: Vec<u8>,
    /// Where the output bytes begin in the image that the drivers get
    /// ([`CompiledRuntime::tags_start`]).
    pub(crate) outputs_start: usize,
    /// The input bytes as the scan started, before its drivers read.
    before: Vec<u8>,
}

impl ExtraImages {
    /// Extends the images to the ends of `tags`.
    pub(super) fn reach(&mut self, tags: &[TagLink]) {
        for tag in tags {
            let end = end(&tag.address);
            let image = match tag.area {
                IoArea::Input => &mut self.inputs,
                _ => &mut self.outputs,
            };
            if image.len() < end {
                image.resize(end, 0);
            }
        }
        self.committed.resize(self.outputs.len(), 0);
    }

    /// Where the output bytes begin behind `image`, the program's outputs: at its end when no tag
    /// binds one.
    pub(super) fn start(&self, image: &[u8]) -> usize {
        if self.outputs.is_empty() {
            image.len()
        } else {
            self.outputs_start
        }
    }

    /// The drivers took the scan's output bytes.
    pub(super) fn commit(&mut self) {
        self.committed.clone_from(&self.outputs);
    }
}

/// The extra images, which the process I/O and the boundaries of the scan share; only the scan
/// thread takes them.
pub(crate) type SharedExtraImages = Arc<Mutex<ExtraImages>>;

/// The extra images, also after a thread that held them panicked: they stay valid bytes.
pub(crate) fn lock(images: &Mutex<ExtraImages>) -> MutexGuard<'_, ExtraImages> {
    images
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A tag's variable, and where its value lies in the extra image of its area.
#[derive(Debug, Clone)]
pub(crate) struct TagLink {
    /// The place among the drivers of `io.toml` of the driver whose mapping it is.
    place: usize,
    name: SmolStr,
    area: IoArea,
    /// The address within the extra image.
    address: IoAddress,
    codec: IoValueCodec,
}

/// What an output holds right after an online change, before the changed program's first cycle, which
/// a safe state that comes then hands out.
#[derive(Debug)]
pub(super) enum HeldOutput {
    /// What its driver took last, as the changed program's image holds it.
    Taken(Value),
    /// Nothing: its driver keeps the outputs that it took last, and took none that the output holds.
    Nothing,
    /// The value that the change gave the variable.
    Variable,
}

/// The bytes that the output tags of `tags` reach in the extra output image.
pub(super) fn output_bytes<'t>(tags: impl Iterator<Item = &'t TagLink>) -> usize {
    tags.filter(|tag| tag.area == IoArea::Output)
        .map(|tag| end(&tag.address))
        .max()
        .unwrap_or(0)
}

/// The bytes of the process image area `area` of `image`.
pub(super) fn image_bytes(image: &Image<'_>, area: IoArea) -> usize {
    let id = match area {
        IoArea::Input => trust_plc_abi::AREA_INPUTS,
        IoArea::Output => trust_plc_abi::AREA_OUTPUTS,
        IoArea::Memory => trust_plc_abi::AREA_MARKERS,
    };
    image
        .area_length(id)
        .and_then(|length| usize::try_from(length).ok())
        .unwrap_or(0)
}

/// The bytes a value of `size` takes in an image.
fn width(size: IoSize) -> u32 {
    match size {
        IoSize::Bit | IoSize::Byte => 1,
        IoSize::Word => 2,
        IoSize::DWord => 4,
        IoSize::LWord => 8,
        IoSize::Bytes(bytes) => bytes,
    }
}

/// The byte after `address`.
fn end(address: &IoAddress) -> usize {
    let end = address.byte.saturating_add(width(address.size));
    usize::try_from(end).unwrap_or(usize::MAX)
}

impl CompiledRuntime {
    /// The bytes of the program's own process image of `area`.
    #[must_use]
    pub fn process_image_bytes(&self, area: IoArea) -> usize {
        image_bytes(&self.image.image(), area)
    }

    /// The process-image addresses at which the program binds the variable whose symbol is
    /// `symbol`.
    #[must_use]
    pub fn bound_addresses(&self, symbol: u32) -> Vec<IoAddress> {
        self.names().bound_addresses(symbol)
    }

    /// The representation in a process image of the variable whose symbol is `symbol`, as the
    /// program's own bindings have it.
    #[must_use]
    pub fn io_codec(&self, symbol: u32) -> IoValueCodec {
        self.names().io_codec(symbol)
    }

    /// Where the tags' bytes of `area` begin with the program `program`: past its own image and the
    /// running program's, which the drivers go on getting after an online change (specification 44
    /// §12.2), and an output past every output that the safe state names, which a stop or a fault
    /// writes whether the program declares it or not (specification 32 §5).
    pub(super) fn tags_start(&self, program: &ProgramNames<'_>, area: IoArea) -> usize {
        let running = self.cycle.program();
        let own = program.process_image_bytes(area);
        if area == IoArea::Input {
            return own.max(running.inputs.len());
        }
        let named = self.cycle.settings().safe_outputs.iter();
        named
            .map(|(address, _)| end(address))
            .fold(own.max(running.outputs.len()), usize::max)
    }

    /// Binds the MQTT tags of `links`, those of the driver at `place` of `io.toml`, which lie past
    /// the program's own process image: the drivers read and drive their bytes with the image from
    /// now on, and each scan writes an input tag's value into its variable after the drivers read
    /// the inputs and an output tag's variable into its bytes after the scan.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] for a link before the first byte of the tags or in the marker
    /// image.
    pub fn link_mqtt_tags(
        &mut self,
        place: usize,
        links: &[MqttTagLink],
    ) -> Result<(), RuntimeError> {
        let [inputs, outputs] =
            [IoArea::Input, IoArea::Output].map(|area| self.tags_start(&self.names(), area));
        let tags = tag_links(place, inputs, outputs, links)?;
        let mut images = lock(&self.extra);
        images.outputs_start = outputs;
        images.reach(&tags);
        drop(images);
        self.tags.extend(tags);
        Ok(())
    }

    /// What `output`, a variable that the driver at `place` of `io.toml` publishes in the program
    /// `changed` of an online change, holds right after the change: what that driver took for it last,
    /// `kept` when it keeps its outputs, converted as the change converts a value (specification 44
    /// §12.2; specification 32 §5).
    pub(super) fn held_output(
        &self,
        changed: &ProgramNames<'_>,
        place: usize,
        output: &PublishedOutput<'_>,
        kept: Option<&KeptOutputs>,
    ) -> HeldOutput {
        match self.taken_output(changed, place, output, kept) {
            Some(taken) => HeldOutput::Taken(taken),
            None if kept.is_some() => HeldOutput::Nothing,
            None => HeldOutput::Variable,
        }
    }

    /// The value of [`Self::held_output`] that the driver took; none for a variable that no driver
    /// holds, and for a value that the changed variable's type does not hold.
    fn taken_output(
        &self,
        changed: &ProgramNames<'_>,
        place: usize,
        output: &PublishedOutput<'_>,
        kept: Option<&KeptOutputs>,
    ) -> Option<Value> {
        let names = self.names();
        let symbol = names.program_variable(output.name)?.symbol;
        let mut running = outputs(&self.tags).filter(|tag| tag.place == place);
        let (codec, bytes) = match running.find(|tag| tag.name.eq_ignore_ascii_case(output.name)) {
            Some(tag) => {
                let bytes = match kept {
                    Some(kept) => read_flat_image(&kept.mapped, &tag.address),
                    None => read_flat_image(&lock(&self.extra).committed, &tag.address),
                };
                (tag.codec.clone(), bytes)
            }
            None => {
                let mut own = names.bound_addresses(symbol).into_iter();
                let address =
                    own.find(|address| address.area == IoArea::Output && address.path.len() <= 1)?;
                let image = kept.map_or(self.cycle.committed_outputs(), |kept| &kept.own);
                (names.io_codec(symbol), read_flat_image(image, &address))
            }
        };
        let value = codec.decode(bytes.ok()?).ok()?;
        let new = changed.program_variable(output.name)?.symbol;
        let value = changed.kept_value(new, &names, symbol, &value)?;
        output.codec.encode(value, output.size).ok()
    }

    /// Puts `tags`, those of an online change's program, in the place of the runtime's, whose bytes
    /// are gone. An output tag goes on with what it holds ([`Self::held_output`]): a safe state that
    /// comes before the changed program's first scan hands it out. The input tags take their
    /// variables' values as that scan starts.
    pub(super) fn replace_mqtt_tags(&mut self, tags: Vec<(TagLink, HeldOutput)>) {
        let (tags, held): (Vec<_>, Vec<_>) = tags.into_iter().unzip();
        let mut images = ExtraImages {
            outputs_start: self.tags_start(&self.names(), IoArea::Output),
            ..ExtraImages::default()
        };
        images.reach(&tags);
        for (tag, held) in tags.iter().zip(held) {
            if tag.area != IoArea::Output {
                continue;
            }
            // A value that the image does not hold fails the scan that captures it.
            let _ = match held {
                HeldOutput::Taken(taken) => {
                    write_flat_image(&mut images.committed, &tag.address, taken)
                }
                HeldOutput::Nothing => Ok(()),
                HeldOutput::Variable => capture(tag, &mut images.committed, self.cycle.program()),
            };
        }
        self.cycle.process_io().keep_mapped(&images.committed);
        *lock(&self.extra) = images;
        self.tags = tags;
    }
}

/// A variable that an `mqtt` driver publishes, as the changed program's image holds it.
pub(super) struct PublishedOutput<'a> {
    /// The variable's full name.
    pub(super) name: &'a str,
    pub(super) codec: &'a IoValueCodec,
    pub(super) size: IoSize,
}

impl TagLink {
    /// The variable that the tag, an output tag, publishes; none for an input tag.
    pub(super) fn published(&self) -> Option<PublishedOutput<'_>> {
        (self.area == IoArea::Output).then(|| PublishedOutput {
            name: &self.name,
            codec: &self.codec,
            size: self.address.size,
        })
    }
}

/// The tags of `links`, those of the driver at `place` of `io.toml`, each with its address within the
/// extra image of its area: from the byte `inputs_start` of the input image and `outputs_start` of
/// the output image on ([`CompiledRuntime::tags_start`]).
///
/// # Errors
///
/// [`RuntimeError::InvalidConfig`] for a link before those bytes or in the marker image.
pub(super) fn tag_links(
    place: usize,
    inputs_start: usize,
    outputs_start: usize,
    links: &[MqttTagLink],
) -> Result<Vec<TagLink>, RuntimeError> {
    links
        .iter()
        .map(|link| {
            let area = link.address.area;
            let start = match area {
                IoArea::Output => outputs_start,
                _ => inputs_start,
            };
            let base = u32::try_from(start).unwrap_or(u32::MAX);
            let byte = link
                .address
                .byte
                .checked_sub(base)
                .filter(|_| area != IoArea::Memory)
                .ok_or_else(|| {
                    RuntimeError::InvalidConfig(
                        format!(
                            "MQTT tag '{}' lies within the program's process image",
                            link.name
                        )
                        .into(),
                    )
                })?;
            Ok(TagLink {
                place,
                name: link.name.clone(),
                area,
                address: IoAddress {
                    byte,
                    path: vec![byte],
                    ..link.address.clone()
                },
                codec: link.codec.clone(),
            })
        })
        .collect()
}

/// The tags of `tags` that the drivers fill.
fn inputs(tags: &[TagLink]) -> impl Iterator<Item = &TagLink> {
    tags.iter().filter(|tag| tag.area == IoArea::Input)
}

/// The tags of `tags` that the drivers drive.
fn outputs(tags: &[TagLink]) -> impl Iterator<Item = &TagLink> {
    tags.iter().filter(|tag| tag.area == IoArea::Output)
}

/// Writes the value of `tag`'s variable, encoded, into the extra image `image` of its area.
fn capture(
    tag: &TagLink,
    image: &mut Vec<u8>,
    variables: &dyn CompiledVariables,
) -> Result<(), RuntimeError> {
    let value = tag
        .codec
        .encode(variables.read_named(&tag.name)?, tag.address.size)?;
    write_flat_image(image, &tag.address, value)
}

/// Puts the own value of each input tag's variable into the extra input image as a scan starts,
/// before its drivers read: a driver that has nothing for a tag leaves the variable that value
/// (specification 32 §5). A variable whose value the image does not hold leaves the bytes as they
/// are.
pub(super) fn hold_input_tags(
    tags: &[TagLink],
    images: &Mutex<ExtraImages>,
    variables: &dyn CompiledVariables,
) {
    if tags.is_empty() {
        return;
    }
    let mut images = lock(images);
    let images = &mut *images;
    for tag in inputs(tags) {
        let _ = capture(tag, &mut images.inputs, variables);
    }
    images.before.clone_from(&images.inputs);
}

/// Writes the value of each input tag whose bytes the drivers changed, decoded from the extra input
/// image, into its variable: after the drivers read the inputs, before the program samples them.
/// The variables that it wrote are the scan's changes for a cycle trace (specification 48 RU-59).
pub(super) fn apply_input_tags(
    tags: &[TagLink],
    images: &Mutex<ExtraImages>,
    variables: &mut dyn CompiledVariables,
) -> Result<Vec<Written>, RuntimeError> {
    let images = lock(images);
    let mut written = Vec::new();
    for tag in inputs(tags) {
        let read = read_flat_image(&images.inputs, &tag.address)?;
        if read == read_flat_image(&images.before, &tag.address)? {
            continue;
        }
        variables.write_named(&tag.name, &tag.codec.decode(read)?)?;
        written.push(Written::Output(tag.name.clone()));
    }
    Ok(written)
}

/// Writes each output tag's variable, encoded, into the extra output image: after the scan,
/// before the outputs reach the drivers. The bytes that the drivers hold stay until they took
/// these ([`ExtraImages::commit`]).
pub(super) fn capture_output_tags(
    tags: &[TagLink],
    images: &Mutex<ExtraImages>,
    variables: &dyn CompiledVariables,
) -> Result<(), RuntimeError> {
    let mut images = lock(images);
    for tag in outputs(tags) {
        capture(tag, &mut images.outputs, variables)?;
    }
    Ok(())
}
