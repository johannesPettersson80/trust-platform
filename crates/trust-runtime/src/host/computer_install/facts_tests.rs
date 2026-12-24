//! Specification 34 TARGET-11, "Computers": the platform a computer takes and the first reason
//! that refuses one, in the specification's words.

use super::*;

/// The answer of a computer to [`FACTS_COMMAND`]: `free` in KiB for `/opt`, `/var` and the home
/// folder, as `df -Pk` prints its fourth column.
fn answer(arch: &str, bits: &str, glibc: &str, cpu: &str, systemd: bool, free: [u64; 3]) -> String {
    let systemd = if systemd { "yes\n" } else { "" };
    let df: String = free
        .iter()
        .map(|kib| format!("/dev/mmcblk1p1 3500000 2500000 {kib} 76% /\n"))
        .collect();
    format!(
        "@system\nLinux\n@arch\n{arch}\n@bits\n{bits}\n@glibc\n{glibc}\n@cpu\n{cpu}\n@systemd\n{systemd}@os\n\
         PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nNAME=\"Debian GNU/Linux\"\n@uid\n1000\n\
         @home\n/home/debian\n@free\n{df}@end\n"
    )
}

const BEAGLEBONE_CPU: &str =
    "Features\t: half thumb fastmult vfp edsp thumbee neon vfpv3 tls vfpd32 ";
const D16_CPU: &str = "Features\t: half thumb fastmult vfp edsp neon vfpv3d16 tls";
const PLENTY: [u64; 3] = [819_200, 819_200, 819_200];

fn platform_of(answer: &str) -> Result<Platform, String> {
    Facts::parse(answer).expect("the answer parses").platform()
}

#[test]
fn beaglebone_black_takes_the_armhf_package() {
    // TARGET-11: `armv7l` takes `linux-armhf` when its CPU features name `vfpd32`; the package is
    // `trust-runtime-<platform>.tar.gz`. Catches a check that reads `vfpd32` from another line or
    // a package name of another shape.
    let facts = Facts::parse(&answer(
        "armv7l",
        "32",
        "glibc 2.36",
        BEAGLEBONE_CPU,
        true,
        PLENTY,
    ))
    .unwrap();
    assert_eq!(facts.platform(), Ok(Platform::LinuxArmhf));
    assert_eq!(
        Platform::LinuxArmhf.package_name(),
        "trust-runtime-linux-armhf.tar.gz"
    );
    assert_eq!(facts.os.as_deref(), Some("Debian GNU/Linux 12 (bookworm)"));
    assert_eq!(facts.home, "/home/debian");
    assert!(!facts.root);
    // 819,200 KiB is 800 MiB.
    assert_eq!(facts.free_mib, [800, 800, 800]);
}

#[test]
fn an_armv7_cpu_with_16_double_registers_is_refused() {
    // TARGET-11's second reason, word for word. Catches an install that takes `linux-armhf` for
    // a VFPv3-D16 CPU, whose runtime would stop at its first double-precision instruction.
    assert_eq!(
        platform_of(&answer("armv7l", "32", "glibc 2.36", D16_CPU, true, PLENTY)),
        Err(String::from(
            "This computer's processor has 16 double-precision registers, and truST needs 32 \
             (VFPv3-D32). Use a computer with a newer processor."
        ))
    );
}

#[test]
fn a_64_bit_arm_kernel_with_32_bit_programs_takes_armhf() {
    // TARGET-11: Raspberry Pi OS's 32-bit edition runs a 64-bit kernel, so `uname -m` says
    // `aarch64` while `getconf LONG_BIT` says 32. Its CPU features are AArch64's and never name
    // `vfpd32`. Catches an install that sends the arm64 package, which such a computer cannot run.
    let pi_cpu = "Features\t: fp asimd evtstrm crc32 cpuid";
    assert_eq!(
        platform_of(&answer("aarch64", "32", "glibc 2.36", pi_cpu, true, PLENTY)),
        Ok(Platform::LinuxArmhf)
    );
    assert_eq!(
        platform_of(&answer("armv8l", "32", "glibc 2.36", pi_cpu, true, PLENTY)),
        Ok(Platform::LinuxArmhf)
    );
    assert_eq!(
        platform_of(&answer("aarch64", "64", "glibc 2.36", pi_cpu, true, PLENTY)),
        Ok(Platform::LinuxArm64)
    );
}

