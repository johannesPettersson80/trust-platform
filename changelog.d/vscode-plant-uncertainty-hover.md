### Added

- Hovering a setting inside a plant's `[[plants.uncertainties]]` in `simulation.toml` in VS Code
  shows what it does: where the uncertainty acts, how it changes the value, and each generator with
  the settings that it takes. Every setting of `simulation.toml` now has a hover.
- The `simulation.toml` reference lists the settings of a plant's uncertainties and its generators.

### Fixed

- A `random_walk` or `colored_noise` uncertainty on a plant's `parameter` changes the parameter.
  Before, it loaded and did nothing.
- An uncertainty whose `parameter` the plant's model does not have is refused when
  `simulation.toml` loads, naming the plant, the uncertainty and the parameter. Before, it loaded
  and faulted the plant only once it became active.
