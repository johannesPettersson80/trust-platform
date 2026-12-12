//! The check of the CPU at `trust-runtime`'s start (specification 44 §4.4). On 32-bit ARM, truST's
//! runtime and its programs are built for `armv7-unknown-linux-gnueabihf`, whose code uses all 32
//! double-precision registers of VFPv3-D32. A CPU with only 16 of them (VFPv3-D16) would end the
//! runtime with `SIGILL` at the first instruction that uses another; the check ends it at once
//! instead, with an error that names them.

/// The auxiliary vector's entry of the CPU's hardware capabilities, `AT_HWCAP`.
const AT_HWCAP: u32 = 16;

/// Linux's hardware capability of a VFP with only 16 double-precision registers,
/// `HWCAP_VFPv3D16`, bit 14 of `AT_HWCAP` (`arch/arm/include/uapi/asm/hwcap.h`), which
/// `/proc/cpuinfo` lists as `vfpv3d16`. The kernel sets it when the CPU's MVFR0 gives 16
/// registers, for VFPv3 and VFPv4 alike, and `HWCAP_VFPD32`, bit 19, when it gives 32. Bit 19
/// came later, and a kernel without it names no bit for 32 registers, so the check refuses a CPU
/// only on this one.
const HWCAP_VFPV3D16: u32 = 1 << 14;

/// What `trust-runtime` says on a CPU with only 16 double-precision registers, before it ends.
pub(crate) const MISSING_VFP_D32: &str = "Error: this CPU has 16 double-precision registers \
    (VFPv3-D16, the CPU feature `vfpv3d16` in /proc/cpuinfo), and truST's runtime and programs \
    use the 32 of VFPv3-D32 (the feature `vfpd32`) on 32-bit ARM: run it on an ARMv7-A CPU that \
    has them, as each one with NEON does (specification 44 §4.4).";

/// The hardware capabilities in `auxv`, the auxiliary vector of a 32-bit process as
/// `/proc/self/auxv` holds it: pairs of the process's own 32-bit words, a type and its value, up
/// to the type 0 that ends it. `None` without an `AT_HWCAP` entry.
fn hardware_capabilities(auxv: &[u8]) -> Option<u32> {
    let (words, _) = auxv.as_chunks::<4>();
    let (entries, _) = words.as_chunks::<2>();
    entries
        .iter()
        .map(|[kind, value]| (u32::from_ne_bytes(*kind), u32::from_ne_bytes(*value)))
        .take_while(|(kind, _)| *kind != 0)
        .find(|(kind, _)| *kind == AT_HWCAP)
        .map(|(_, value)| value)
}

/// Whether a process whose auxiliary vector is `auxv` runs on a CPU with only 16 double-precision
/// registers: only when the kernel says so with `HWCAP_VFPv3D16`.
fn has_only_16_double_registers(auxv: &[u8]) -> bool {
    hardware_capabilities(auxv).is_some_and(|hwcap| hwcap & HWCAP_VFPV3D16 != 0)
}

/// Ends `trust-runtime` with [`MISSING_VFP_D32`] and status 1 on a CPU with only 16
/// double-precision registers. It runs first in `main`, and neither computes with a number nor
/// formats one, so that no instruction before it uses the upper 16; a process whose auxiliary
/// vector cannot be read goes on, as nothing then says that registers are missing.
#[cfg(all(target_arch = "arm", target_os = "linux"))]
pub(crate) fn require_vfp_d32() {
    if std::fs::read("/proc/self/auxv").is_ok_and(|auxv| has_only_16_double_registers(&auxv)) {
        eprintln!("{MISSING_VFP_D32}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[path = "cpu/tests.rs"]
mod tests;
