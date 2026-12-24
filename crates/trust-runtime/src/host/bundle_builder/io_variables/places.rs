//! What has a place in the process image already, and the variables that the program itself has there
//! (specification 11, "Values by name").

use std::ops::Range;
use std::path::Path;

use trust_runtime_services::io_drivers::modbus::PointType;
use trust_syntax::syntax::{SyntaxKind as K, SyntaxNode};

use super::super::collect_project_source_files;
use super::super::device_variables::{globals_in, is_own, key, written};
use crate::harness::{CompileSession, SourceFile};
use crate::io::{IoAddress, IoSize};
use crate::memory::IoArea;

/// The place of a value: its first byte, and the bit of it for a value of one bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) byte: u32,
    pub(super) bit: u8,
}

impl Place {
    /// The bytes that a value of `data_type` has at this place.
    pub(super) fn bytes(self, data_type: PointType) -> Range<u32> {
        self.byte..self.byte.saturating_add(data_type.image_bytes())
    }

    /// The bits that it has in each of them.
    fn bits(self, data_type: PointType) -> u8 {
        match data_type {
            PointType::Bool => 1 << (self.bit & 7),
            _ => ALL_BITS,
        }
    }

    /// The address of a value of `data_type` at this place, such as `%IW4`.
    pub(super) fn address(self, area: IoArea, data_type: PointType) -> IoAddress {
        let (size, bit, path) = match data_type.image_bytes() {
            1 => (IoSize::Bit, self.bit, vec![self.byte]),
            2 => (IoSize::Word, 0, vec![self.byte]),
            _ => (IoSize::DWord, 0, vec![self.byte]),
        };
        IoAddress {
            area,
            size,
            byte: self.byte,
            bit,
            path,
            wildcard: false,
        }
    }

    /// The place that `address` names for a value of `data_type`; `None` where it is of another size.
    pub(super) fn of(address: &IoAddress, data_type: PointType) -> Option<Self> {
        let place = Self {
            byte: address.byte,
            bit: address.bit,
        };
        (place.address(address.area, data_type) == *address).then_some(place)
    }

    /// Whether `address` names this value of `data_type` or a part of it.
    pub(super) fn holds(self, data_type: PointType, address: &IoAddress) -> bool {
        match (data_type, extent(address)) {
            (PointType::Bool, _) => {
                address.size == IoSize::Bit && address.byte == self.byte && address.bit == self.bit
            }
            (_, Some((_, bytes))) => {
                let own = self.bytes(data_type);
                own.start <= bytes.start && bytes.end <= own.end
            }
            _ => false,
        }
    }

    /// `address`, which names the value at this place or a part of it, once the value is at `to`.
    pub(super) fn moved(self, data_type: PointType, address: &IoAddress, to: Self) -> IoAddress {
        let mut moved = address.clone();
        moved.byte = to.byte + (address.byte - self.byte);
        if data_type == PointType::Bool {
            moved.bit = to.bit;
        }
        moved.path = vec![moved.byte];
        moved
    }
}

/// Every bit of a byte.
const ALL_BITS: u8 = u8::MAX;

/// What one direction of the process image holds: bytes, each with the bits of them that are taken.
#[derive(Debug, Default)]
pub(super) struct Taken(Vec<(Range<u32>, u8)>);

impl Taken {
    /// Takes `bytes` whole.
    pub(super) fn bytes(&mut self, bytes: Range<u32>) {
        if !bytes.is_empty() {
            self.0.push((bytes, ALL_BITS));
        }
    }

    /// Takes the place of a value of `data_type`.
    pub(super) fn value(&mut self, place: Place, data_type: PointType) {
        self.0.push((place.bytes(data_type), place.bits(data_type)));
    }

    /// Whether nothing has a bit of a value of `data_type` at `place`.
    pub(super) fn is_free(&self, place: Place, data_type: PointType) -> bool {
        let (bytes, bits) = (place.bytes(data_type), place.bits(data_type));
        !self.0.iter().any(|(other, taken)| {
            other.start < bytes.end && bytes.start < other.end && taken & bits != 0
        })
    }

    /// The next free place for a value of `data_type`: behind everything that has a place, and for a
    /// `bool` that follows the one at `before`, the next bit of the same byte while that is the last one.
    pub(super) fn next(&self, data_type: PointType, before: Option<Place>) -> Place {
        let end = self.0.iter().map(|(bytes, _)| bytes.end).max().unwrap_or(0);
        let beside = before
            .filter(|place| data_type == PointType::Bool && place.bit < 7)
            .filter(|place| place.byte.checked_add(1) == Some(end))
            .map(|place| Place {
                bit: place.bit + 1,
                ..place
            })
            .filter(|place| self.is_free(*place, data_type));
        beside.unwrap_or_else(|| Place {
            byte: end
                .checked_next_multiple_of(data_type.image_bytes())
                .unwrap_or(end),
            bit: 0,
        })
    }
}

/// The bytes that `address` names; none for `%M`, a hierarchical address and one without a place.
pub(super) fn extent(address: &IoAddress) -> Option<(IoArea, Range<u32>)> {
    let end = address.flat_byte_end().ok().flatten()?;
    (address.area != IoArea::Memory).then_some((address.area, address.byte..end))
}

/// A variable that the program itself has at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Located {
    /// Its name.
    pub(super) name: String,
    /// Its place.
    address: IoAddress,
    /// The bytes that it has, which for an array, a structure or a text are more than its address says.
    bytes: Range<u32>,
}

