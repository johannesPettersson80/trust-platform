//! What the install reads of a computer before it writes anything, and how it judges it
//! (specification 34 TARGET-11, "Computers").

/// The platform of a release package that the computer runs: `trust-runtime-<platform>.tar.gz`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// x86-64, `linux-x64`.
    LinuxX64,
    /// 64-bit ARM, `linux-arm64`.
    LinuxArm64,
    /// 32-bit ARMv7 with VFPv3-D32, `linux-armhf` (COMPAT-02).
    LinuxArmhf,
}

impl Platform {
    /// The platform's name in the release's packages.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::LinuxX64 => "linux-x64",
            Self::LinuxArm64 => "linux-arm64",
            Self::LinuxArmhf => "linux-armhf",
        }
    }

    /// The runtime package of this platform, `trust-runtime-<platform>.tar.gz`.
    #[must_use]
    pub fn package_name(self) -> String {
        format!("trust-runtime-{}.tar.gz", self.name())
    }
}

/// The free space that the install needs, in MiB: under `/opt`, under `/var`, and in the home
/// folder of the user who signed in, where the package arrives.
pub const NEEDED_MIB: [u64; 3] = [256, 64, 128];

/// The glibc version that the runtime needs (specification 24).
pub const GLIBC_NEEDED: (u32, u32) = (2, 28);

/// The read-only commands whose output [`Facts::parse`] reads, run as the user who signed in.
/// Each section starts with a line `@<name>`. A folder that does not exist is measured at its
/// nearest existing parent, where the install would create it. Nothing here needs root, and
/// nothing writes.
pub const FACTS_COMMAND: &str = "\
echo @system; uname -s
echo @arch; uname -m
echo @bits; getconf LONG_BIT 2>/dev/null
echo @glibc; getconf GNU_LIBC_VERSION 2>/dev/null
echo @cpu; grep -m1 -E '^(Features|flags)[[:space:]]*:' /proc/cpuinfo 2>/dev/null
echo @systemd; test -d /run/systemd/system && echo yes
echo @os; cat /etc/os-release 2>/dev/null
echo @uid; id -u
echo @home; echo \"$HOME\"
echo @free
for folder in /opt /var \"$HOME\"; do
  while [ ! -e \"$folder\" ]; do folder=$(dirname \"$folder\"); done
  df -Pk \"$folder\" | tail -n 1
done
echo @end
";

/// What the install read of a computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The CPU's architecture as `uname -m` prints it.
    pub arch: String,
    /// The width of its programs, `getconf LONG_BIT`: a 64-bit ARM kernel may run 32-bit programs.
    pub bits: Option<u32>,
    /// The glibc version, when the computer has glibc.
    pub glibc: Option<(u32, u32)>,
    /// Whether the first CPU's features name `vfpd32`.
    pub vfpd32: bool,
    /// Whether systemd runs.
    pub systemd: bool,
    /// `PRETTY_NAME` of `/etc/os-release`.
    pub os: Option<String>,
    /// Whether the user who signed in is root.
    pub root: bool,
    /// The home folder of the user who signed in, where the package arrives.
    pub home: String,
    /// The free space in MiB under `/opt`, under `/var` and in the home folder, rounded down.
    pub free_mib: [u64; 3],
}

impl Facts {
    /// Reads the output of [`FACTS_COMMAND`].
    ///
    /// # Errors
    ///
    /// A system other than Linux, with what its user does instead; and an output that lacks a
    /// section, or whose architecture, user id or free space cannot be read, with what is missing.
    pub fn parse(output: &str) -> Result<Self, String> {
        let section = |name: &str| -> Option<Vec<&str>> {
            let mut lines = output.lines().map(str::trim_end);
            lines.find(|line| *line == format!("@{name}"))?;
            Some(
                lines
                    .take_while(|line| !line.starts_with('@'))
                    .filter(|line| !line.trim().is_empty())
                    .collect(),
            )
        };
        let missing = |name: &str| format!("The computer did not say its {name}. Try again.");
        let system = section("system")
            .and_then(|lines| lines.first().map(|line| line.trim()))
            .ok_or_else(|| missing("system"))?;
        if system != "Linux" {
            return Err(other_system(system));
        }
        let arch = section("arch")
            .and_then(|lines| lines.first().map(|line| line.trim().to_string()))
            .filter(|arch| !arch.is_empty())
            .ok_or_else(|| missing("architecture"))?;
        let bits = section("bits")
            .and_then(|lines| lines.first().and_then(|line| line.trim().parse().ok()));
        let glibc =
            section("glibc").and_then(|lines| lines.first().and_then(|line| glibc_version(line)));
        let vfpd32 = section("cpu").is_some_and(|lines| {
            lines.iter().any(|line| {
                line.split_once(':')
                    .is_some_and(|(_, features)| features.split_whitespace().any(|f| f == "vfpd32"))
            })
        });
        let systemd = section("systemd").is_some_and(|lines| lines.contains(&"yes"));
        let os = section("os").and_then(|lines| {
            lines.iter().find_map(|line| {
                line.strip_prefix("PRETTY_NAME=")
                    .map(|value| value.trim_matches('"').to_string())
            })
        });
        let root = section("uid")
            .and_then(|lines| lines.first().map(|line| line.trim() == "0"))
            .ok_or_else(|| missing("user id"))?;
        let home = section("home")
            .and_then(|lines| lines.first().map(|line| line.trim().to_string()))
            .filter(|home| home.starts_with('/'))
            .ok_or_else(|| missing("home folder"))?;
        let free = section("free").ok_or_else(|| missing("free space"))?;
        let free_kib: Vec<u64> = free
            .iter()
            .filter_map(|line| line.split_whitespace().nth(3)?.parse().ok())
            .collect();
        let [opt_kib, var_kib, home_kib] = free_kib[..] else {
            return Err(missing("free space"));
        };
        Ok(Self {
            arch,
            bits,
            glibc,
            vfpd32,
            systemd,
            os,
            root,
            home,
            free_mib: [opt_kib / 1024, var_kib / 1024, home_kib / 1024],
        })
    }