#[test]
fn x86_64_takes_x64_unless_its_programs_are_32_bit() {
    // TARGET-11: `x86_64` takes `linux-x64`; with 32-bit programs the reason names it as
    // `x86_64 with 32-bit programs`.
    let flags = "flags\t\t: fpu vme de pse tsc msr pae mce cx8";
    assert_eq!(
        platform_of(&answer("x86_64", "64", "glibc 2.39", flags, true, PLENTY)),
        Ok(Platform::LinuxX64)
    );
    assert_eq!(
        platform_of(&answer("x86_64", "32", "glibc 2.39", flags, true, PLENTY)),
        Err(String::from(
            "truST does not run on this computer's processor (x86_64 with 32-bit programs). It \
             runs on x86-64, 64-bit ARM and 32-bit ARMv7."
        ))
    );
}

#[test]
fn another_cpu_is_refused_by_its_uname_name() {
    // TARGET-11's first reason, with the architecture as `uname -m` prints it.
    assert_eq!(
        platform_of(&answer("riscv64", "64", "glibc 2.36", "", true, PLENTY)),
        Err(String::from(
            "truST does not run on this computer's processor (riscv64). It runs on x86-64, 64-bit \
             ARM and 32-bit ARMv7."
        ))
    );
}

#[test]
fn glibc_older_than_2_28_is_refused_with_its_version() {
    // Specification 24: the Linux packages need glibc 2.28 or newer; 2.28 itself is enough.
    // Catches a comparison of the minor version as text ("2.9" > "2.28") or an off-by-one.
    assert_eq!(
        platform_of(&answer("x86_64", "64", "glibc 2.24", "", true, PLENTY)),
        Err(String::from(
            "This computer's Linux is too old: it has glibc 2.24, and truST needs 2.28 or newer. \
             Update it, for example to Debian 10, Ubuntu 20.04 or a later one."
        ))
    );
    assert_eq!(
        platform_of(&answer("x86_64", "64", "glibc 2.9", "", true, PLENTY)),
        Err(String::from(
            "This computer's Linux is too old: it has glibc 2.9, and truST needs 2.28 or newer. \
             Update it, for example to Debian 10, Ubuntu 20.04 or a later one."
        ))
    );
    assert_eq!(
        platform_of(&answer("x86_64", "64", "glibc 2.28", "", true, PLENTY)),
        Ok(Platform::LinuxX64)
    );
}

#[test]
fn a_computer_without_glibc_is_refused() {
    // A musl system answers nothing to `getconf GNU_LIBC_VERSION`.
    assert_eq!(
        platform_of(&answer("x86_64", "64", "", "", true, PLENTY)),
        Err(String::from(
            "This computer's Linux has no glibc, which truST needs. Use a Linux that has it, such \
             as Debian or Ubuntu."
        ))
    );
}

#[test]
fn a_computer_without_systemd_is_refused() {
    assert_eq!(
        platform_of(&answer("x86_64", "64", "glibc 2.36", "", false, PLENTY)),
        Err(String::from(
            "This computer's Linux does not run systemd, which starts truST and keeps it running. \
             Use a Linux with systemd, such as Debian or Ubuntu."
        ))
    );
}

#[test]
fn too_little_space_is_refused_with_the_folder_and_both_numbers() {
    // TARGET-11: 256 MiB under /opt, 64 MiB under /var, 128 MiB under the home folder, named by
    // its path; the free space is rounded down, so 262,143 KiB (255.99 MiB) is 255 MiB.
    // Catches rounding up, a threshold off by one, and a reason that does not name the folder.
    assert_eq!(
        platform_of(&answer(
            "armv7l",
            "32",
            "glibc 2.36",
            BEAGLEBONE_CPU,
            true,
            [262_143, 819_200, 819_200]
        )),
        Err(String::from(
            "This computer has 255 MiB free under /opt, and truST needs 256 MiB there. \
             Make room, then try again."
        ))
    );
    assert_eq!(
        platform_of(&answer(
            "armv7l",
            "32",
            "glibc 2.36",
            BEAGLEBONE_CPU,
            true,
            [262_144, 63 * 1024, 819_200]
        )),
        Err(String::from(
            "This computer has 63 MiB free under /var, and truST needs 64 MiB there. \
             Make room, then try again."
        ))
    );
    assert_eq!(
        platform_of(&answer(
            "armv7l",
            "32",
            "glibc 2.36",
            BEAGLEBONE_CPU,
            true,
            [262_144, 64 * 1024, 127 * 1024]
        )),
        Err(String::from(
            "This computer has 127 MiB free under /home/debian, and truST needs 128 MiB there. \
             Make room, then try again."
        ))
    );
    assert_eq!(
        platform_of(&answer(
            "armv7l",
            "32",
            "glibc 2.36",
            BEAGLEBONE_CPU,
            true,
            [262_144, 64 * 1024, 128 * 1024]
        )),
        Ok(Platform::LinuxArmhf)
    );
}

