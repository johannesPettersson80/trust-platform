### Added

- `trust-sim`, a crate for machine tests of a truST project in `cargo test`: `Project::open` builds the
  project with the installed trust-runtime, and `simulator()` runs its program and simulated plant; a test
  writes, forces and reads variables, runs cycles or logical time, sees a fault as an error, and gets the same
  result every run. `sim.fault_trace()` gives the last fault's trace for replay.
