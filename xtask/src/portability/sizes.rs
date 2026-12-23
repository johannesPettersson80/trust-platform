//! What each part of a firmware takes of the chip's flash and RAM (specification 52 RC-60). The linker's
//! map names each piece of the firmware by its symbol; the linked image says which of its sections the
//! flash holds, and the chip's file where its RAM is and how much each part may take.
use anyhow::{ensure, Context, Result};
use object::{Object, ObjectSection, ObjectSymbol, SectionFlags};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fmt::Write as _};
use trust_chips::{Part, RamRegion, Size};

mod parts;
#[cfg(test)]
mod tests;

/// The bytes that a part takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Taken {
    flash: u64,
    ram: u64,
}

/// What a firmware's parts take, and the RAM that its layout sets aside for the stack, the heap, the
/// program and its retained data.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Sizes {
    parts: BTreeMap<Part, Taken>,
    memory: Taken,
}

/// An allocated section of the linked image, and where it counts.
#[derive(Clone, Copy, Debug)]
struct Section {
    bytes: u64,
    flash: bool,
    ram: bool,
}

impl Section {
    /// Where `bytes` bytes of this section count.
    fn taken(self, bytes: u64) -> Taken {
        Taken {
            flash: if self.flash { bytes } else { 0 },
            ram: if self.ram { bytes } else { 0 },
        }
    }
}

/// The allocated sections of the linked `image` by name. What the image file holds of them is in the
/// flash, code that runs from RAM and initial values included; what lies in a region of `ram` takes RAM.
fn sections(image: &[u8], ram: &[RamRegion]) -> Result<BTreeMap<String, Section>> {
    let file = object::File::parse(image).context("decode firmware ELF")?;
    let mut sections = BTreeMap::new();
    for section in file.sections() {
        let SectionFlags::Elf { sh_flags, .. } = section.flags() else {
            continue;
        };
        if !sh_flags.contains(object::elf::SHF_ALLOC) || section.size() == 0 {
            continue;
        }
        let name = section.name()?.to_owned();
        let found = Section {
            bytes: section.size(),
            flash: section.file_range().is_some(),
            ram: ram.iter().any(|region| {
                let start = u64::from(region.start);
                (start..start + u64::from(region.kib) * 1024).contains(&section.address())
            }),
        };
        let twice = sections.insert(name.clone(), found);
        ensure!(twice.is_none(), "the firmware has two sections {name}");
    }
    Ok(sections)
}

/// The first and the last address of the regions that a linker script sets aside for the stack and the heap, by
/// their symbols.
const REGIONS: [[&str; 2]; 2] = [["_stack_end", "_stack_start"], ["_heap_start", "_heap_end"]];

/// The bytes of the regions that `symbols`, a linked image's, name and that none of its `sections` covers, each
/// with its address and size: such a region counts by its section.
fn regions(symbols: &BTreeMap<&str, u64>, sections: &[(u64, u64)]) -> u64 {
    REGIONS
        .iter()
        .filter_map(|names| {
            let [start, end] = names.map(|name| symbols.get(name).copied());
            let region = start?..end?;
            let covered = |&(address, bytes): &(u64, u64)| {
                address < region.end && region.start < address + bytes
            };
            (!sections.iter().any(covered)).then(|| region.end.saturating_sub(region.start))
        })
        .sum()
}

/// A line of the map: a size, and what has it.
#[derive(Debug, PartialEq, Eq)]
enum Line<'m> {
    Section(u64, &'m str),
    Piece(u64, &'m str),
    Symbol(&'m str),
}

/// Reads a line of lld's map: the virtual and the load address, the size and the alignment, and then the
/// name, which begins at once for a section, 8 columns further for an object's piece and 16 further for a
/// symbol. The heading and an empty line are none.
fn line(text: &str) -> Option<Line<'_>> {
    let mut rest = text;
    let mut columns = [""; 4];
    for column in &mut columns {
        rest = rest.trim_start_matches(' ');
        (*column, rest) = rest.split_at(rest.find(' ')?);
    }
    let size = u64::from_str_radix(columns[2], 16).ok()?;
    let name = rest.strip_prefix(' ')?;
    let text = name.trim_start_matches(' ');
    Some(match name.len() - text.len() {
        0 => Line::Section(size, text),
        8 => Line::Piece(size, text),
        _ => Line::Symbol(text),
    })
}

/// A piece of the firmware: its size, the object that it is from, and the first of its symbols that has a
/// name of its own.
struct Piece<'m> {
    bytes: u64,
    object: &'m str,
    symbol: Option<&'m str>,
}

impl Sizes {
    /// Counts the linked `image` by the linker's `map` of the same link.
    ///
    /// # Errors
    ///
    /// An image that does not read, a map of another link, and code of truST's or a chip maker's library
    /// that belongs to no part.
    pub(super) fn read(map: &str, image: &[u8], ram: &[RamRegion]) -> Result<Self> {
        let mut sizes = Self::count(map, &sections(image, ram)?)?;
        let file = object::File::parse(image).context("decode firmware ELF")?;
        let symbols = file
            .symbols()
            .filter_map(|symbol| Some((symbol.name().ok()?, symbol.address())))
            .collect();
        let sections: Vec<_> = super::elf::allocated_sections(image)?
            .iter()
            .map(|(_, address, bytes)| (*address, *bytes))
            .collect();
        sizes.memory.ram += regions(&symbols, &sections);
        Ok(sizes)
    }