#[test]
fn the_first_reason_that_applies_is_given() {
    // TARGET-11 lists the reasons in order: the CPU, its registers, glibc, systemd, the space.
    // A D16 CPU with an old glibc, no systemd and no space is refused for its registers.
    assert_eq!(
        platform_of(&answer(
            "armv7l",
            "32",
            "glibc 2.24",
            D16_CPU,
            false,
            [0, 0, 0]
        )),
        Err(String::from(
            "This computer's processor has 16 double-precision registers, and truST needs 32 \
             (VFPv3-D32). Use a computer with a newer processor."
        ))
    );
    assert_eq!(
        platform_of(&answer("x86_64", "64", "glibc 2.24", "", false, [0, 0, 0])),
        Err(String::from(
            "This computer's Linux is too old: it has glibc 2.24, and truST needs 2.28 or newer. \
             Update it, for example to Debian 10, Ubuntu 20.04 or a later one."
        ))
    );
}

#[test]
fn an_answer_without_its_architecture_is_no_answer() {
    // An answer cut short says what is missing instead of judging a computer it did not read.
    assert_eq!(
        Facts::parse("@system\nLinux\n@bits\n64\n@end\n"),
        Err(String::from(
            "The computer did not say its architecture. Try again."
        ))
    );
    assert_eq!(
        Facts::parse("@arch\nx86_64\n@end\n"),
        Err(String::from(
            "The computer did not say its system. Try again."
        ))
    );
    let without_free =
        answer("x86_64", "64", "glibc 2.36", "", true, PLENTY).replace("@free\n", "@free-gone\n");
    assert!(Facts::parse(&without_free).is_err());
}

#[test]
fn a_computer_that_is_not_linux_is_refused_with_what_to_do_instead() {
    // TARGET-11: a Windows or macOS computer is installed with the release's own installer, and is
    // then added by its address. The user reads that, whatever else the computer answered, and not
    // that a section is missing. Catches a check that judges the processor first, or a reason
    // without a next step.
    let on = |system: &str| Facts::parse(&format!("@system\n{system}\n@arch\narm64\n@end\n"));
    for (system, computer) in [
        ("Darwin", "a Mac"),
        ("MINGW64_NT-10.0-22631", "a Windows computer"),
        ("MSYS_NT-10.0", "a Windows computer"),
        ("CYGWIN_NT-10.0", "a Windows computer"),
        ("OpenSSH_for_Windows_9.5", "a Windows computer"),
    ] {
        assert_eq!(
            on(system),
            Err(format!(
                "This is {computer}, and truST can install itself from here only on Linux. \
                 Install truST on that computer itself and start your runtime there. Then add it \
                 here by its address."
            )),
            "{system}"
        );
    }
    assert_eq!(
        on("FreeBSD"),
        Err(String::from(
            "This computer runs FreeBSD. truST runs on Linux, Windows and macOS, and on chips."
        ))
    );
}

#[test]
fn the_facts_command_needs_no_root_and_writes_nothing() {
    // TARGET-11: the install reads the computer before it writes anything. Catches a facts
    // command that grows a `sudo`, a redirection into a file or a command that changes the
    // computer.
    assert!(!FACTS_COMMAND.contains("sudo"));
    for line in FACTS_COMMAND.lines() {
        let without_null = line.replace("2>/dev/null", "");
        assert!(
            !without_null.contains('>'),
            "a facts line redirects into a file: {line}"
        );
    }
    for writer in [
        "rm ", "mkdir", "touch", "tee", "mv ", "cp ", "chmod", "chown",
    ] {
        assert!(!FACTS_COMMAND.contains(writer), "{writer}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_facts_command_runs_on_this_linux_computer() {
    // The command is valid shell and its answer parses: run it here with `sh`, as the SSH server
    // runs it on the computer. Catches a quoting mistake that no fixed answer would show.
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(FACTS_COMMAND)
        .output()
        .expect("sh runs");
    assert!(output.status.success(), "{output:?}");
    let facts = Facts::parse(&String::from_utf8_lossy(&output.stdout)).expect("parses");
    let uname = std::process::Command::new("uname")
        .arg("-m")
        .output()
        .expect("uname runs");
    assert_eq!(facts.arch, String::from_utf8_lossy(&uname.stdout).trim());
    assert!(facts.home.starts_with('/'));
}
