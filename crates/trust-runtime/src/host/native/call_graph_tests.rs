//! The calls that the call graph reads on the ARM targets and on x86-64 (specification 44 §8.5): a
//! call relocation of the target and its tail-call forms are calls, and a relocation that only takes
//! a function's address is none. Each module is a relocatable ELF built here, with the relocation
//! numbers of the ARM ELF ABI (AAELF32; glibc's `elf.h`): `R_ARM_ABS32` 2, `R_ARM_THM_CALL` 10
//! (`bl`), `R_ARM_THM_JUMP24` 30 (`b.w`), `R_ARM_THM_JUMP19` 51 (`b<cond>.w`), `R_ARM_THM_JUMP6` 52
//! (`cbz`, `cbnz`), `R_ARM_THM_JUMP11` 102 (`b.n`) and `R_ARM_THM_JUMP8` 103 (`b<cond>.n`); and of
//! the x86-64 one: `R_X86_64_PC32` 2, `R_X86_64_PLT32` 4 and `R_X86_64_GOTPCREL` 9.

use trust_runtime_core::native::image::Target;

use super::super::pointer_calls;
use super::super::stack::Chains;
use super::{read, CallGraph, Function};

/// The little-endian bytes of `words`.
fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// The little-endian bytes of `words`, 64 bits each.
fn long_words(words: &[u64]) -> Vec<u8> {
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

/// A relocatable x86-64 ELF whose `.text` holds two functions: `caller`, the one instruction that
/// `opcode` and the distance of 4 bytes after it make, and `callee`, a `ret`; and one relocation of
/// type `kind` at the distance, against `callee`.
fn x86_64_module(opcode: &[u8], kind: u64) -> Vec<u8> {
    let distance = u64::from(length(opcode));
    let mut text = opcode.to_vec();
    text.extend([0, 0, 0, 0, 0xC3]);
    // `r_offset`; `r_info`: the symbol `callee`, 2, and the type; `r_addend`: -4, since the
    // distance counts from its end.
    let relocations = long_words(&[distance, (2 << 32) | kind, u64::MAX - 3]);
    let (strtab, symbol_names) = string_table(&["caller", "callee"]);
    // The null symbol, then each function: its name, a global function (`st_info` 0x12, `st_other`
    // 0), its section, `.text` (1), its address and its size.
    let mut symtab = vec![0; 24];
    for (name, address, size) in [
        (symbol_names[0], 0, distance + 4),
        (symbol_names[1], distance + 4, 1),
    ] {
        symtab.extend(words(&[name]));
        symtab.extend([0x12, 0, 1, 0]);
        symtab.extend(long_words(&[address, size]));
    }
    let sections = [".text", ".rela.text", ".symtab", ".strtab", ".shstrtab"];
    let (shstrtab, name) = string_table(&sections);
    // The contents follow the 64 bytes of the ELF header, each at a multiple of 8, and the
    // section headers follow them.
    let mut body = Vec::new();
    let mut at = Vec::new();
    for content in [&text, &relocations, &symtab, &strtab, &shstrtab] {
        at.push(64 + u64::from(length(&body)));
        body.extend(content.iter());
        body.resize(body.len().next_multiple_of(8), 0);
    }
    // ELFCLASS64, ELFDATA2LSB, EV_CURRENT; ET_REL, EM_X86_64; e_version.
    let mut elf = vec![0x7F, b'E', b'L', b'F', 2, 1, 1];
    elf.resize(16, 0);
    elf.extend(words(&[1 | (62 << 16), 1]));
    // e_entry, e_phoff, e_shoff.
    elf.extend(long_words(&[0, 0, 64 + u64::from(length(&body))]));
    // e_flags; e_ehsize 64, e_phentsize 0; e_phnum 0, e_shentsize 64; e_shnum 6, e_shstrndx 5.
    elf.extend(words(&[0, 64, 64 << 16, 6 | (5 << 16)]));
    elf.extend(body);
    // Each section's header: its name and type; flags, address, offset and size; link and info;
    // alignment and entry size.
    elf.extend([0; 64]);
    let size = |content: &[u8]| u64::from(length(content));
    let mut header = |kind: [u32; 2], place: [u64; 4], links: [u32; 2], entries: [u64; 2]| {
        elf.extend(words(&kind));
        elf.extend(long_words(&place));
        elf.extend(words(&links));
        elf.extend(long_words(&entries));
    };
    // `.text`: SHT_PROGBITS, SHF_ALLOC and SHF_EXECINSTR.
    header([name[0], 1], [6, 0, at[0], size(&text)], [0, 0], [1, 0]);
    // `.rela.text`: SHT_RELA, SHF_INFO_LINK, against `.symtab` (3), for `.text` (1).
    header([name[1], 4], [0x40, 0, at[1], 24], [3, 1], [8, 24]);
    // `.symtab`: SHT_SYMTAB, its names in `.strtab` (4), its first global symbol 1.
    header([name[2], 2], [0, 0, at[2], size(&symtab)], [4, 1], [8, 24]);
    // `.strtab` and `.shstrtab`: SHT_STRTAB.
    header([name[3], 3], [0, 0, at[3], size(&strtab)], [0, 0], [1, 0]);
    header([name[4], 3], [0, 0, at[4], size(&shstrtab)], [0, 0], [1, 0]);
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
            let graph = read(&module(kind), target, None).expect("the module reads");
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
        let graph = read(&module(2), target, None).expect("the module reads");
        assert_eq!(graph.functions.len(), 2, "{target:?}");
        assert!(calls(&graph).is_empty(), "{target:?}");
    }
}

