//! The part of generated layer 3 that serves library code (specification 48 §9.2, RU-95): the three
//! entries of each block family, through which the kernel calls the library's code (specification 44
//! §8.11), and the sizes of the family's records, which only the compiler knows (RU-94).

use std::fmt::Write as _;

use object::{Object, ObjectSection};
use trust_plc_decl::family::declared as members_text;
use trust_runtime_core::native::image::EntryKind;

use super::cargo_build::library_crate;
use super::emit::Generated;
use super::entries::Entry;
use super::library_crates::LibraryCrate;
use super::library_families::ProgramFamily;
use super::rust_pous::LibraryFamily;
use super::stack::Chains;
use super::NativeError;

/// The section of the linked module that holds what the generated crate says of the families' records:
/// three 64-bit numbers for each. The build reads it, and no image holds it.
pub(super) const RECORDS_SECTION: &str = ".trust.records";

/// The parts of a family's code, each with the kind of its entry, the letter of the entry's symbol and
/// the name of the kit's function that runs it.
const PARTS: [(EntryKind, char, &str); 3] = [
    (EntryKind::LibraryExchange, 'x', "exchange"),
    (EntryKind::LibraryOperation, 'o', "operation"),
    (EntryKind::LibraryLifecycle, 'l', "lifecycle"),
];

/// The symbol of the entry of the part `letter` of the family `family` of the program.
fn symbol(letter: char, family: usize) -> String {
    format!("trust_entry_l{letter}{family}")
}

/// The type of the family `declared` of the library's crate `krate`, as the generated crate names it.
fn type_path(krate: usize, declared: &LibraryFamily) -> String {
    format!("{}::{}", library_crate(krate), declared.path.join("::"))
}

/// Adds to the generated crate the proof that the members of each family of `libraries` are those that
/// the build read, also of one that the program has no instance of; the entries of `families`, those of
/// the program, whose calling convention is `abi`; and the sizes of their records.
pub(super) fn add(
    generated: &mut Generated,
    libraries: &[LibraryCrate],
    families: &[ProgramFamily<'_>],
    abi: &str,
) {
    for (krate, library) in libraries.iter().enumerate() {
        for declared in &library.families {
            let path = type_path(krate, declared);
            generated.source.push_str(&proof(declared, &path));
        }
    }
    let mut records = String::new();
    for (index, family) in families.iter().enumerate() {
        let path = type_path(family.krate, family.declared);
        let kinds = family.kinds_in_use();
        for (kind, letter, part) in PARTS {
            let symbol = symbol(letter, index);
            let members = match kind {
                EntryKind::LibraryExchange => members(family),
                _ => String::new(),
            };
            let converts = family.declared.family.converts_from.is_some();
            let entry = match kind {
                EntryKind::LibraryLifecycle if converts => "converting_lifecycle",
                _ => part,
            };
            let _ = writeln!(
                generated.source,
                "\n#[allow(unsafe_code)]\n#[unsafe(no_mangle)]\npub extern \"{abi}\" fn {symbol}(cx: \
                 *mut trust_plc_abi::library::LibCx) -> u32 {{\n    \
                 trust_plc::__private::entries::{entry}::<{path}, {kinds}>(cx{members})\n}}"
            );
            generated.entries.push(Entry {
                symbol,
                kind,
                index: u32::try_from(index).unwrap_or(u32::MAX),
                variable: None,
            });
        }
        let _ = writeln!(
            records,
            "    trust_plc::__private::entries::records::<{path}>(),"
        );
    }
    if !families.is_empty() {
        let _ = writeln!(
            generated.source,
            "\n#[allow(unsafe_code)]\n#[used]\n#[unsafe(link_section = \"{RECORDS_SECTION}\")]\nstatic \
             TRUST_RECORDS: [[u64; 3]; {}] = [\n{records}];",
            families.len()
        );
    }
}

/// What the compiler compares while it compiles the generated crate: the members that it reads for each
/// kind of the family `declared`, whose type is at `path`, with those that the build read and gives
/// numbers to. An attribute under another name, or one that a macro writes, can hide members from the
/// build.
fn proof(declared: &LibraryFamily, path: &str) -> String {
    let mut proof = String::from("\nconst _: () = {\n");
    let kinds = declared.family.kinds.iter().zip(&declared.members);
    for (number, (kind, members)) in kinds.enumerate() {
        let (bit, name, members) = (1_u64 << number, &kind.name, members_text(members));
        let _ = writeln!(
            proof,
            "    assert!(\n        trust_plc::__private::same(\n            <{path} as \
             trust_plc::__private::NamedMembers<{bit}>>::DECLARED,\n            {members:?},\n        \
             ),\n        \"the crate compiles other members of the kind `{name}` than the build reads in \
             its `#[members(kind = {name})]` (specification 48 RU-93)\",\n    );"
        );
    }
    proof.push_str("};\n");
    proof
}

/// The numbers of the members that the exchange of `family` names, as its entry gives them to the
/// kit: those of each type that an instance has, and where each instance's begin.
fn members(family: &ProgramFamily<'_>) -> String {
    let mut starts = Vec::new();
    let mut numbers = Vec::new();
    for of in &family.numbers {
        starts.push((of.ty, numbers.len()));
        numbers.extend(of.members.iter().map(|number| number.unwrap_or(u32::MAX)));
    }
    let rows: Vec<usize> = family
        .instances
        .iter()
        .filter_map(|instance| starts.iter().find(|(ty, _)| *ty == instance.ty))
        .map(|(_, start)| *start)
        .collect();
    format!(", trust_plc::__private::Members {{ rows: &{rows:?}, numbers: &{numbers:?} }}")
}

/// What the linked module says of a family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FamilyFigures {
    /// The bytes of its shared record.
    pub(super) shared_bytes: u32,
    /// The bytes of its record of one instance.
    pub(super) instance_bytes: u32,
    /// The alignment of both.
    pub(super) alignment: u32,
    /// The stack bound of its exchange and its lifecycle (specification 44 NX-33).
    pub(super) exchange_stack: u32,
    /// The stack bound of its operation.
    pub(super) operation_stack: u32,
}

