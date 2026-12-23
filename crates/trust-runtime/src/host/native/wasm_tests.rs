//! Specification 44 §4.4 and NX-18: the build checks the module it links by the rules a
//! WebAssembly host's runtime checks it by before the host binds it. The modules are assembled
//! here from the WebAssembly binary format, independent of the toolchain.

use super::linked;

fn section(id: u8, payload: &[u8]) -> Vec<u8> {
    let mut section = vec![id, u8::try_from(payload.len()).unwrap()];
    section.extend_from_slice(payload);
    section
}

fn name(text: &str) -> Vec<u8> {
    let mut bytes = vec![u8::try_from(text.len()).unwrap()];
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

/// The module of a program with one entry, `trust_entry_0` of type `(i32) -> i32`, as rust-lld
/// links it for the WebAssembly target: its layout in `dylink.0`, the instance's memory and
/// `__memory_base` imported, and, with `names`, the linker's `name` section. `own_memory` adds a
/// memory of the module's own, as a link without `--import-memory` gives.
fn program(own_memory: bool, names: bool) -> Vec<u8> {
    exporting(own_memory, names, &["trust_entry_0"])
}

/// The module of [`program`], whose one function is exported under each of the names `entries`.
fn exporting(own_memory: bool, names: bool, entries: &[&str]) -> Vec<u8> {
    let mut module = b"\0asm\x01\0\0\0".to_vec();
    // 32 bytes of data aligned to 2^3, 2 table slots aligned to 2^0.
    module.extend(section(0, b"\x08dylink.0\x01\x04\x20\x03\x02\x00"));
    module.extend(section(1, &[1, 0x60, 1, 0x7f, 1, 0x7f]));
    module.extend(section(
        2,
        b"\x02\x03env\x06memory\x02\x00\x00\x03env\x0d__memory_base\x03\x7f\x00",
    ));
    module.extend(section(3, &[1, 0]));
    if own_memory {
        module.extend(section(5, &[1, 0, 1]));
    }
    let mut exports = vec![u8::try_from(entries.len()).unwrap()];
    for entry in entries {
        exports.extend(name(entry));
        exports.extend([0, 0]);
    }
    module.extend(section(7, &exports));
    // `i32.const 0`, `end`.
    module.extend(section(10, &[1, 4, 0, 0x41, 0, 0x0b]));
    if !names {
        return module;
    }
    let mut functions = vec![1, 0];
    functions.extend(name("trust_entry_0"));
    let mut names = name("name");
    names.push(1);
    names.push(u8::try_from(functions.len()).unwrap());
    names.extend(functions);
    module.extend(section(0, &names));
    module
}

#[test]
fn a_module_the_hosts_runtime_takes_builds_without_its_linker_names() {
    // Catches a build that refuses a module the runtime would bind, or that keeps the linker's
    // names in the image's code.
    let (module, _) = linked(program(false, true), &["MAIN".to_owned()], "", None, None)
        .expect("the module keeps every rule of NX-18");
    assert_eq!(module.code.code, program(false, false));
    assert_eq!(module.entries.len(), 1);
    assert_eq!(module.entries.get("MAIN"), Some(&0));
}

#[test]
fn a_frame_counts_under_each_name_of_its_function() {
    // Specification 44 §8.5: the compiler gives two entries of the same code one body, exported
    // under both names, and its remark names the body by the one that the name section need not
    // have. Here the module's name section says `trust_entry_0`; the frame of 4,000 bytes is that
    // of `trust_entry_p0`. The bound is (4,000 + 4,096) x 1.25 = 10,120. Catches a frame that is
    // lost, which counted 512 bytes: (512 + 4,096) x 1.25 = 5,760.
    let module = exporting(false, true, &["trust_entry_0", "trust_entry_p0"]);
    let remark = "note: <unknown file>:0:0 prolog-epilog (analysis): 4000 stack bytes in function \
                  'trust_entry_p0'\n";
    let (_, figure) = linked(module, &["MAIN".to_owned()], remark, None, None)
        .expect("the module keeps every rule of NX-18");
    assert_eq!(figure.bound, 10_120);
}

#[test]
fn a_module_the_hosts_runtime_would_refuse_does_not_build() {
    // Catches a build that accepts a module of its own memory, which every WebAssembly host's
    // runtime refuses at install (NX-18 rule 2): the build and the runtime would have drifted.
    let refused = linked(program(true, true), &["MAIN".to_owned()], "", None, None)
        .err()
        .expect("the build refuses the module")
        .to_string();
    assert_eq!(
        refused,
        "the compiled module: a WebAssembly host would refuse the program: the module has a start \
         function, or a memory or table of its own"
    );
}
