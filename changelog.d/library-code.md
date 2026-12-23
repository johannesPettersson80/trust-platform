### Added

- A library may bring Rust code that does the work of its function blocks. The library's `trust-lsp.toml` names the
  crate's folder, `[native] crate = "native"`. A project that selects the library gets the code of the blocks that it
  uses compiled into its program, for every target. (Specification 48 RU-90 and RU-93; specification 44 §8.11.)

### Changed

- The interface between a compiled program and the runtime is version 11. Build the project again with this release
  before installing it, as with every release.