/// What the module says of each of the program's `count` families, from the bytes `records` of its
/// section [`RECORDS_SECTION`] and its call chains.
///
/// # Errors
///
/// [`NativeError::Module`] for a module whose section does not hold them, that lacks an entry, or in
/// which an entry's stack has no bound of 32 bits.
pub(super) fn figures(
    records: &[u8],
    chains: &Chains,
    count: usize,
) -> Result<Vec<FamilyFigures>, NativeError> {
    let (numbers, rest) = records.as_chunks::<8>();
    // A record that no image can hold has the most bytes that its table can say, which the image's own
    // check refuses.
    let numbers: Vec<u32> = numbers
        .iter()
        .map(|bytes| u32::try_from(u64::from_le_bytes(*bytes)).unwrap_or(u32::MAX))
        .collect();
    let (records, more) = numbers.as_chunks::<3>();
    if records.len() != count || !more.is_empty() || !rest.is_empty() {
        return Err(NativeError::Module(format!(
            "the module's section {RECORDS_SECTION} does not hold the records of its {count} block \
             families"
        )));
    }
    let bound = |family: usize, parts: &[char]| {
        let symbols: Vec<String> = parts.iter().map(|part| symbol(*part, family)).collect();
        let bound = chains.bound(symbols.iter().map(String::as_str))?;
        u32::try_from(bound).map_err(|_| {
            NativeError::Module(format!(
                "the stack of {} has no bound of 32 bits",
                symbols.join(" and ")
            ))
        })
    };
    records
        .iter()
        .enumerate()
        .map(|(family, &[shared_bytes, instance_bytes, alignment])| {
            Ok(FamilyFigures {
                shared_bytes,
                instance_bytes,
                alignment,
                exchange_stack: bound(family, &['x', 'l'])?,
                operation_stack: bound(family, &['o'])?,
            })
        })
        .collect()
}

/// The section [`RECORDS_SECTION`] of the linked module `elf`; empty for a module without library code.
///
/// # Errors
///
/// [`NativeError::Module`] for a file that does not read.
pub(super) fn records_of(elf: &[u8]) -> Result<Vec<u8>, NativeError> {
    let refuse = |error: object::Error| NativeError::Module(error.to_string());
    let file = object::File::parse(elf).map_err(refuse)?;
    let Some(section) = file.section_by_name(RECORDS_SECTION) else {
        return Ok(Vec::new());
    };
    Ok(section.data().map_err(refuse)?.to_vec())
}

/// Which part of one of `families` the module's function `name` is the entry of, as a message names
/// it with the place of the family's type; none for another function.
pub(super) fn part_named(name: &str, families: &[ProgramFamily<'_>]) -> Option<String> {
    let mut parts = families.iter().enumerate().flat_map(|(index, family)| {
        let part = PARTS.map(|(_, letter, part)| (symbol(letter, index), part, family));
        part.into_iter()
    });
    let (_, part, family) = parts.find(|(symbol, ..)| symbol == name)?;
    let declared = family.declared;
    Some(format!(
        "the {part} of the block family {} of the library {} ({}:{})",
        declared.family.name, family.library, declared.file, declared.line
    ))
}

#[cfg(test)]
#[path = "library_layer_tests.rs"]
mod tests;