    /// The platform whose package the computer runs, or the first reason of TARGET-11 that
    /// refuses it, in the specification's words.
    ///
    /// # Errors
    ///
    /// The reason: the CPU, its double-precision registers, glibc, systemd, or the free space.
    pub fn platform(&self) -> Result<Platform, String> {
        let platform = match (self.arch.as_str(), self.bits) {
            ("x86_64", Some(64) | None) => Platform::LinuxX64,
            ("aarch64", Some(64) | None) => Platform::LinuxArm64,
            // A 64-bit ARM CPU that runs 32-bit programs has the 32 registers of VFPv3-D32 in
            // AArch32, which its 64-bit kernel's CPU features do not list.
            ("aarch64" | "armv8l", Some(32)) | ("armv8l", None) => Platform::LinuxArmhf,
            ("armv7l", _) if self.vfpd32 => Platform::LinuxArmhf,
            ("armv7l", _) => {
                return Err(String::from(
                    "This computer's processor has 16 double-precision registers, and truST needs \
                     32 (VFPv3-D32). Use a computer with a newer processor.",
                ));
            }
            (arch, Some(32)) if arch == "x86_64" => {
                return Err(unsupported_cpu(&format!("{arch} with 32-bit programs")));
            }
            (arch, _) => return Err(unsupported_cpu(arch)),
        };
        match self.glibc {
            None => {
                return Err(String::from(
                    "This computer's Linux has no glibc, which truST needs. Use a Linux that has \
                     it, such as Debian or Ubuntu.",
                ));
            }
            Some((major, minor)) if (major, minor) < GLIBC_NEEDED => {
                return Err(format!(
                    "This computer's Linux is too old: it has glibc {major}.{minor}, and truST \
                     needs 2.28 or newer. Update it, for example to Debian 10, Ubuntu 20.04 or a \
                     later one."
                ));
            }
            Some(_) => {}
        }
        if !self.systemd {
            return Err(String::from(
                "This computer's Linux does not run systemd, which starts truST and keeps it \
                 running. Use a Linux with systemd, such as Debian or Ubuntu.",
            ));
        }
        let folders = ["/opt", "/var", self.home.as_str()];
        for ((folder, needed), free) in folders.iter().zip(NEEDED_MIB).zip(self.free_mib) {
            if free < needed {
                return Err(format!(
                    "This computer has {free} MiB free under {folder}, and truST needs {needed} \
                     MiB there. Make room, then try again."
                ));
            }
        }
        Ok(platform)
    }
}

fn unsupported_cpu(arch: &str) -> String {
    format!(
        "truST does not run on this computer's processor ({arch}). It runs on x86-64, 64-bit ARM \
         and 32-bit ARMv7."
    )
}

/// Why truST is not installed over SSH on a computer that runs `system`, as `uname -s` or an SSH
/// server names it, and what its user does instead: only a Linux computer is set up from another
/// one.
#[must_use]
pub fn other_system(system: &str) -> String {
    let named = system.to_ascii_lowercase();
    let is = |words: &[&str]| words.iter().any(|word| named.contains(word));
    let computer = if is(&["windows", "mingw", "msys", "cygwin"]) {
        "a Windows computer"
    } else if is(&["darwin", "macos"]) {
        "a Mac"
    } else {
        return format!(
            "This computer runs {system}. truST runs on Linux, Windows and macOS, and on chips."
        );
    };
    format!(
        "This is {computer}, and truST can install itself from here only on Linux. Install truST \
         on that computer itself and start your runtime there. Then add it here by its address."
    )
}

/// `glibc 2.36` → `(2, 36)`.
fn glibc_version(line: &str) -> Option<(u32, u32)> {
    let version = line.trim().strip_prefix("glibc ")?;
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

#[cfg(test)]
#[path = "facts_tests.rs"]
mod tests;
