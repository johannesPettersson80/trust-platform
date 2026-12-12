//! On a 32-bit ARM CPU with only 16 double-precision registers, `trust-runtime` ends at its start
//! with an error that names the missing ones, before an instruction that uses them can end it
//! with `SIGILL`, and on a CPU with all 32 it starts (specification 44 §4.4). QEMU's user emulation
//! runs the runtime built for `armv7-unknown-linux-gnueabihf` as a Cortex-A9 without NEON, whose
//! VFPv3 has 16 registers, as NVIDIA's Tegra 2 has, and as a Cortex-A8, whose VFPv3 has 32. The
//! emulated ARMv7 job of CI names QEMU's `qemu-arm` in `TRUST_QEMU_ARM`, and its sysroot in
//! `QEMU_LD_PREFIX`.
#![cfg(all(target_arch = "arm", target_os = "linux"))]

use std::process::{Command, Output};

/// `trust-runtime --version`, run by QEMU as the CPU `cpu`.
fn version_on(cpu: &str) -> Output {
    let qemu = std::env::var_os("TRUST_QEMU_ARM")
        .expect("TRUST_QEMU_ARM names QEMU's qemu-arm, as the emulated ARMv7 job sets it");
    let runtime = std::env::var_os("CARGO_BIN_EXE_trust-runtime")
        .expect("cargo names the trust-runtime that it built for the test");
    Command::new(qemu)
        .args(["-cpu", cpu])
        .arg(runtime)
        .arg("--version")
        .output()
        .expect("QEMU starts")
}

/// Wrong behaviour caught: no check, a check that comes after an instruction that uses d16 to
/// d31 (QEMU then ends with `SIGILL`, which gives no exit code), or an error that does not name
/// the registers.
#[test]
fn a_cpu_with_16_double_registers_ends_the_runtime_naming_them() {
    let refused = version_on("cortex-a9,neon=off,vfp-d32=off");
    let error = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{error}");
    assert!(error.contains("16 double-precision registers"), "{error}");
    assert!(error.contains("`vfpd32`"), "{error}");
    assert!(refused.stdout.is_empty(), "the runtime went on");
}

/// Wrong behaviour caught: a check that refuses the CPUs that the target is built for.
#[test]
fn a_cpu_with_the_32_double_registers_starts_the_runtime() {
    let started = version_on("cortex-a8");
    let error = String::from_utf8_lossy(&started.stderr);
    assert!(started.status.success(), "{error}");
    assert!(String::from_utf8_lossy(&started.stdout).starts_with("trust-runtime "));
}
