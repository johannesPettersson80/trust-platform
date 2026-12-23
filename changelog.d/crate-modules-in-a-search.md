### Fixed

- Control Studio's search runs a project whose Rust crate has a module in a folder named `build`, `vendor` or
  `target`. The copy that a run builds left the folder out, so that no run of such a project built.
