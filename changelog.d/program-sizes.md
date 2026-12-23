### Added

- `trust-runtime build` says whose the bytes of a program are: the project's, each library's by its name, truST's own
  functions, other Rust crates, constants, starting values, and the tables of names, types and statements. The build
  report `build/build.json` has them as `sizes` (specification 52 RC-61).

### Changed

- `trust-runtime build` refuses a program that fits the program slot of no chip of its target, with both sizes and what
  takes the room. Until now the chip refused it after the download.
