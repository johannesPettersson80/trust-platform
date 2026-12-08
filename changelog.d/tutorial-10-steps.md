### Changed

- Tutorials 9 to 19 and 23 walk through their steps with a real run's output and Try-its, which CI checks.
  Tutorials 10 and 11 run the `trust-dev` of the VS Code extension or a release archive instead of `cargo run`
  from a checkout, and tutorial 11's web interface moved from port 8080 to 18081.

### Fixed

- Tutorial 19 (safety commissioning) says that its loopback driver touches no real I/O, so its run proves only
  the runtime's own reaction: repeat its steps with the target's I/O driver before they count as commissioning
  evidence.
- Tutorial 18 no longer says that a `simulation.toml` needs `--simulation`, which only turns on a file that
  says `enabled = false`. Tutorial 13's common mistakes now say what happens: `validate` refuses a project
  without `io.toml`, and without a configuration the program runs with no inputs or outputs bound.
