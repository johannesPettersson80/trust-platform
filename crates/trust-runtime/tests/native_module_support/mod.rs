//! The machine code of a module that `trust-runtime build` links for a computer's CPU
//! (specification 44 §4.4), read with the Rust toolchain's `llvm-objdump` (`rustup component add
//! llvm-tools`). The project is the OSCAT core fixture, the project that uses the most of the
//! program library.
//!
//! A test needs the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`, its libraries built
//! for the target (`scripts/native/build_toolchain_libraries.sh`). The build runs with a home,
//! configuration and data folder of the test's own, so that it signs with a key of its own.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder of the test's own, removed when dropped.
pub struct Folder(PathBuf);

impl Folder {
    /// A new folder whose name starts with `name`.
    pub fn new(name: &str) -> Self {
        Self(trust_test_support::unique_temp_path(&format!(
            "{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        )))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn failure(output: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Copies the folder `from` with everything in it to `to`.
fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create the copy's folder");
    for entry in std::fs::read_dir(from).expect("read the fixture's folder") {
        let entry = entry.expect("a fixture entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("the entry's type").is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy a fixture file");
        }
    }
}

/// `llvm-objdump` of the Rust toolchain that runs the tests.
fn llvm_objdump() -> PathBuf {
    let rustc = |args: &[&str]| {
        let output = Command::new("rustc")
            .args(args)
            .output()
            .expect("run rustc");
        String::from_utf8(output.stdout).expect("rustc prints UTF-8")
    };
    let sysroot = rustc(&["--print", "sysroot"]);
    let version = rustc(&["-vV"]);
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .expect("rustc names its host");
    let tool = Path::new(sysroot.trim())
        .join("lib/rustlib")
        .join(host.trim())
        .join("bin/llvm-objdump");
    assert!(
        tool.is_file(),
        "the test reads the module with {}: `rustup component add llvm-tools`",
        tool.display()
    );
    tool
}

/// The instruction of a disassembled `line`, the text after its address, or `None` for a line that
/// holds none (a header, a function's label).
fn instruction(line: &str) -> Option<&str> {
    let (address, instruction) = line.split_once(':')?;
    let address = address.trim();
    (!address.is_empty() && address.chars().all(|c| c.is_ascii_hexdigit())).then_some(instruction)
}

/// The OSCAT core fixture built in `folder` with `trust-runtime build --target <target>`: its
/// linked module, `build/native/<triple>/module.elf`.
pub fn oscat_module(folder: &Folder, target: &str, triple: &str) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let project = folder.0.join("project");
    copy_folder(&manifest.join("tests/fixtures/oscat/core"), &project);
    // The fixture names the OSCAT library by a path from its own place; the copy names it whole.
    let library = manifest
        .join("../../libraries/oscat")
        .canonicalize()
        .expect("the OSCAT library");
    let settings = std::fs::read_to_string(project.join("trust-lsp.toml"))
        .expect("the fixture's trust-lsp.toml")
        .replace(
            "../../../../../../libraries/oscat",
            &library.display().to_string(),
        );
    std::fs::write(project.join("trust-lsp.toml"), settings).expect("write trust-lsp.toml");
    for name in ["home", "config", "data"] {
        std::fs::create_dir_all(folder.0.join(name)).expect("a user folder");
    }
    let built = Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo provides the trust-runtime binary to integration tests"),
    )
    .args(["build", "--target", target, "--project"])
    .arg(&project)
    .env("HOME", folder.0.join("home"))
    .env("XDG_CONFIG_HOME", folder.0.join("config"))
    .env("XDG_DATA_HOME", folder.0.join("data"))
    .output()
    .expect("run trust-runtime build");
    assert!(
        built.status.success(),
        "the OSCAT fixture builds for {target}\n{}",
        failure(&built)
    );
    project.join(format!("build/native/{triple}/module.elf"))
}

/// The instructions of `module`, each the text after its address, as `llvm-objdump -d` prints them
/// with the further arguments `arguments`; the module holds the OSCAT library's code, more than
/// 10,000 instructions.
pub fn instructions(module: &Path, arguments: &[&str]) -> Vec<String> {
    let disassembled = Command::new(llvm_objdump())
        .args(["-d", "--no-show-raw-insn"])
        .args(arguments)
        .arg(module)
        .output()
        .expect("run llvm-objdump");
    assert!(
        disassembled.status.success(),
        "llvm-objdump reads {}\n{}",
        module.display(),
        failure(&disassembled)
    );
    let text = String::from_utf8_lossy(&disassembled.stdout);
    let instructions: Vec<String> = text
        .lines()
        .filter_map(instruction)
        .map(str::to_string)
        .collect();
    assert!(
        instructions.len() > 10_000,
        "the module holds the OSCAT library's code, not {} instructions",
        instructions.len()
    );
    instructions
}