impl Located {
    /// Whether it has a part of what `address` names.
    fn shares(&self, address: &IoAddress) -> bool {
        let Some((area, bytes)) = extent(address) else {
            return false;
        };
        let overlaps = self.address.area == area
            && self.bytes.start < bytes.end
            && bytes.start < self.bytes.end;
        let is_bit = |of: &IoAddress| of.size == IoSize::Bit;
        let other_bit = is_bit(&self.address)
            && self.bytes.len() == 1
            && is_bit(address)
            && self.address.bit != address.bit;
        overlaps && !other_bit
    }
}

/// What the program of a project has in the process image, apart from the variables that truST declares
/// there for the devices.
#[derive(Debug, Default)]
pub(super) struct Program {
    /// The bytes of the inputs and outputs that it addresses.
    pub(super) bytes: Vec<(IoArea, Range<u32>)>,
    /// Its variables at a place: global ones, those of a program or a function block, and the ones that a
    /// configuration gives a place.
    variables: Vec<Located>,
}

impl Program {
    /// What the sources of `project` write, without the file `own` with truST's declarations.
    pub(super) fn written(project: &Path, own: &str) -> Self {
        Self::in_sources(&sources(project, own))
    }

    /// As [`Self::written`], and how far an array, a structure or a text reaches, which its address does
    /// not say and only a program without mistakes tells.
    pub(super) fn of(project: &Path, own: &str) -> Self {
        let sources = sources(project, own);
        let mut program = Self::in_sources(&sources);
        let language = crate::native::language_profile(project).unwrap_or_default();
        let session = CompileSession::from_sources(sources).with_language_profile(language);
        let Ok(declarations) = session.declarations() else {
            return program;
        };
        for binding in declarations.io().bindings() {
            let Some((area, bytes)) = extent(&binding.address) else {
                continue;
            };
            let called = binding.display_name.as_deref().unwrap_or_default();
            let called = key(called.rsplit('.').next().unwrap_or_default());
            for variable in &mut program.variables {
                if variable.address.area == area
                    && variable.bytes.start == bytes.start
                    && key(&variable.name) == called
                {
                    variable.bytes.end = variable.bytes.end.max(bytes.end);
                }
            }
            program.bytes.push((area, bytes));
        }
        program
    }

    fn in_sources(sources: &[SourceFile]) -> Self {
        let mut program = Self::default();
        for source in sources {
            let root = trust_syntax::parser::parse(&source.text).syntax();
            let addresses = addresses(&root);
            program.bytes.extend(addresses.iter().filter_map(extent));
            program.variables.extend(located(&root));
        }
        program
    }

    /// The variables whose place is exactly `address`.
    pub(super) fn at<'a>(&'a self, address: &'a IoAddress) -> impl Iterator<Item = &'a Located> {
        let has_it = move |variable: &&Located| variable.address == *address;
        self.variables.iter().filter(has_it)
    }

    /// The first variable that has `address` or a part of it.
    pub(super) fn sharing(&self, address: &IoAddress) -> Option<&Located> {
        let mut variables = self.variables.iter();
        variables.find(|variable| variable.shares(address))
    }
}

/// The sources of `project`, in which truST's own declarations have no place.
fn sources(project: &Path, own: &str) -> Vec<SourceFile> {
    let mut sources = collect_project_source_files(project, &[]).unwrap_or_default();
    for source in sources.iter_mut().filter(|source| is_own(source, own)) {
        source.text = without_places(&source.text);
    }
    sources
}

/// The variables that a source declares at a place, and those to which a configuration gives one.
fn located(root: &SyntaxNode) -> Vec<Located> {
    root.descendants()
        .filter(|node| matches!(node.kind(), K::VarDecl | K::ConfigInit))
        .filter_map(|declaration| {
            let place = declaration
                .children_with_tokens()
                .filter_map(|element| element.into_token())
                .find(|token| token.kind() == K::DirectAddress)?;
            let address = IoAddress::parse(place.text()).ok()?;
            let (_, bytes) = extent(&address)?;
            Some((declaration, address, bytes))
        })
        .flat_map(|(declaration, address, bytes)| {
            // `Main.Lamp` of a configuration is the variable `Lamp`.
            let name = |node: SyntaxNode| match node.kind() {
                K::Name => Some(written(&node)),
                K::AccessPath => written(&node).rsplit('.').next().map(str::to_owned),
                _ => None,
            };
            let names: Vec<String> = declaration.children().filter_map(name).collect();
            names.into_iter().map(move |name| Located {
                name,
                address: address.clone(),
                bytes: bytes.clone(),
            })
        })
        .collect()
}

/// The addresses that a source writes.
fn addresses(root: &SyntaxNode) -> Vec<IoAddress> {
    root.descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| token.kind() == K::DirectAddress)
        .filter_map(|token| IoAddress::parse(token.text()).ok())
        .collect()
}

/// The declarations of `text` without their places, for a program that is asked for its own.
fn without_places(text: &str) -> String {
    let variables: String = globals_in(text)
        .iter()
        .map(|global| format!("    {} : {};\n", global.name, global.data_type))
        .collect();
    if variables.is_empty() {
        String::new()
    } else {
        format!("VAR_GLOBAL\n{variables}END_VAR\n")
    }
}