/// Specification 44 §8.5: a call through a pointer, which has no relocation of a call, is a call
/// of what the module's LLVM code says that it reaches, noted as one that only a pointer makes.
/// Wrong behaviour caught: the callee's frame left out of the bound, and a direct call that a
/// refusal blames on a pointer.
#[test]
fn a_call_through_a_pointer_is_a_call_of_the_graph() {
    let code = "@table = constant ptr @callee
define i32 @callee(i32 %0) {
  ret i32 %0
}
define i32 @caller(ptr %f) {
  %1 = call i32 %f(i32 1)
  ret i32 %1
}
";
    for target in [Target::ThumbV8mMainHf, Target::Armv7] {
        let calls_through = pointer_calls::read(code, target).expect("the code reads");
        // Relocation 2 takes an address and 10 calls.
        for (kind, by_pointer) in [(2, vec![(0, 1)]), (10, vec![])] {
            let graph =
                read(&module(kind), target, Some(&calls_through)).expect("the module reads");
            assert_eq!(calls(&graph), [("caller", "callee")], "{target:?}, {kind}");
            assert_eq!(graph.through_pointers, by_pointer, "{target:?}, {kind}");
        }
    }
}

/// A graph of the functions `names`, each a symbol and its name in Rust, that call nothing.
fn functions(names: &[(&str, &str)]) -> CallGraph {
    CallGraph {
        functions: names
            .iter()
            .zip(0_u64..)
            .map(|((raw, name), index)| Function {
                start: index * 4,
                end: index * 4 + 4,
                raw: (*raw).to_string(),
                name: (*name).to_string(),
                thumb: false,
            })
            .collect(),
        names: names
            .iter()
            .zip(0..)
            .map(|((raw, _), index)| ((*raw).to_string(), index))
            .collect(),
        ..CallGraph::default()
    }
}

/// Specification 44 §8.5: the compiler may give a function a second name, and a WebAssembly module
/// names each function once. `second` stands for `body`, which calls `rule` through a pointer, and
/// `rule_again` for `rule`; the link kept the second names alone. Wrong behaviour caught: a call
/// that is left out because the link has no function `body` or `rule`, and a frame that is lost
/// because the compiler's remark names it `body`.
#[test]
fn a_function_is_known_by_each_of_its_names() {
    let code = "@second = unnamed_addr alias i32 (ptr), ptr @body
@rule_again = unnamed_addr alias i32 (i32), ptr @rule
define i32 @body(ptr %f) {
  %1 = call i32 %f(ptr @rule_again)
  %2 = call i32 %f(i32 1)
  ret i32 %1
}
define i32 @rule(i32 %0) {
  ret i32 %0
}
";
    let calls_through = pointer_calls::read(code, Target::Wasm).expect("the code reads");
    let mut graph = functions(&[("second", "second"), ("rule_again", "rule_again")]);
    graph
        .add_calls(&calls_through)
        .expect("the code holds both functions");
    assert_eq!(calls(&graph), [("second", "rule_again")]);
    assert_eq!(graph.names.get("body"), Some(&0));
    assert_eq!(graph.names.get("rule"), Some(&1));
}

