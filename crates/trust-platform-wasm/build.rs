//! The module exports its function table and lets it grow: the host installs the entries of each
//! program's module in it (specification 44 NX-18 and NX-19).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg-cdylib=--export-table");
        println!("cargo:rustc-link-arg-cdylib=--growable-table");
    }
}
