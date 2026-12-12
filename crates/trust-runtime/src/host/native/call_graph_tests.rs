//! The calls that the call graph reads on the ARM targets (specification 44 §8.5): a call
//! relocation of the target and its tail-call forms are calls, and a relocation that only takes a
//! function's address is none. Each module is a relocatable 32-bit ARM ELF built here, with the
//! relocation numbers of the ARM ELF ABI (AAELF32; glibc's `elf.h`): `R_ARM_ABS32` 2,
//! `R_ARM_THM_CALL` 10 (`bl`), `R_ARM_THM_JUMP24` 30 (`b.w`), `R_ARM_THM_JUMP19` 51
//! (`b<cond>.w`), `R_ARM_THM_JUMP6` 52 (`cbz`, `cbnz`), `R_ARM_THM_JUMP11` 102 (`b.n`) and
//! `R_ARM_THM_JUMP8` 103 (`b<cond>.n`).

use trust_runtime_core::native::image::Target;

use super::{read, CallGraph};

/// The little-endian bytes of `words`.
fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// The length of `bytes`, as an ELF32 header gives it.
fn length(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).expect("a short module")
}

/// `names` as a string table: each name after a 0 byte, and where each starts.
fn string_table(names: &[&str]) -> (Vec<u8>, Vec<u32>) {
    let mut table = vec![0];
    let mut starts = Vec::new();
    for name in names {
        starts.push(length(&table));
        table.extend(name.as_bytes());
        table.push(0);
    }
    (table, starts)
}

/// A relocatable little-endian ARM ELF whose `.text` holds two Thumb functions of 4 bytes,
/// `caller` at 0 and `callee` at 4, each a `nop` and a `bx lr`, which call nothing; and one
/// relocation of type `kind` at `caller`'s start, against `callee`.
fn module(kind: u32) -> Vec<u8> {
    let text: Vec<u8> = [0xBF00_u16, 0x4770, 0xBF00, 0x4770]
        .iter()
        .flat_map(|half| half.to_le_bytes())
        .collect();
    // `r_offset` 0, and `r_info`: the symbol `callee`, 2, and the type.
    let relocations = words(&[0, (2 << 8) | kind]);
    let (strtab, symbol_names) = string_table(&["caller", "callee"]);
    // The null symbol, then each function: its name, its address with the Thumb bit, its size, a
    // global function (`st_info` 0x12, `st_other` 0) and its section, `.text` (1).
    let mut symtab = vec![0; 16];
    for (name, address) in symbol_names.iter().zip([1_u32, 5]) {
        symtab.extend(words(&[*name, address, 4]));
        symtab.extend([0x12, 0, 1, 0]);
    }
    let sections = [".text", ".rel.text", ".symtab", ".strtab", ".shstrtab"];
    let (shstrtab, name) = string_table(&sections);
    // The contents follow the 52 bytes of the ELF header, each at a multiple of 4, and the
    // section headers follow them.
    let mut body = Vec::new();
    let mut at = Vec::new();
    for content in [&text, &relocations, &symtab, &strtab, &shstrtab] {
        at.push(52 + length(&body));
        body.extend(content.iter());
        body.resize(body.len().next_multiple_of(4), 0);
    }
    // ELFCLASS32, ELFDATA2LSB, EV_CURRENT; ET_REL, EM_ARM.
    let mut elf = vec![0x7F, b'E', b'L', b'F', 1, 1, 1];
    elf.resize(16, 0);
    elf.extend(words(&[1 | (40 << 16)]));
    // e_version, e_entry, e_phoff, e_shoff, e_flags (EABI version 5).
    elf.extend(words(&[1, 0, 0, 52 + length(&body), 0x0500_0000]));
    // e_ehsize 52, e_phentsize 0; e_phnum 0, e_shentsize 40; e_shnum 6, e_shstrndx 5.
    elf.extend(words(&[52, 40 << 16, 6 | (5 << 16)]));
    elf.extend(body);
    // Each section's header: its name, type, flags, address, offset, size, link, info, alignment
    // and entry size.
    elf.extend([0; 40]);
    let headers: [[u32; 10]; 5] = [
        // `.text`: SHT_PROGBITS, SHF_ALLOC and SHF_EXECINSTR.
        [name[0], 1, 6, 0, at[0], length(&text), 0, 0, 4, 0],
        // `.rel.text`: SHT_REL, SHF_INFO_LINK, against `.symtab` (3), for `.text` (1).
        [name[1], 9, 0x40, 0, at[1], 8, 3, 1, 4, 8],
        // `.symtab`: SHT_SYMTAB, its names in `.strtab` (4), its first global symbol 1.
        [name[2], 2, 0, 0, at[2], length(&symtab), 4, 1, 4, 16],
        // `.strtab` and `.shstrtab`: SHT_STRTAB.
        [name[3], 3, 0, 0, at[3], length(&strtab), 0, 0, 1, 0],
        [name[4], 3, 0, 0, at[4], length(&shstrtab), 0, 0, 1, 0],
    ];
    for header in headers {
        elf.extend(words(&header));
    }
    elf
}

/// The calls of `graph` by their functions' names, caller first.
fn calls(graph: &CallGraph) -> Vec<(&str, &str)> {
    graph
        .edges
        .iter()
        .map(|&(caller, callee)| {
            (
                graph.functions[caller].raw.as_str(),
                graph.functions[callee].raw.as_str(),
            )
        })
        .collect()
}

/// A Thumb function's call of another, by `bl`, and its tail call by any branch, are each a call:
/// on the U5A9, whose code is all Thumb, and on ARMv7, whose builtins from compiler-rt are. Wrong
/// behaviour caught: a call graph that reads only `bl` and `b.w`, so that a tail call by `b.n`, as
/// compiler-rt's `__aeabi_cdcmpeq` and `__aeabi_cdrcmple` make to `__aeabi_cdcmple`, or by a
/// conditional branch leaves the callee's frame out of the stack bound.
#[test]
fn a_thumb_call_or_tail_call_of_another_function_is_a_call() {
    for target in [Target::ThumbV8mMainHf, Target::Armv7] {
        for kind in [10, 30, 51, 52, 102, 103] {
            let graph = read(&module(kind), target).expect("the module reads");
            assert_eq!(
                calls(&graph),
                [("caller", "callee")],
                "{target:?}, relocation {kind}"
            );
        }
    }
}

/// A relocation that takes a function's address, as a table of functions does, is no call. Wrong
/// behaviour caught: every relocation read as a call, which gives a module calls it never makes.
#[test]
fn a_relocation_that_takes_an_address_is_no_call() {
    for target in [Target::ThumbV8mMainHf, Target::Armv7] {
        let graph = read(&module(2), target).expect("the module reads");
        assert_eq!(graph.functions.len(), 2, "{target:?}");
        assert!(calls(&graph).is_empty(), "{target:?}");
    }
}