/// Specification 44 §8.5: on x86-64 an instruction that loads a function's address can have the
/// relocation of a call, `R_X86_64_PC32` or `R_X86_64_GOTPCREL`. Of the instructions here, encoded by
/// the processor's manual, whose last four bytes the relocation gives, `lea` from `[rip + distance]`
/// and `mov` from the global offset table there load an address, here into `rax`, `rdi` and `r15`;
/// `call`, `jmp`, `jne`, the two that go to the address in the table, and a `lea` whose address comes
/// from a register too do not. The module's LLVM code says what becomes of a loaded address: `callee`
/// is called where a line calls it, by a pointer's types where a pointer is called, and otherwise not.
/// The address of a function that the code does not hold, one of the target's builtins, is loaded to
/// call it, and in a module whose LLVM code nobody read, plain Structured Text's, every loaded address
/// counts as a call. Wrong behaviour caught: a program that is refused as a recursion because one
/// function hands on another one's address; a call through a loaded address that is left out; and a
/// frame that is lost where only the address shows that something calls the function.
#[test]
fn a_loaded_address_is_a_call_where_the_llvm_code_has_one() {
    let read_code = |code: &str| pointer_calls::read(code, Target::X86_64).expect("the code reads");
    let with = |line: &str| {
        read_code(&format!(
            "define i32 @caller() {{\n  {line}\n  ret i32 1\n}}\n\
             define i32 @callee() {{\n  ret i32 1\n}}\n"
        ))
    };
    let (idle, calling) = (with(""), with("%1 = call i32 @callee()"));
    let without = read_code("");
    let call = [("caller", "callee")];
    for (opcode, kind, address) in [
        (&[0x48, 0x8D, 0x05][..], 2, true),
        (&[0x48, 0x8D, 0x3D], 2, true),
        (&[0x4C, 0x8D, 0x3D], 2, true),
        (&[0x48, 0x8B, 0x05], 9, true),
        (&[0x4C, 0x8B, 0x3D], 9, true),
        (&[0xE8], 2, false),
        (&[0xE8], 4, false),
        (&[0xE9], 4, false),
        (&[0x0F, 0x85], 4, false),
        (&[0xFF, 0x15], 9, false),
        (&[0xFF, 0x25], 9, false),
        (&[0x48, 0x8D, 0x80], 2, false),
    ] {
        let module = x86_64_module(opcode, kind);
        let of = |code| read(&module, Target::X86_64, code).expect("the module reads");
        let expected: &[_] = if address { &[] } else { &call };
        let what = format!("{opcode:02X?}, relocation {kind}");
        assert_eq!(calls(&of(Some(&idle))), expected, "{what}");
        for code in [Some(&calling), Some(&without), None] {
            assert_eq!(calls(&of(code)), call, "{what}");
        }
        assert!(of(Some(&calling)).through_pointers.is_empty(), "{what}");
    }
}

/// Specification 44 §8.5: a remark gives a function's frame by the name that the LLVM code has for it,
/// and the linked module may hold another one alone. `caller`, 16 bytes, calls `callee`, which is a
/// second name of `body`, 40,000 bytes: with the kernel's 4,096 they are 44,112, and with a quarter
/// more 55,140. Of several frames that the remarks give one function, here 8 bytes by its second name,
/// the largest counts. Wrong behaviour caught: the 512 bytes of a function without a remark, or a
/// smaller frame, counted in the place of a frame 80 times as large.
#[test]
fn a_frame_counts_by_any_name_of_its_function() {
    let code = "@callee = weak hidden alias i32 (i32), ptr @body
define i32 @body(i32 %0) {
  ret i32 %0
}
define i32 @caller() {
  %1 = call i32 @callee(i32 1)
  ret i32 %1
}
";
    let calls = pointer_calls::read(code, Target::Armv7).expect("the code reads");
    let frames = [("caller", 16), ("body", 40_000), ("callee", 8)]
        .map(|(name, bytes)| (name.to_owned(), bytes));
    let graph = read(&module(10), Target::Armv7, Some(&calls)).expect("the module reads");
    let chains = Chains::of_graph(graph, Target::Armv7, &frames).expect("the module has code");
    assert_eq!(chains.bound(["caller"]).expect("the entry"), 55_140);
}

/// Specification 44 §8.5: the build knows what each function of the module calls, or refuses the
/// module. The target's builtins and what the linker adds, which no LLVM code of the module holds,
/// call nothing through a pointer; a function that the link left out has no calls. Wrong behaviour
/// caught: a function of another object, or an entry point, whose calls through pointers nobody
/// read, and `memcpy` refused.
#[test]
fn a_function_that_the_llvm_code_does_not_hold_refuses_the_module() {
    let graph = |raw: &str, name: &str| functions(&[(raw, name)]);
    let code = "define i32 @left_out(ptr %f) {\n  %1 = call i32 %f(ptr @left_out)\n}\n";
    let calls = pointer_calls::read(code, Target::Armv7).expect("the code reads");
    let add = |mut graph: CallGraph| graph.add_calls(&calls).map(|()| graph.edges);
    for (raw, name) in [
        ("memcpy", "memcpy"),
        ("__wasm_call_ctors", "__wasm_call_ctors"),
        ("_RNvNtC3mem6memcpy", "compiler_builtins::mem::memcpy"),
    ] {
        assert_eq!(add(graph(raw, name)).expect("a builtin"), []);
    }
    for (raw, name) in [
        ("_RNvC5rules5other", "rules::other"),
        ("trust_entry_p0", "trust_entry_p0"),
    ] {
        let refused = add(graph(raw, name))
            .expect_err("the code lacks it")
            .to_string();
        assert!(refused.contains(name), "{refused}");
    }
}
