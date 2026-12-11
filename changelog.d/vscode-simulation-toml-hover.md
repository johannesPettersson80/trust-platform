### Added

- In VS Code, hovering a heading or a setting in `simulation.toml` shows what it is, as in `runtime.toml` and
  `io.toml`: its full name, the kind of value it takes, whether the file must give it, what it does, its
  default and allowed values, and a link to the file's reference page.

### Fixed

- The `simulation.toml` reference said that `[simulation] enabled` defaults to `false`, that a disturbance
  must give `kind`, and that a `fault` disturbance must give `message`. The simulation runs by itself when the
  file has a coupling, a disturbance, an enabled plant, or enabled physics with a joint; `kind` defaults to
  `set`, and `message` to `simulated fault injection`.