    fn count(map: &str, sections: &BTreeMap<String, Section>) -> Result<Self> {
        let mut sizes = Self {
            parts: BTreeMap::new(),
            memory: Taken::default(),
        };
        let mut left: BTreeMap<&str, u64> = sections
            .iter()
            .map(|(name, section)| (name.as_str(), section.bytes))
            .collect();
        let mut section = "";
        let mut piece: Option<Piece<'_>> = None;
        for line in map.lines().filter_map(line) {
            match line {
                Line::Symbol(name) => {
                    if let Some(piece) = &mut piece
                        && piece.symbol.is_none()
                        && !name.starts_with(['$', '.'])
                    {
                        piece.symbol = Some(name);
                    }
                    continue;
                }
                Line::Piece(bytes, object) => {
                    sizes.add(section, sections, &mut left, piece.take())?;
                    piece = Some(Piece {
                        bytes,
                        object,
                        symbol: None,
                    });
                }
                Line::Section(bytes, name) => {
                    sizes.add(section, sections, &mut left, piece.take())?;
                    section = name;
                    if let Some(linked) = sections.get(name) {
                        ensure!(
                            linked.bytes == bytes,
                            "the section {name} has {} bytes in the firmware and {bytes} in the linker's \
                             map: it is another link's",
                            linked.bytes
                        );
                    }
                }
            }
        }
        sizes.add(section, sections, &mut left, piece)?;
        // The gaps between the pieces.
        for (name, bytes) in left {
            let section = sections[name];
            ensure!(
                bytes < section.bytes,
                "the linker's map holds no piece of the section {name}: it is another link's"
            );
            let set_aside = parts::is_set_aside(name, None);
            sizes.count_in(set_aside, None, section.taken(bytes));
        }
        Ok(sizes)
    }

    /// Counts `piece` of the section `name`, whose bytes that no piece has taken yet are in `left`.
    fn add(
        &mut self,
        name: &str,
        sections: &BTreeMap<String, Section>,
        left: &mut BTreeMap<&str, u64>,
        piece: Option<Piece<'_>>,
    ) -> Result<()> {
        let (Some(section), Some(left), Some(piece)) =
            (sections.get(name), left.get_mut(name), piece)
        else {
            return Ok(());
        };
        *left = left.checked_sub(piece.bytes).with_context(|| {
            format!("the pieces of the section {name} in the linker's map are larger than it is")
        })?;
        let part = parts::part_of(piece.object, piece.symbol)?;
        let set_aside = parts::is_set_aside(name, piece.symbol);
        self.count_in(set_aside, Some(part), section.taken(piece.bytes));
        Ok(())
    }

    fn count_in(&mut self, set_aside: bool, part: Option<Part>, taken: Taken) {
        let counted = if set_aside {
            &mut self.memory
        } else if taken == Taken::default() {
            return;
        } else {
            self.parts.entry(part.unwrap_or(Part::Unnamed)).or_default()
        };
        counted.flash += taken.flash;
        counted.ram += taken.ram;
    }

    /// The report for `build.json`, with the limits `limits` of the chip file.
    pub(super) fn json(&self, limits: &BTreeMap<Part, Size>) -> Value {
        let mut report = serde_json::Map::new();
        for (part, taken) in &self.parts {
            let mut row = json!({ "flash": taken.flash, "ram": taken.ram });
            if let Some(limit) = limits.get(part) {
                row["flash_limit"] = (u64::from(limit.flash_kib) * 1024).into();
                row["ram_limit"] = (u64::from(limit.ram_kib) * 1024).into();
            }
            report.insert(part.name().to_owned(), row);
        }
        let memory = json!({ "flash": self.memory.flash, "ram": self.memory.ram });
        report.insert("memory".to_owned(), memory);
        Value::Object(report)
    }

    /// The report as a table in KiB, for the build's output.
    pub(super) fn table(&self) -> String {
        let kib = |bytes: u64| format!("{}.{}", bytes / 1024, bytes % 1024 * 10 / 1024);
        let mut table = format!("{:<14}{:>12}{:>12}\n", "part", "flash KiB", "RAM KiB");
        let mut row = |name: &str, taken: Taken| {
            let (flash, ram) = (kib(taken.flash), kib(taken.ram));
            let _ = writeln!(table, "{name:<14}{flash:>12}{ram:>12}");
        };
        let mut all = self.memory;
        for (part, taken) in &self.parts {
            row(part.name(), *taken);
            all.flash += taken.flash;
            all.ram += taken.ram;
        }
        row("memory", self.memory);
        row("all", all);
        table
    }

    /// Holds the parts to the `limits` of the chip file.
    ///
    /// # Errors
    ///
    /// Names every part that takes more than its limit, every part without limits and every limit of a part
    /// that the firmware does not have.
    pub(super) fn check(&self, chip: &str, limits: &BTreeMap<Part, Size>) -> Result<()> {
        let mut found = Vec::new();
        for (part, taken) in &self.parts {
            let name = part.name();
            let Some(limit) = limits.get(part) else {
                found.push(format!("{name} has no limits"));
                continue;
            };
            for (what, bytes, kib) in [
                ("flash", taken.flash, limit.flash_kib),
                ("RAM", taken.ram, limit.ram_kib),
            ] {
                if bytes > u64::from(kib) * 1024 {
                    found.push(format!(
                        "{name} takes {bytes} bytes of the {what}, its limit is {kib} KiB"
                    ));
                }
            }
        }
        for part in limits.keys().filter(|part| !self.parts.contains_key(part)) {
            found.push(format!(
                "{} has limits, and the firmware has none of it",
                part.name()
            ));
        }
        ensure!(
            found.is_empty(),
            "the firmware does not keep to [firmware.sizes] of chips/{chip}.toml (specification 52 RC-60):\n  {}",
            found.join("\n  ")
        );
        Ok(())
    }
}
