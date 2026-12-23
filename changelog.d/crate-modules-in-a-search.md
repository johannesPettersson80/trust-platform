### Fixed

- Control Studio's search runs a project whose Rust crate has a module in a folder named `build`, `vendor` or
  `target`. The copy that a run builds left the folder out, so that no run of such a project built.
- **Linked Rust modules.** A controller search now copies each module even when two names
  point to the same folder.
- **Shared Rust dependencies.** A controller search reports before starting when a
  dependency inherited from a workspace lies outside the folder it copies. Unused workspace
  dependencies no longer prevent a run.
- **Absolute paths.** A controller search or isolated simulation builds Rust dependencies
  inside the project's crate from the copy it took when you requested the run. An absolute
  path could make it build a later edit instead.
