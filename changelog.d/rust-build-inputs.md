### Fixed

- A crate that `cargo vendor` put into a project's `rust/vendor/` is found when its lines stand in
  `rust/.cargo/config.toml`, where cargo says to write them. The build read only the configuration in the
  project's folder. When a crate is missing, the message says to run `cargo vendor`, in place of cargo's
  advice to leave out an option that no truST command has. The new section "Use other crates" of the guide
  on Rust POUs shows each step. (Specification 48 RU-10.)
- A cargo configuration outside the project, such as the one in your home folder, no longer reaches the
  build of a project with Rust code. It could change the compiled program, with a profile for example, or
  stop the build, with a compiler wrapper that the build does not find. Of the project's own configuration
  the build takes where crates come from, and nothing else: a registry of your own that the project uses
  must stand in the project's configuration. A copy of a crate that truST's SDK is built from, which the
  project's configuration puts in its place with `paths`, is refused. (Specification 48 RU-12 and RU-75.)
- The build finds `unsafe` code wherever a crate takes it from: also in a file outside the folder of the
  crate's library, which `#[path = "..."]` or `include!` takes in, and also without the word: machine code
  written with `global_asm!`, and an item with a name or a place of its own in the program (`no_mangle`,
  `export_name`, `link_section`). Such a crate was built in, and could replace a function of the program on
  a chip or in the browser. (Specification 48 RU-20 and RU-43.)
- A controller search or an isolated simulation of a project with a Rust crate builds with the cargo
  configuration that the project's own builds take, also with one in `rust/.cargo/`. (Control Studio runtime
  protocol E8.2.)
- **Rust workspaces.** Builds, measurements and controller searches use the versions in the
  workspace's `Cargo.lock` even if an old lock file remains beside the project's crate. A crate
  can inherit its `trust-plc` version with `trust-plc.workspace = true`.
