//! The start's check of the CPU on 32-bit ARM (specification 44 §4.4), on auxiliary vectors as
//! Linux gives them, built here from the kernel's values: `AT_NULL` is 0, `AT_PAGESZ` 6 and
//! `AT_HWCAP` 16, and in `AT_HWCAP` `HWCAP_NEON` is bit 12, `HWCAP_VFPv3` bit 13,
//! `HWCAP_VFPv3D16` bit 14, `HWCAP_TLS` bit 15 and `HWCAP_VFPD32` bit 19
//! (`include/uapi/linux/auxvec.h`, `arch/arm/include/uapi/asm/hwcap.h`).

use super::{has_only_16_double_registers, MISSING_VFP_D32};

const AT_NULL: u32 = 0;
const AT_PAGESZ: u32 = 6;
const AT_HWCAP: u32 = 16;
const NEON: u32 = 1 << 12;
const VFPV3: u32 = 1 << 13;
const VFPV3D16: u32 = 1 << 14;
const TLS: u32 = 1 << 15;
const VFPD32: u32 = 1 << 19;

/// The auxiliary vector of `entries`, each a type and its value, in the process's own 32-bit
/// words, as `/proc/self/auxv` holds it for a 32-bit process.
fn auxv(entries: &[(u32, u32)]) -> Vec<u8> {
    entries
        .iter()
        .flat_map(|(kind, value)| kind.to_ne_bytes().into_iter().chain(value.to_ne_bytes()))
        .collect()
}

/// A Cortex-A8's capabilities, NEON and the 32 registers: the runtime starts. Wrong behaviour
/// caught: a check that refuses the CPUs that the target is built for.
#[test]
fn a_cpu_with_the_32_double_registers_starts() {
    let vector = auxv(&[
        (AT_PAGESZ, 4096),
        (AT_HWCAP, NEON | VFPV3 | TLS | VFPD32),
        (AT_NULL, 0),
    ]);
    assert!(!has_only_16_double_registers(&vector));
}

/// A Tegra 2's capabilities, VFPv3 with 16 registers and no NEON: the runtime ends. Wrong
/// behaviour caught: no check, or one that reads another bit or another entry.
#[test]
fn a_cpu_with_16_double_registers_is_refused() {
    let vector = auxv(&[
        (AT_PAGESZ, 4096),
        (AT_HWCAP, VFPV3 | VFPV3D16 | TLS),
        (AT_NULL, 0),
    ]);
    assert!(has_only_16_double_registers(&vector));
}

/// A kernel older than `HWCAP_VFPD32`, on a CPU with the 32 registers, names neither bit: the
/// runtime starts. Wrong behaviour caught: a check that refuses for a missing `HWCAP_VFPD32`.
#[test]
fn a_kernel_that_names_neither_lets_the_runtime_start() {
    let vector = auxv(&[(AT_HWCAP, NEON | VFPV3 | TLS), (AT_NULL, 0)]);
    assert!(!has_only_16_double_registers(&vector));
}

/// The vector ends at `AT_NULL`: an entry after it is no capability of the CPU, and a vector
/// without `AT_HWCAP`, an empty one or one cut inside an entry lets the runtime start. Wrong
/// behaviour caught: a read past the end, or a refusal on what the kernel did not say.
#[test]
fn only_the_entries_before_the_end_count() {
    let after_end = auxv(&[
        (AT_PAGESZ, 4096),
        (AT_NULL, 0),
        (AT_HWCAP, VFPV3 | VFPV3D16),
    ]);
    assert!(!has_only_16_double_registers(&after_end));
    assert!(!has_only_16_double_registers(&auxv(&[
        (AT_PAGESZ, 4096),
        (AT_NULL, 0)
    ])));
    assert!(!has_only_16_double_registers(&[]));
    let cut = auxv(&[(AT_HWCAP, VFPV3 | VFPV3D16)]);
    assert!(!has_only_16_double_registers(&cut[..6]));
}

/// The error names the registers that the CPU lacks, as the CPU and Linux name them, and what to
/// run it on. Wrong behaviour caught: an error that leaves the user to find out why.
#[test]
fn the_error_names_the_missing_registers() {
    for name in [
        "16 double-precision registers",
        "VFPv3-D16",
        "`vfpv3d16`",
        "VFPv3-D32",
        "`vfpd32`",
        "ARMv7-A CPU",
        "specification 44 §4.4",
    ] {
        assert!(MISSING_VFP_D32.contains(name), "{name}");
    }
}
