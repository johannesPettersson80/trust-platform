//! The ARMv7 module keeps to its target's baseline (specification 44 §4.4): the ARM instruction
//! set, VFPv3 and no NEON instruction, and no integer divide instruction, which the Cortex-A8
//! lacks. The test builds the OSCAT core fixture, the project that uses the most of the program
//! library, for `armv7` and disassembles the linked module (`native_module_support`) for a CPU
//! without NEON and without the divide instructions, `--mattr=-neon,-hwdiv-arm,-hwdiv`, for which
//! `llvm-objdump` prints an instruction outside the baseline as `<unknown>`.
#![cfg(unix)]

mod native_module_support;

use native_module_support::{instructions, oscat_module, Folder};

#[test]
fn an_armv7_module_keeps_to_its_targets_baseline() {
    // Specification 44 §4.4: "ARMv7-A in the ARM (A32) instruction set, VFPv3 floating point, no
    // NEON instruction and no integer divide instruction, which the Cortex-A8 lacks." Every
    // instruction of the linked module counts: the generated code, the program library and the
    // compiler's own functions. A module built for another CPU, such as the Cortex-A15, divides
    // with `sdiv`, which the Cortex-A8 of the AM335x cannot run (a probe of 11 December 2026 found
    // three in a module of 856 instructions), and one built with NEON computes subnormal numbers
    // as zero (§9). The disassembly without the CPU's options finds no instruction it cannot read,
    // so that an `<unknown>` is one outside the baseline, not data among the code.
    let folder = Folder::new("trust-armv7-baseline");
    let module = oscat_module(&folder, "armv7", "armv7-unknown-linux-gnueabihf");
    let unknown = |instructions: &[String]| -> Vec<String> {
        instructions
            .iter()
            .filter(|instruction| instruction.contains("<unknown>"))
            .cloned()
            .collect()
    };
    let every = instructions(&module, &[]);
    assert_eq!(unknown(&every), Vec::<String>::new(), "unreadable code");
    let baseline = instructions(&module, &["--mattr=-neon,-hwdiv-arm,-hwdiv"]);
    let outside = unknown(&baseline);
    assert!(
        outside.is_empty(),
        "{} of {} instructions are outside the ARMv7 baseline, the first:\n{}",
        outside.len(),
        baseline.len(),
        outside
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
