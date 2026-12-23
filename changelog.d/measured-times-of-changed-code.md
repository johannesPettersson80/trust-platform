### Fixed

- A measured time of a Rust POU (`trust-dev rust bench`) becomes out of date with every file that the
  image's Rust code comes from: also with a crate in a folder, a crate that a cargo configuration takes, a
  library's crate and a file outside `src/` that the code includes. Such a change went unnoticed, and a
  `production` build took the time of the older code (specification 48 RU-48). Measurements recorded by an
  earlier release count as out of date once: run `trust-dev rust bench` again.
- **Code changed during measurement.** If the program changes during `trust-dev rust bench`, the
  command keeps the previous times and asks you to measure again. A production build checks the
  crate's code again after linking and asks you to rebuild if it changed.
- **Rust modules and tables.** A change to a module in a linked folder or to an included file
  without a file extension now makes the old measured times expire.
- **Selected Structured Text.** A production build with `--sources` checks the measured times
  against the program you selected. Give `trust-dev rust bench` the same `--sources` arguments
  to measure it.
- **First measurement.** A production project with only Rust programs can run its first bench
  without being asked for the measurements it is about to take.
- **Concurrent commands.** Benches for different targets keep each other's measurements in
  `trust.toml`. The declarations command waits for a build before updating generated files.
