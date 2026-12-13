//! Link a generated Rust program and its selected Wasm host entry points.

use std::{fs, path::Path, process::Command};

use super::super::{bundle::WASM_TARGET, NativeError, Toolchain};

pub(super) fn link(
    tc: &Toolchain,
    work: &Path,
    program: &str,
    guest: &str,
) -> Result<Vec<u8>, NativeError> {
    let io = |error: std::io::Error| NativeError::Toolchain(format!("{}: {error}", work.display()));
    fs::create_dir_all(work).map_err(io)?;
    let abi = tc.library_for(WASM_TARGET, "trust_plc_abi")?;
    let library = tc.library_for(WASM_TARGET, "trust_plc_lib")?;
    fs::write(work.join("module.rs"), program).map_err(io)?;
    fs::write(work.join("controller.rs"), guest).map_err(io)?;
    let program_lib = work.join("libtrust_module.rlib");
    let output = work.join("program.wasm");
    for guest in [false, true] {
        let mut rustc = Command::new(&tc.rustc);
        rustc
            .args([
                "--edition=2024",
                "--target",
                WASM_TARGET,
                "-Cpanic=abort",
                "-Copt-level=2",
                "-Ccodegen-units=1",
                "-Cembed-bitcode=yes",
            ])
            .arg(format!("--remap-path-prefix={}=.", work.display()))
            .arg("-L")
            .arg(format!(
                "dependency={}",
                tc.libraries.join(WASM_TARGET).display()
            ))
            .arg("--extern")
            .arg(format!("trust_plc_abi={}", abi.display()))
            .arg("--extern")
            .arg(format!("trust_plc_lib={}", library.display()));
        if guest {
            rustc
                .args([
                    "--crate-type=cdylib",
                    "--crate-name=controller",
                    "-Clto=fat",
                    "-Cstrip=symbols",
                    "-Clink-arg=--no-growable-memory",
                ])
                .arg(format!("-Clinker={}", tc.linker.display()))
                .arg("--extern")
                .arg(format!("trust_module={}", program_lib.display()))
                .arg(work.join("controller.rs"))
                .arg("-o")
                .arg(&output);
        } else {
            rustc
                .args([
                    "--crate-name=trust_module",
                    "--crate-type=rlib",
                    "--cfg",
                    "trust_module",
                ])
                .arg(work.join("module.rs"))
                .arg("-o")
                .arg(&program_lib);
        }
        let result = rustc.output().map_err(io)?;
        if !result.status.success() {
            return Err(NativeError::Toolchain(format!(
                "compile {WASM_TARGET}: {}",
                String::from_utf8_lossy(&result.stderr)
            )));
        }
    }
    fs::read(output).map_err(io)
}
